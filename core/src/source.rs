//! 자료 받는 곳 — 기상청 자료를 **두 갈래** 중 어디서 받나. 보고서 서버(`gn-report-server`)와 PC 앱(`jaenan-app`)이 같이 쓴다.
//!
//! - 갈래 [`Track::Server`] = 우리 지도 서버(대시보드 gngsmap_rs, `GN_URL` · 기계 열쇠 `GN_API_KEY` → `X-GN-Key`)
//!   — `/api/alerts/raw`(특보 원자료) · `/api/kma/raw`(받아 둔 원문) · `/api/kma/pass`(제 키로 대신) · `/api/report-data/nuri`(날씨누리 지도)
//! - 갈래 [`Track::Kma`] = 기상청에 직접(이쪽 `ORG_API_KEY`)
//! - 고르기 [`DataSource`]: `auto`(서버 먼저 — 안 되면 2분 동안 기상청 직접) · `server`(서버만) · `kma`(기상청 직접만). 기본 `auto`.
//!   설정 파일 열쇠 [`PREF_KEY`](`main_prefs.json` · 서버는 `launcher_prefs.json`), 서버는 환경변수 [`ENV_KEY`] 가 이긴다.
//! - **당분간 서버 경유** [`VIA_SERVER`] — 켜져 있는 동안 키로 부르는 바깥([`keyed`])은 고르기와 상관없이 서버로만 간다.
//!
//! 실제로 보내는 일(reqwest · 키 채우기 · 다시 묻기 · 동시 자리)은 [`Transport`] — 서버 · 앱이 저마다 짠다. 차례와 고르기는 여기 한 곳([`fetch`]).
//! 지도 서버에 그 자료 길이 없으면(날씨누리 페이지 · 태풍 지도 · apihub-pub 밖) `server` 는 자료 이름을 대며 실패하고, `auto` 는 기상청 직접으로 간다.

use serde_json::{Map, Value, json};
use std::future::Future;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

/// 설정 파일(main_prefs.json · launcher_prefs.json) 열쇠
pub const PREF_KEY: &str = "data_source";
/// 서버 환경변수 — 설정 파일보다 먼저
pub const ENV_KEY: &str = "GN_DATA_SOURCE";
/// 서버 갈래가 안 되면 이만큼 기상청 직접만(`auto`)
pub const AUTO: Duration = Duration::from_secs(120);
pub const PASS_HOST: &str = "apihub-pub.kma.go.kr";

/// **당분간 서버 경유**(사용자 2026-12-26) — 기상청 API 호출 한도를 넘겨, 키로 부르는 바깥([`keyed`])은 저장된 고르기와 상관없이
/// 모두 gisang.day 지도 서버를 거쳐 받고 직접 부르지 않는다(PC 앱 · 보고서 서버 · PC 대시보드 모두).
/// 저장된 고르기는 지우지 않는다 — 풀 때는 이 값만 `false` 로 바꾸면 저마다 고른 대로 돌아간다.
/// PC 대시보드 프로그램의 같은 스위치는 gngsmap_rs `server/src/via.rs`.
pub const VIA_SERVER: bool = true;
/// 화면 · 오류 글에 같이 싣는 안내
pub const VIA_SERVER_NOTE: &str =
    "기상청 API 호출 한도를 넘겨, 당분간 모든 자료를 gisang.day 서버를 거쳐 받습니다";
/// 서버 경유 동안 서버가 잠깐 안 될 때(배포로 다시 뜨는 중) 이만큼 뒤 한 번 더 — 물러설 직접 길이 없다
const AGAIN: Duration = Duration::from_secs(4);
/// 지도 서버 `/api/kma/raw` 가 원문을 받아 두는 길
pub const GN_RAW: [&str; 3] = [
    "/api/typ01/cgi-bin/url/nph-aws2_min",
    "/api/typ01/cgi-bin/url/nph-dfs_vsrt_grd",
    "/api/typ01/url/sfc_aws_day.php",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DataSource {
    /// 서버 먼저 — 서버가 안 되거나 그 자료 길이 없으면 기상청 직접
    #[default]
    Auto,
    /// 지도 서버만 — 기상청에 직접 묻지 않는다
    ServerOnly,
    /// 기상청 직접만 — 지도 서버를 부르지 않는다
    KmaOnly,
}

impl DataSource {
    pub const ALL: [DataSource; 3] = [
        DataSource::Auto,
        DataSource::ServerOnly,
        DataSource::KmaOnly,
    ];

    /// `auto` · `server` · `kma`(그리고 `server_only` · `kma_only` · 한글 이름)
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "서버 먼저" | "자동" => Some(Self::Auto),
            "server" | "server_only" | "서버만" => Some(Self::ServerOnly),
            "kma" | "kma_only" | "direct" | "기상청 직접만" => Some(Self::KmaOnly),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ServerOnly => "server",
            Self::KmaOnly => "kma",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "서버 먼저(자동)",
            Self::ServerOnly => "서버만",
            Self::KmaOnly => "기상청 직접만",
        }
    }

    /// 설정 파일에서 — `data_source`, 없으면 옛 PC 설정 `kma_first: "kma"`(데이터 받는 곳 'API 직접')를 기상청 직접만으로, 그 밖은 기본
    pub fn from_prefs(p: &Map<String, Value>) -> Self {
        if let Some(m) = p
            .get(PREF_KEY)
            .and_then(Value::as_str)
            .and_then(Self::parse)
        {
            return m;
        }
        if p.get("kma_first").and_then(Value::as_str) == Some("kma") {
            return Self::KmaOnly;
        }
        Self::Auto
    }

    /// 환경변수(서버) → 설정 파일 → 기본. → (고른 것, 어디서: `env` · `file` · `default`)
    pub fn resolve(env: Option<&str>, p: &Map<String, Value>) -> (Self, &'static str) {
        if let Some(m) = env.and_then(Self::parse) {
            return (m, "env");
        }
        if p.contains_key(PREF_KEY) || p.get("kma_first").and_then(Value::as_str) == Some("kma") {
            return (Self::from_prefs(p), "file");
        }
        (Self::Auto, "default")
    }

    /// 설정 파일에 넣을 값 — `data_source` 와 옛 PC 판(파이썬 런처 · set_connect)이 읽는 `kma_first` 를 같이
    pub fn to_prefs(self) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert(PREF_KEY.into(), json!(self.as_str()));
        m.insert(
            "kma_first".into(),
            json!(if self == Self::KmaOnly {
                "kma"
            } else {
                "server"
            }),
        );
        m
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Track {
    Server,
    Kma,
}

impl Track {
    pub fn as_str(self) -> &'static str {
        match self {
            Track::Server => "server",
            Track::Kma => "kma",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Track::Server => "지도 서버",
            Track::Kma => "기상청 직접",
        }
    }
}

/// 자료 이름 — 세기 · 요약 · 로그에 쓴다(파이썬 kma_guard.라벨, 없으면 주소 끝 조각)
pub fn item(url: &str) -> String {
    const NAMES: [(&str, &str); 21] = [
        ("surveyTideLevel", "조위(해양조사원)"),
        ("vworld", "브이월드 지도"),
        ("sansatai", "산림청 산사태"),
        ("warning.do", "날씨누리 특보 지도"),
        ("wrn_img", "날씨누리 특보 지도"),
        ("typgis", "태풍 지도"),
        ("wrn_now_data", "기상특보"),
        ("nph-wrn7", "기상특보(상세)"),
        ("awsh.php", "기온(관측)"),
        ("nph-aws2_min", "매분 관측"),
        ("kma_sfctm", "AWS 관측"),
        ("aws", "AWS 관측"),
        ("fct_afs_do", "파고"),
        ("fct_afs_dl", "단기 · 중기예보"),
        ("fct_afs_wc", "단기예보(강수 · 날씨)"),
        ("fct_afs_wl", "중기육상예보"),
        ("getWthrSituation", "기상전망"),
        ("fct_afs_ds", "통보문"),
        ("qpf", "초단기예측"),
        ("vsrt", "초단기예보"),
        ("dfs_", "동네예보"),
    ];
    if url.starts_with(SLIDE_IMG) {
        return "산림청 산사태".into();
    }
    let full = url.split('?').next().unwrap_or(url);
    let (host, path) = split_host(full);
    NAMES
        .iter()
        .find(|(k, _)| {
            path.contains(k)
                || ((*k == "typgis" || *k == "vworld" || *k == "sansatai") && host.contains(k))
        })
        .map(|(_, n)| n.to_string())
        .unwrap_or_else(|| {
            Some(path.rsplit('/').next().unwrap_or(""))
                .filter(|s| !s.is_empty())
                .unwrap_or("기상청")
                .to_string()
        })
}

/// 'https://host/path' → (host, '/path')
fn split_host(u: &str) -> (&str, &str) {
    match u.split_once("://") {
        Some((_, r)) => match r.find('/') {
            Some(i) => (&r[..i], &r[i..]),
            None => (r, ""),
        },
        None => ("", u),
    }
}

/// 퍼센트 · '+' 풀기(form-urlencoded — reqwest `query_pairs` 와 같은 뜻)
fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16)
                {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 주소의 (호스트, 경로, 인자)
pub fn parts(url: &str) -> (String, String, Vec<(String, String)>) {
    let (base, qs) = url.split_once('?').unwrap_or((url, ""));
    let (host, path) = split_host(base);
    let q = qs
        .split('&')
        .filter(|s| !s.is_empty())
        .map(|kv| {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            (pct_decode(k), pct_decode(v))
        })
        .collect();
    (host.to_ascii_lowercase(), path.to_string(), q)
}

/// 보고서만 쓰는 지도 서버 전용 주소(바깥 같은 길이 없다) — 산사태 위험도 그림 `gn-report://sansatai/slide-img?…`.
/// 직접 길로는 받지 않는다(`kma` 면 바로 실패 — 부르는 쪽이 산림청 길로 다시 받는다)
pub const SLIDE_IMG: &str = "gn-report://sansatai/slide-img";

/// 이 고르기가 다스리는 주소인가 — 기상청(`*.kma.go.kr` · `*.weather.go.kr`) + 지도 서버가 대신 줄 수 있는 바깥(조위 · 브이월드 · 산림청) + [`SLIDE_IMG`].
/// 아니면 고르기와 상관없이 그냥 받는다(지도 서버 /api/river 등)
pub fn governed(url: &str) -> bool {
    if url.starts_with("gn-report://") {
        return true;
    }
    let (host, path, _) = parts(url);
    let host = host.split(':').next().unwrap_or("");
    host.ends_with("kma.go.kr")
        || host == "weather.go.kr"
        || host.ends_with(".weather.go.kr")
        || (host == "apis.data.go.kr" && path.contains("surveyTideLevel"))
        || host == "api.vworld.kr"
        || host == "sansatai.forest.go.kr"
}

/// 키로 부르는 바깥인가 — 부를 때마다 그 키의 호출 한도가 준다(기상청 API 허브 · 공공데이터포털 조위 · 브이월드).
/// 날씨누리 · 태풍 지도 · 산림청은 키가 없어 한도와 상관없다
pub fn keyed(url: &str) -> bool {
    let (host, _, _) = parts(url);
    let host = host.split(':').next().unwrap_or("");
    (host.starts_with("apihub") && host.ends_with(".kma.go.kr"))
        || host == "apis.data.go.kr"
        || host == "api.vworld.kr"
}

/// 원문 열쇠 — 지도 서버 `kma.raw_key` 와 같아야 한다(인증키 · disp=0 · help=0 은 빼고 이름순)
pub fn raw_key(path: &str, params: &[(String, String)]) -> String {
    let mut q: Vec<(String, String)> = params
        .iter()
        .filter(|(k, v)| {
            !k.eq_ignore_ascii_case("authkey") && !((k == "disp" || k == "help") && v == "0")
        })
        .cloned()
        .collect();
    q.sort();
    format!(
        "{path}?{}",
        q.iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&")
    )
}

/// 지도 서버 길 하나 — `GET {GN_URL}{path}?{q}`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub path: &'static str,
    pub q: Vec<(String, String)>,
    /// 없으면(200 아님) 다음 길로 — 원자료 · 정시 관측 글. 아니면 이 답이 끝(없으면 이 자료만 직접 길로)
    pub soft: bool,
}

impl Route {
    fn new(path: &'static str, q: Vec<(String, String)>, soft: bool) -> Self {
        Route { path, q, soft }
    }
    /// 기다리는 시간 — 받아 둔 것은 5초, 대신 받기는 90초(늦은 작업 20초), 요청 때 바깥 한 번(조위 · 타일)은 30초
    fn wait(&self, slow: bool) -> Duration {
        Duration::from_secs(match (self.soft, self.path) {
            (true, _) => 5,
            (_, "/api/kma/pass") if slow => 25,
            (_, "/api/kma/pass") => 95,
            _ => 30,
        })
    }
}

fn without(q: &[(String, String)], drop: &[&str]) -> Vec<(String, String)> {
    q.iter()
        .filter(|(k, _)| !drop.iter().any(|d| k.eq_ignore_ascii_case(d)))
        .cloned()
        .collect()
}

/// 이 주소를 대신할 지도 서버 길(차례대로). 빈 목록 = 지도 서버에 길이 없다
pub fn routes(url: &str) -> Vec<Route> {
    let (host, path, q) = parts(url);
    let get = |k: &str| q.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone());
    let mut v = vec![];
    match host.as_str() {
        // 산사태 위험도 그림 — 산림청 iServer HAZARD 를 대신(보고서가 셈한 상자 그대로)
        "sansatai" if path == "/slide-img" => {
            v.push(Route::new("/api/report-data/slide-img", q, false))
        }
        // 조위 — 공공데이터포털과 같은 JSON. 키는 보내지 않는다
        "apis.data.go.kr" if path.contains("surveyTideLevel") => v.push(Route::new(
            "/api/report-data/tide",
            without(&q, &["serviceKey"]),
            false,
        )),
        // 브이월드 타일 `…/1.0.0/{키}/{층}/{z}/{행}/{열}.{확장자}` → x = 열, y = 행
        "api.vworld.kr" => {
            let seg: Vec<&str> = path.rsplit('/').take(4).collect(); // [열.ext, 행, z, 층]
            if let [col, row, z, layer] = seg[..] {
                let col = col.split('.').next().unwrap_or("");
                v.push(Route::new(
                    "/api/report-data/vworld-tile",
                    vec![
                        ("layer".into(), layer.into()),
                        ("z".into(), z.into()),
                        ("x".into(), col.into()),
                        ("y".into(), row.into()),
                    ],
                    false,
                ));
            }
        }
        PASS_HOST if path.starts_with("/api/typ0") => {
            if path.contains("wrn_now_data") && get("disp").as_deref() == Some("0") {
                let tm = get("tm").unwrap_or_default();
                let q = if tm.is_empty() {
                    vec![]
                } else {
                    vec![("tm".into(), tm)]
                };
                v.push(Route::new("/api/alerts/raw", q, true));
            }
            if GN_RAW.contains(&path.as_str()) {
                let key = raw_key(&path, &q);
                let rq = key
                    .split_once('?')
                    .map(|(_, b)| b.to_string())
                    .unwrap_or_default();
                v.push(Route::new(
                    "/api/kma/raw",
                    vec![("path".into(), path.clone()), ("q".into(), rq)],
                    true,
                ));
            }
            // 정시 관측 — 대시보드가 경남 56지점을 기상청 awsh 글 꼴로(var 없음 · RN · TA 만). 없으면(404) 대신 받기로
            if path.ends_with("/awsh.php")
                && matches!(get("var").as_deref(), None | Some("RN") | Some("TA"))
            {
                let mut aq = vec![("format".to_string(), "awsh".to_string())];
                aq.extend(without(&q, &["authKey"]));
                v.push(Route::new("/api/report-data/aws-hourly", aq, true));
            }
            let mut pq = vec![("path".to_string(), path)];
            pq.extend(without(&q, &["authKey"]));
            v.push(Route::new("/api/kma/pass", pq, false));
        }
        _ => {}
    }
    v
}

/// 지도 서버 한 번의 답
#[derive(Debug, Default)]
pub struct Resp {
    pub status: u16,
    /// `X-GN-Kma-Fail` · `X-GN-Upstream-Fail` — 지도 서버는 닿았고 그 뒤 바깥(기상청 · 조위 · 브이월드)이 실패.
    /// 그 답을 쓴다 — 같은 요청을 곧바로 되풀이하지 않는다
    pub kma_fail: bool,
    /// 머리 `x-anal`(산사태 그림의 산림청 분석 시각 `YYYYMMDDHH`)
    pub anal: Option<String>,
    pub body: Vec<u8>,
}

#[derive(Debug)]
pub enum NetErr {
    /// 연결이 안 됨(주소 · 망)
    Connect,
    /// 기다리다 끊김(연결은 됨)
    Timeout,
    /// 그 밖(열쇠 · 설정 없음 · 읽기 실패) — 까닭
    Other(String),
}

impl NetErr {
    pub fn why(&self) -> String {
        match self {
            NetErr::Connect => "닿지 않음".into(),
            NetErr::Timeout => "응답 없음(시간 초과)".into(),
            NetErr::Other(s) => s.clone(),
        }
    }
}

/// 실제로 보내는 쪽 — 서버 · 앱이 저마다(reqwest 판 · TLS 가 다르다)
pub trait Transport: Sync {
    /// 지도 서버가 쓸 수 있나(주소 · 열쇠가 있다)
    fn server_ready(&self) -> bool;
    /// 지도 서버 `GET {GN_URL}{path}?{query}` — `X-GN-Key` 는 보내는 쪽이 붙인다
    fn server(
        &self,
        path: &str,
        query: &[(String, String)],
        timeout: Duration,
    ) -> impl Future<Output = Result<Resp, NetErr>> + Send;
    /// 직접(기상청 · 조위 · 브이월드 · 산림청) — 주소 끝 `authKey=` · `{DATA_GO_KR_KEY}` · `{VWORLD_KEY}` 를 제 키로 채운다(키가 없으면 부르지 않고 실패).
    /// 기다리는 시간 · 다시 묻기 · 동시 자리는 보내는 쪽 몫. `slow` = 오래 걸린 작업(한 번만 · 짧게)
    fn kma(&self, url: &str, slow: bool) -> impl Future<Output = Result<Vec<u8>, String>> + Send;
    /// 잠깐 쉬기 — 여기(core)에는 시계가 없다
    fn pause(&self, d: Duration) -> impl Future<Output = ()> + Send;
}

/// 갈래 상태 — 서버 · 앱 하나에 하나. 서버 갈래 쉬는 때 · 마지막으로 쓴 갈래 · 갈래별 성공/실패
#[derive(Default)]
pub struct Health {
    m: Mutex<HealthIn>,
}

#[derive(Default)]
struct HealthIn {
    down_until: Option<Instant>,
    last: Option<(Track, String, bool, SystemTime)>,
    n: [(u64, u64); 2],
    server_err: Option<(String, SystemTime)>,
    server_ok_at: Option<SystemTime>,
}

fn idx(t: Track) -> usize {
    match t {
        Track::Server => 0,
        Track::Kma => 1,
    }
}

fn ago(t: SystemTime) -> u64 {
    SystemTime::now()
        .duration_since(t)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Health {
    fn lock(&self) -> std::sync::MutexGuard<'_, HealthIn> {
        self.m.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 서버 갈래가 쉬는 중인가(`auto` 만 본다)
    pub fn down(&self) -> bool {
        self.lock().down_until.is_some_and(|t| Instant::now() < t)
    }

    fn set_down(&self, why: &str) {
        let mut h = self.lock();
        h.down_until = Some(Instant::now() + AUTO);
        h.server_err = Some((why.to_string(), SystemTime::now()));
    }

    /// 한 번 받은 결과 — 어느 갈래로, 무슨 자료, 됐나
    pub fn note(&self, track: Track, item: &str, ok: bool, why: &str) {
        let mut h = self.lock();
        let c = &mut h.n[idx(track)];
        if ok {
            c.0 += 1
        } else {
            c.1 += 1
        }
        h.last = Some((track, item.to_string(), ok, SystemTime::now()));
        if track == Track::Server {
            if ok {
                h.server_ok_at = Some(SystemTime::now());
            } else if !why.is_empty() {
                h.server_err = Some((why.to_string(), SystemTime::now()));
            }
        }
    }

    /// 마지막으로 쓴 갈래
    pub fn last_track(&self) -> Option<Track> {
        self.lock().last.as_ref().map(|l| l.0)
    }

    /// 상태 API 용 — `{mode, mode_label, from, via_server, server: {ready, state, ok, fail, down_left, last_error, last_ok_ago}, kma: {ok, fail}, last: {track, label, item, ok, ago}}`.
    /// `via_server` = 당분간 서버 경유 안내 글(아니면 null) — 켜져 있는 동안 `mode` 는 저장된 고르기일 뿐 쓰이지 않는다
    pub fn json(&self, mode: DataSource, from: &str, server_ready: bool) -> Value {
        let h = self.lock();
        let left = h
            .down_until
            .and_then(|t| t.checked_duration_since(Instant::now()))
            .map(|d| d.as_secs());
        let state = if !server_ready {
            "off"
        } else if left.is_some() {
            "down"
        } else if h.server_ok_at.is_some()
            && h.server_err
                .as_ref()
                .is_none_or(|e| Some(e.1) <= h.server_ok_at)
        {
            "ok"
        } else if h.server_err.is_some() {
            "error"
        } else {
            "unknown"
        };
        json!({
            "mode": mode.as_str(), "mode_label": mode.label(), "from": from,
            "via_server": VIA_SERVER.then_some(VIA_SERVER_NOTE),
            "server": {
                "ready": server_ready, "state": state, "ok": h.n[0].0, "fail": h.n[0].1, "down_left": left,
                "last_error": h.server_err.as_ref().map(|e| json!({"why": e.0, "ago": ago(e.1)})),
                "last_ok_ago": h.server_ok_at.map(ago),
            },
            "kma": {"ok": h.n[1].0, "fail": h.n[1].1},
            "last": h.last.as_ref().map(|(t, i, ok, at)| json!({"track": t.as_str(), "label": t.label(), "item": i, "ok": ok, "ago": ago(*at)})),
        })
    }
}

/// 한 주소를 받은 결과 — 어느 갈래였나 · 서버에서 직접으로 물러섰으면 그 까닭(로그용, 비밀 없음)
#[derive(Debug)]
pub struct Got {
    pub r: Result<Vec<u8>, String>,
    /// 답을 낸 갈래(아예 못 부르고 끝났으면 None — 예: '서버만'인데 길 없음)
    pub track: Option<Track>,
    pub fell_back: Option<String>,
    /// 지도 서버 답의 `x-anal`(산사태 그림)
    pub anal: Option<String>,
}

impl Got {
    fn new(r: Result<Vec<u8>, String>, track: Option<Track>, fell_back: Option<String>) -> Self {
        Got {
            r,
            track,
            fell_back,
            anal: None,
        }
    }
}

/// 지도 서버에만 있는 길(gn-report://…)을 지도 서버를 쓰지 않는 때(기상청 직접 · 서버 쉼) 건너뛴 까닭 — 못 받은 것이 아니다.
/// 부르는 쪽이 직접 길(산림청 등)로 따로 받으므로 '기상청 못 받음' 집계에 넣지 않는다(app kma.rs JobFetch)
pub const SERVER_ONLY: &str = "지도 서버 길만 있는 자료(직접 길은 부르는 쪽이 따로)";

/// 서버 갈래 한 번의 끝
enum Tried {
    /// 답이 났다(성공이든 '바깥 실패'든 그 답을 쓴다)
    Done(Got),
    /// 서버로는 못 받았다
    Fail { why: String, bad: Bad },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bad {
    /// 닿지 않음 · 5xx — 잠깐 뒤에는 될 수 있다
    Down,
    /// 열쇠 거절(401 · 403) — 다시 물어도 같다
    Key,
    /// 그 자료만 없다(그 밖 4xx) — 서버는 멀쩡하다
    Item,
}

/// 지도 서버 길을 차례로 — `soft` 길은 200 이 아니면 다음 길, 마지막 길의 200 이나 '바깥 실패'(502 + X-GN-*-Fail)는 그 답을 쓴다
async fn by_server<T: Transport>(
    t: &T,
    health: &Health,
    it: &str,
    rs: &[Route],
    slow: bool,
) -> Tried {
    let mut why = String::new();
    let mut bad = Bad::Down;
    for r in rs {
        match t.server(r.path, &r.q, r.wait(slow)).await {
            Ok(x) if x.status == 200 && !(r.soft && x.body.is_empty()) => {
                health.note(Track::Server, it, true, "");
                let mut g = Got::new(Ok(x.body), Some(Track::Server), None);
                g.anal = x.anal;
                return Tried::Done(g);
            }
            Ok(x) if x.status == 401 || x.status == 403 => {
                why = format!("열쇠 거절 HTTP {}", x.status);
                bad = Bad::Key;
                break;
            }
            Ok(x) if r.soft => why = format!("HTTP {}", x.status), // 다음 길
            Ok(x) if x.kma_fail => {
                health.note(Track::Server, it, true, ""); // 지도 서버는 답했다(바깥 실패도 그 답)
                let e = format!("HTTP {}(지도 서버 경유)", x.status);
                return Tried::Done(Got::new(Err(e), Some(Track::Server), None));
            }
            Ok(x) => {
                why = format!("HTTP {}", x.status);
                bad = if x.status >= 500 {
                    Bad::Down
                } else {
                    Bad::Item
                };
            }
            Err(NetErr::Connect) => {
                why = NetErr::Connect.why();
                break;
            }
            Err(e) if r.soft => why = e.why(), // 받아 둔 길이 늦다 — 다음 길
            Err(NetErr::Timeout) => {
                // 지도 서버가 바깥을 기다리다 — 같은 바깥을 또 두드리지 않는다
                let e = "응답 없음(지도 서버 경유)";
                health.note(Track::Server, it, false, e);
                return Tried::Done(Got::new(Err(e.into()), Some(Track::Server), None));
            }
            Err(e) => why = e.why(),
        }
    }
    Tried::Fail { why, bad }
}

/// 주소 하나([`governed`])를 고른 곳에서. `slow` = 오래 걸린 작업(지도 서버 대신 받기는 25초, 직접은 한 번만)
///
/// 서버 갈래: 길을 차례로([`by_server`]). 마지막 길이 4xx(401 · 403 밖)면 그 자료만 없는 것 — 서버를 쉬게 하지 않고 이 자료만 직접 길로(`auto`).
/// 닿지 않음 · 5xx · 열쇠 거절이면 `auto` 는 2분 동안 직접 길만, `server` 는 실패.
///
/// 당분간 서버 경유([`VIA_SERVER`]) 동안은 키로 부르는 바깥([`keyed`])을 직접 묻지 않는다 — 서버로 못 받으면 안내와 함께 실패.
/// 키 없는 바깥(날씨누리 · 태풍 지도 · 산림청)은 '기상청 직접만'이어도 서버 먼저, 안 되면 직접.
pub async fn fetch<T: Transport>(
    t: &T,
    mode: DataSource,
    health: &Health,
    url: &str,
    slow: bool,
) -> Got {
    fetch_as(t, mode, health, url, slow, VIA_SERVER).await
}

async fn fetch_as<T: Transport>(
    t: &T,
    mode: DataSource,
    health: &Health,
    url: &str,
    slow: bool,
    via: bool,
) -> Got {
    let it = item(url);
    let rs = routes(url);
    let server_only_path = url.starts_with("gn-report://");
    let hold = via && keyed(url);
    let mode = via_mode(mode, via);
    if hold {
        let miss = if !t.server_ready() {
            Some("gisang.day 열쇠(GN_SERVER_KEY · GN_API_KEY)가 없어 못 받습니다")
        } else if rs.is_empty() {
            Some("gisang.day 서버에 이 자료를 받는 길이 없습니다")
        } else {
            None
        };
        if let Some(m) = miss {
            return Got::new(Err(format!("{it} — {m} · {VIA_SERVER_NOTE}")), None, None);
        }
    }
    let use_server = match mode {
        _ if hold => true,
        DataSource::KmaOnly => false,
        DataSource::ServerOnly => {
            if !t.server_ready() {
                let e = format!(
                    "{it} — '서버만'인데 지도 서버 주소 · 열쇠(GN_URL · GN_API_KEY)가 없습니다"
                );
                return Got::new(Err(e), None, None);
            }
            if rs.is_empty() {
                let e = format!(
                    "{it} — '서버만'인데 지도 서버에 이 자료를 받는 길이 없습니다('서버 먼저'면 직접 받습니다)"
                );
                return Got::new(Err(e), None, None);
            }
            true
        }
        DataSource::Auto => t.server_ready() && !rs.is_empty() && !health.down(),
    };
    let mut fell_back = None;
    if use_server {
        let mut r = by_server(t, health, &it, &rs, slow).await;
        // 물러설 직접 길이 없으니 서버가 막 다시 뜨는 중이면 한 번만 더 — 조금 전에도 안 됐으면(2분 안) 기다리지 않는다
        if hold && matches!(&r, Tried::Fail { bad: Bad::Down, .. }) && !health.down() {
            t.pause(AGAIN).await;
            r = by_server(t, health, &it, &rs, slow).await;
        }
        let (why, bad) = match r {
            Tried::Done(g) => return g,
            Tried::Fail { why, bad } => (why, bad),
        };
        health.note(Track::Server, &it, false, &why);
        if hold {
            if bad == Bad::Down {
                health.set_down(&why);
            }
            let e = format!("{it} — gisang.day 서버에서 못 받음({why}) · {VIA_SERVER_NOTE}");
            return Got::new(Err(e), Some(Track::Server), None);
        }
        if mode == DataSource::ServerOnly {
            let e = format!("{it} — 지도 서버 안 됨({why}) · '서버만'이라 직접 묻지 않습니다");
            return Got::new(Err(e), Some(Track::Server), None);
        }
        if bad == Bad::Item {
            fell_back = Some(format!("지도 서버에 이 자료 없음({why}) — 이 자료만 직접"));
        } else {
            health.set_down(&why);
            fell_back = Some(format!(
                "지도 서버 안 됨({why}) — {}분 동안 직접",
                AUTO.as_secs() / 60
            ));
        }
    }
    if server_only_path {
        let e = format!("{it} — {SERVER_ONLY}");
        return Got::new(Err(e), None, fell_back);
    }
    let r = t.kma(url, slow).await;
    health.note(
        Track::Kma,
        &it,
        r.is_ok(),
        r.as_ref().err().map(String::as_str).unwrap_or(""),
    );
    Got::new(r, Some(Track::Kma), fell_back)
}

/// 서버 경유 동안 실제로 쓰는 고르기 — '기상청 직접만'은 서버 먼저로 본다(키 없는 바깥도 받아 둔 것이 있으면 서버에서)
fn via_mode(mode: DataSource, via: bool) -> DataSource {
    if via && mode == DataSource::KmaOnly {
        DataSource::Auto
    } else {
        mode
    }
}

/// 날씨누리 특보 지도 [발효현황, 예비특보] — 지도 서버 `/api/report-data/nuri`(kind warn · pre) → `nuri/img`.
/// 둘 다 못 받으면 Err(까닭)
pub async fn nuri_from_server<T: Transport>(t: &T) -> Result<Vec<Option<Vec<u8>>>, String> {
    let r = t
        .server("/api/report-data/nuri", &[], Duration::from_secs(10))
        .await
        .map_err(|e| e.why())?;
    if r.status != 200 {
        return Err(format!("HTTP {}", r.status));
    }
    let v: Value = serde_json::from_slice(&r.body).map_err(|_| "답을 못 읽음".to_string())?;
    let imgs = v["images"].as_array().cloned().unwrap_or_default();
    let mut out = vec![];
    for kind in ["warn", "pre"] {
        let name = imgs
            .iter()
            .find(|x| x["kind"] == kind)
            .and_then(|x| x["name"].as_str())
            .map(String::from);
        let mut got = None;
        if let Some(n) = name
            && let Ok(x) = t
                .server(
                    "/api/report-data/nuri/img",
                    &[("name".into(), n)],
                    Duration::from_secs(20),
                )
                .await
            && x.status == 200
            && crate::natural::is_image(&x.body)
        {
            got = Some(x.body);
        }
        out.push(got);
    }
    if out.iter().all(Option::is_none) {
        Err("받아 둔 지도가 없음".into())
    } else {
        Ok(out)
    }
}

/// 날씨누리 특보 지도 — 고른 곳대로. `direct` = 날씨누리에 직접(보내는 쪽이 짠다). → (지도 둘, 로그 한 줄)
pub async fn nuri_maps<T, F, Fut>(
    t: &T,
    mode: DataSource,
    health: &Health,
    direct: F,
) -> (Vec<Option<Vec<u8>>>, String)
where
    T: Transport,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Vec<Option<Vec<u8>>>>,
{
    const IT: &str = "날씨누리 특보 지도";
    let mode = via_mode(mode, VIA_SERVER); // 키가 없는 자료라 서버에 없으면 날씨누리에 직접
    let try_server = match mode {
        DataSource::KmaOnly => false,
        DataSource::ServerOnly => true,
        DataSource::Auto => t.server_ready() && !health.down(),
    };
    let mut why = String::new();
    if try_server {
        if !t.server_ready() {
            return (
                vec![None, None],
                format!("{IT} — '서버만'인데 지도 서버 주소 · 열쇠가 없습니다"),
            );
        }
        match nuri_from_server(t).await {
            Ok(m) => {
                health.note(Track::Server, IT, true, "");
                return (m, format!("{IT} — 지도 서버"));
            }
            Err(e) => {
                health.note(Track::Server, IT, false, "");
                if mode == DataSource::ServerOnly {
                    return (
                        vec![None, None],
                        format!(
                            "{IT} — 지도 서버에서 못 받음({e}) · '서버만'이라 날씨누리에 직접 묻지 않습니다"
                        ),
                    );
                }
                why = format!(" (지도 서버 못 받음: {e})");
            }
        }
    }
    let m = direct().await;
    health.note(Track::Kma, IT, m.iter().any(Option::is_some), "");
    (m, format!("{IT} — 날씨누리 직접{why}"))
}

/// [연결 확인] — 두 갈래를 다 본다. → `{server: {ok, msg}, kma: {ok, msg}}`. 당분간 서버 경유 동안 기상청은 부르지 않는다(`kma.ok` = null)
pub async fn check<T: Transport>(t: &T) -> Value {
    check_as(t, VIA_SERVER).await
}

async fn check_as<T: Transport>(t: &T, via: bool) -> Value {
    let server = if !t.server_ready() {
        json!({"ok": false, "msg": "지도 서버 주소 · 열쇠(GN_URL · GN_API_KEY)가 없습니다"})
    } else {
        match t
            .server("/api/alerts/raw", &[], Duration::from_secs(8))
            .await
        {
            Ok(r) if r.status == 200 => {
                json!({"ok": true, "msg": "정상 — 서버에 닿았고 열쇠를 받았습니다"})
            }
            Ok(r) if r.status == 404 => {
                json!({"ok": true, "msg": "닿음 · 열쇠 받음(지금 특보 원자료는 없음)"})
            }
            Ok(r) if r.status == 401 || r.status == 403 => {
                json!({"ok": false, "msg": format!("서버는 닿았는데 열쇠를 거절했습니다(HTTP {})", r.status)})
            }
            Ok(r) => json!({"ok": false, "msg": format!("서버 답 HTTP {}", r.status)}),
            Err(e) => json!({"ok": false, "msg": format!("서버에 {}", e.why())}),
        }
    };
    if via {
        return json!({"server": server, "kma": {"ok": null, "msg": format!("부르지 않음 — {VIA_SERVER_NOTE}")}});
    }
    let url = format!(
        "{}/api/typ01/url/wrn_now_data.php?fe=f&tm=&disp=0&help=0&authKey=",
        crate::kma::HOST
    );
    let kma = match t.kma(&url, true).await {
        Ok(b) if b.len() > 100 => json!({"ok": true, "msg": "정상 — 기상청 응답 확인"}),
        Ok(_) => json!({"ok": false, "msg": "응답이 비었습니다(기관용 키인지 확인)"}),
        Err(e) => json!({"ok": false, "msg": e}),
    };
    json!({"server": server, "kma": kma})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn parse_and_prefs() {
        assert_eq!(DataSource::parse("Server"), Some(DataSource::ServerOnly));
        assert_eq!(DataSource::parse("kma_only"), Some(DataSource::KmaOnly));
        assert_eq!(DataSource::parse("x"), None);
        let p = |v: Value| v.as_object().cloned().unwrap();
        assert_eq!(DataSource::from_prefs(&p(json!({}))), DataSource::Auto);
        assert_eq!(
            DataSource::from_prefs(&p(json!({"kma_first": "kma"}))),
            DataSource::KmaOnly
        );
        assert_eq!(
            DataSource::from_prefs(&p(json!({"kma_first": "kma", "data_source": "auto"}))),
            DataSource::Auto
        );
        assert_eq!(
            DataSource::resolve(Some("kma"), &p(json!({"data_source": "server"}))),
            (DataSource::KmaOnly, "env")
        );
        assert_eq!(
            DataSource::resolve(Some("??"), &p(json!({"data_source": "server"}))),
            (DataSource::ServerOnly, "file")
        );
        assert_eq!(
            DataSource::resolve(None, &p(json!({}))),
            (DataSource::Auto, "default")
        );
        assert_eq!(DataSource::KmaOnly.to_prefs()["kma_first"], "kma");
        assert_eq!(DataSource::ServerOnly.to_prefs()["kma_first"], "server");
    }

    #[test]
    fn routes_and_items() {
        let h = "https://apihub-pub.kma.go.kr";
        let r = routes(&format!(
            "{h}/api/typ01/url/wrn_now_data.php?fe=f&tm=202612070000&disp=0&help=1&authKey="
        ));
        assert_eq!(
            (r[0].path, r[0].q.clone(), r[0].soft),
            (
                "/api/alerts/raw",
                vec![("tm".into(), "202612070000".into())],
                true
            )
        );
        assert_eq!(r[1].path, "/api/kma/pass");
        let r = routes(&format!(
            "{h}/api/typ01/cgi-bin/url/nph-aws2_min?tm2=1&stn=0&disp=0&help=0&authKey="
        ));
        assert_eq!(r[0].path, "/api/kma/raw");
        assert_eq!(r[0].q[1], ("q".to_string(), "stn=0&tm2=1".to_string()));
        assert_eq!(
            r[1].q[0],
            (
                "path".to_string(),
                "/api/typ01/cgi-bin/url/nph-aws2_min".to_string()
            )
        );
        assert!(!r[1].q.iter().any(|(k, _)| k == "authKey"));
        assert!(routes("https://www.weather.go.kr/w/wnuri-fct2021/weather/warning.do").is_empty());
        assert!(routes("https://typgis.kma.go.kr/typhoon/typhoon/wms?a=1").is_empty());
        assert_eq!(
            item("https://www.weather.go.kr/w/wnuri-fct2021/weather/warning.do"),
            "날씨누리 특보 지도"
        );
        assert_eq!(
            item(&format!("{h}/api/typ01/url/fct_afs_dl.php?reg=&authKey=")),
            "단기 · 중기예보"
        );
        assert_eq!(
            item(&format!("{h}/api/typ01/url/unknown.php?a=aws")),
            "unknown.php"
        );
        assert_eq!(
            item("https://typgis.kma.go.kr/typhoon/typhoon/wms?x"),
            "태풍 지도"
        );
        assert!(
            governed("https://www.weather.go.kr/x")
                && governed(&format!("{h}/a"))
                && governed(
                    "https://api.vworld.kr/req/wmts/1.0.0/{VWORLD_KEY}/Satellite/10/395/873.jpeg"
                )
                && governed(SLIDE_IMG)
                && !governed("http://127.0.0.1:8002/api/river")
        );
        assert_eq!(
            parts("https://a.b/p?x=%2F+1&y").2,
            vec![("x".into(), "/ 1".into()), ("y".into(), String::new())]
        );
        assert_eq!(
            raw_key(
                "/p",
                &[
                    ("b".into(), "2".into()),
                    ("authKey".into(), "k".into()),
                    ("help".into(), "0".into()),
                    ("a".into(), "1".into())
                ]
            ),
            "/p?a=1&b=2"
        );
    }

    /// 가짜 보내는 쪽 — 지도 서버 답을 정해 두고, 기상청 직접 부른 수를 센다
    struct Fake {
        ready: bool,
        server: fn(&str) -> Result<Resp, NetErr>,
        kma_calls: AtomicUsize,
        server_calls: AtomicUsize,
        pauses: AtomicUsize,
    }

    impl Fake {
        /// (지도 서버 부른 수, 직접 부른 수, 쉰 수)
        fn counts(&self) -> (usize, usize, usize) {
            let n = |a: &AtomicUsize| a.load(Ordering::SeqCst);
            (n(&self.server_calls), n(&self.kma_calls), n(&self.pauses))
        }
    }

    impl Transport for Fake {
        fn server_ready(&self) -> bool {
            self.ready
        }
        async fn server(
            &self,
            path: &str,
            _q: &[(String, String)],
            _t: Duration,
        ) -> Result<Resp, NetErr> {
            self.server_calls.fetch_add(1, Ordering::SeqCst);
            (self.server)(path)
        }
        async fn kma(&self, _url: &str, _slow: bool) -> Result<Vec<u8>, String> {
            self.kma_calls.fetch_add(1, Ordering::SeqCst);
            Ok(b"KMA".to_vec())
        }
        async fn pause(&self, _d: Duration) {
            self.pauses.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn fake(ready: bool, server: fn(&str) -> Result<Resp, NetErr>) -> Fake {
        Fake {
            ready,
            server,
            kma_calls: AtomicUsize::new(0),
            server_calls: AtomicUsize::new(0),
            pauses: AtomicUsize::new(0),
        }
    }

    /// 아주 작은 실행기 — 가짜는 바로 끝나는 future 만 낸다
    fn run<F: Future>(f: F) -> F::Output {
        use std::task::{Context, Poll, Waker};
        let mut f = std::pin::pin!(f);
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
        }
    }

    const U: &str = "https://apihub-pub.kma.go.kr/api/typ01/url/fct_afs_dl.php?reg=&authKey=";
    const NURI: &str = "https://www.weather.go.kr/w/wnuri-fct2021/weather/warning.do";

    fn ok(_: &str) -> Result<Resp, NetErr> {
        Ok(Resp {
            status: 200,
            body: b"GN".to_vec(),
            ..Default::default()
        })
    }
    fn down(_: &str) -> Result<Resp, NetErr> {
        Err(NetErr::Connect)
    }

    #[test]
    fn modes() {
        // 서버 먼저 — 서버가 되면 서버
        let (t, h) = (fake(true, ok), Health::default());
        let g = run(fetch_as(&t, DataSource::Auto, &h, U, false, false));
        assert_eq!(
            (g.r.unwrap(), g.track),
            (b"GN".to_vec(), Some(Track::Server))
        );
        assert_eq!(h.last_track(), Some(Track::Server));
        // 서버 먼저 — 서버가 안 되면 기상청, 그 뒤 2분은 서버를 부르지 않는다
        let (t, h) = (fake(true, down), Health::default());
        let g = run(fetch_as(&t, DataSource::Auto, &h, U, false, false));
        assert_eq!(g.track, Some(Track::Kma));
        assert!(g.fell_back.unwrap().contains("닿지 않음"));
        run(fetch_as(&t, DataSource::Auto, &h, U, false, false));
        assert_eq!(
            (
                t.server_calls.load(Ordering::SeqCst),
                t.kma_calls.load(Ordering::SeqCst)
            ),
            (1, 2)
        );
        assert_eq!(
            h.json(DataSource::Auto, "default", true)["server"]["state"],
            "down"
        );
        // 서버만 — 서버가 안 되면 실패, 기상청은 부르지 않는다
        let (t, h) = (fake(true, down), Health::default());
        let e = run(fetch_as(&t, DataSource::ServerOnly, &h, U, false, false))
            .r
            .unwrap_err();
        assert!(e.contains("단기 · 중기예보") && e.contains("서버만"), "{e}");
        assert_eq!(t.kma_calls.load(Ordering::SeqCst), 0);
        // 서버만 — 길 없는 자료는 이름을 대며 실패 · 서버 먼저는 기상청으로
        let (t, h) = (fake(true, ok), Health::default());
        let e = run(fetch_as(&t, DataSource::ServerOnly, &h, NURI, false, false))
            .r
            .unwrap_err();
        assert!(
            e.starts_with("날씨누리 특보 지도") && e.contains("길이 없습니다"),
            "{e}"
        );
        let g = run(fetch_as(&t, DataSource::Auto, &h, NURI, false, false));
        assert_eq!((g.track, g.fell_back), (Some(Track::Kma), None));
        // 서버만 — 열쇠 · 주소가 없으면
        let t = fake(false, ok);
        assert!(
            run(fetch_as(&t, DataSource::ServerOnly, &h, U, false, false))
                .r
                .unwrap_err()
                .contains("GN_API_KEY")
        );
        // 서버 먼저 — 열쇠가 없으면 그냥 기상청
        assert_eq!(
            run(fetch_as(&t, DataSource::Auto, &h, U, false, false)).track,
            Some(Track::Kma)
        );
        // 기상청 직접만 — 서버를 부르지 않는다
        let t = fake(true, ok);
        assert_eq!(
            run(fetch_as(&t, DataSource::KmaOnly, &h, U, false, false)).track,
            Some(Track::Kma)
        );
        assert_eq!(t.server_calls.load(Ordering::SeqCst), 0);
    }

    /// 당분간 서버 경유 — 무엇을 골랐든 키로 부르는 바깥은 직접 묻지 않는다
    #[test]
    fn via_server_never_calls_keyed_directly() {
        let via =
            |t: &Fake, m: DataSource, h: &Health, u: &str| run(fetch_as(t, m, h, u, false, true));
        let tide = "https://apis.data.go.kr/1192136/surveyTideLevel/GetSurveyTideLevelApiService?serviceKey={DATA_GO_KR_KEY}&obsCode=DT_0062&reqDate=20261207";
        for m in DataSource::ALL {
            // 서버가 되면 서버에서
            let (t, h) = (fake(true, ok), Health::default());
            let g = via(&t, m, &h, U);
            assert_eq!(
                (g.r.unwrap(), g.track),
                (b"GN".to_vec(), Some(Track::Server))
            );
            assert_eq!(t.counts(), (1, 0, 0), "{m:?}");
            // 서버가 안 되면 잠깐 뒤 한 번 더 묻고 안내와 함께 실패 — 그 뒤 2분은 기다리지 않고 한 번씩만
            let (t, h) = (fake(true, down), Health::default());
            let g = via(&t, m, &h, U);
            let e = g.r.unwrap_err();
            assert!(
                e.contains("단기 · 중기예보")
                    && e.contains("닿지 않음")
                    && e.contains(VIA_SERVER_NOTE),
                "{e}"
            );
            assert_eq!((g.track, g.fell_back), (Some(Track::Server), None));
            assert_eq!(t.counts(), (2, 0, 1), "{m:?}");
            assert!(via(&t, m, &h, U).r.is_err());
            assert_eq!(t.counts(), (3, 0, 1), "{m:?}");
            // 그 자료만 없으면(404) 그것만 실패 — 서버를 쉬게 하지 않는다
            let (t, h) = (fake(true, by_path), Health::default());
            assert!(via(&t, m, &h, tide).r.unwrap_err().contains("404"));
            assert_eq!((t.counts(), h.down()), ((1, 0, 0), false), "{m:?}");
            // 열쇠가 없으면 부르지 않고 어느 열쇠인지 말한다
            let t = fake(false, ok);
            let e = via(&t, m, &h, U).r.unwrap_err();
            assert!(
                e.contains("GN_SERVER_KEY") && e.contains(VIA_SERVER_NOTE),
                "{e}"
            );
            assert_eq!(t.counts(), (0, 0, 0), "{m:?}");
        }
        // 열쇠 거절 · 기상청 실패는 다시 물어도 같다 — 쉬지 않는다
        let denied = |_: &str| {
            Ok(Resp {
                status: 401,
                ..Default::default()
            })
        };
        let (t, h) = (fake(true, denied), Health::default());
        assert!(
            via(&t, DataSource::Auto, &h, U)
                .r
                .unwrap_err()
                .contains("401")
        );
        assert_eq!(t.counts(), (1, 0, 0));
        let kma = |_: &str| {
            Ok(Resp {
                status: 502,
                kma_fail: true,
                ..Default::default()
            })
        };
        let (t, h) = (fake(true, kma), Health::default());
        assert!(
            via(&t, DataSource::KmaOnly, &h, U)
                .r
                .unwrap_err()
                .contains("502")
        );
        assert_eq!(t.counts(), (1, 0, 0));
        // 키 없는 바깥은 한도와 상관없다 — '기상청 직접만'이어도 서버 먼저, 길이 없으면 직접. '서버만'은 그대로
        let (t, h) = (fake(true, by_path), Health::default());
        let slide = format!("{SLIDE_IMG}?srs=3857&bbox=1,2,3,4&w=5&h=6");
        assert_eq!(via(&t, DataSource::KmaOnly, &h, &slide).r.unwrap(), b"PNG");
        assert_eq!(
            via(&t, DataSource::KmaOnly, &h, NURI).track,
            Some(Track::Kma)
        );
        assert!(via(&t, DataSource::ServerOnly, &h, NURI).r.is_err());
        assert_eq!(t.counts(), (1, 1, 0));
        // 연결 확인도 기상청은 부르지 않는다
        let v = run(check_as(&t, true));
        assert_eq!(
            (v["server"]["ok"].as_bool(), &v["kma"]["ok"]),
            (Some(true), &Value::Null),
            "{v}"
        );
        assert_eq!(t.counts().1, 1);
    }

    #[test]
    fn keyed_hosts() {
        for u in [
            U,
            "https://apihub.kma.go.kr/api/typ01/x",
            "https://apis.data.go.kr/1192136/surveyTideLevel/a",
            "https://api.vworld.kr/req/wmts/1.0.0/{VWORLD_KEY}/Hybrid/10/395/873.png",
        ] {
            assert!(keyed(u), "{u}");
        }
        for u in [
            NURI,
            SLIDE_IMG,
            "https://typgis.kma.go.kr/typhoon/typhoon/wms?a=1",
            "https://sansatai.forest.go.kr/mhms_pub/x.do",
            "https://gisang.day/api/kma/pass?path=/api/typ01/x",
        ] {
            assert!(!keyed(u), "{u}");
        }
    }

    #[test]
    fn pass_kma_fail_is_final() {
        let t = fake(true, |_| {
            Ok(Resp {
                status: 502,
                kma_fail: true,
                ..Default::default()
            })
        });
        let h = Health::default();
        let g = run(fetch_as(&t, DataSource::Auto, &h, U, false, false));
        assert!(g.r.unwrap_err().contains("502"));
        assert_eq!(
            (g.track, t.kma_calls.load(Ordering::SeqCst)),
            (Some(Track::Server), 0)
        );
        assert!(!h.down());
    }

    #[test]
    fn nuri_by_mode() {
        let direct = || async { vec![Some(b"D".to_vec()), None] };
        let (t, h) = (fake(true, down), Health::default());
        let (m, log) = run(nuri_maps(&t, DataSource::Auto, &h, direct));
        assert_eq!(m[0].as_deref(), Some(&b"D"[..]));
        assert!(log.contains("직접") && log.contains("닿지 않음"), "{log}");
        let (m, log) = run(nuri_maps(&t, DataSource::ServerOnly, &h, direct));
        assert!(
            m.iter().all(Option::is_none) && log.contains("서버만"),
            "{log}"
        );
    }

    #[test]
    fn report_data_routes() {
        let h = "https://apihub-pub.kma.go.kr";
        // 정시 관측 — awsh 글 꼴(인자 그대로 · 키 빼고) → 없으면 대신 받기
        let r = routes(&format!(
            "{h}/api/typ01/url/awsh.php?var=RN&tm=202612070100&help=0&authKey="
        ));
        assert_eq!(r[0].path, "/api/report-data/aws-hourly");
        assert_eq!(r[0].q[0], ("format".to_string(), "awsh".to_string()));
        assert!(r[0].soft && !r[0].q.iter().any(|(k, _)| k == "authKey"));
        assert_eq!(r[1].path, "/api/kma/pass");
        assert_eq!(
            routes(&format!("{h}/api/typ01/url/awsh.php?var=WS&tm=1&authKey="))[0].path,
            "/api/kma/pass"
        );
        // 조위 — 키는 보내지 않는다
        let r = routes(
            "https://apis.data.go.kr/1192136/surveyTideLevel/GetSurveyTideLevelApiService?serviceKey={DATA_GO_KR_KEY}&type=json&obsCode=DT_0062&reqDate=20261207&min=10",
        );
        assert_eq!(r[0].path, "/api/report-data/tide");
        assert!(!r[0].q.iter().any(|(k, _)| k == "serviceKey"));
        assert!(r[0].q.contains(&("obsCode".into(), "DT_0062".into())));
        // 브이월드 — 주소는 행 · 열, 경로 인자는 x = 열 · y = 행
        let r = routes("https://api.vworld.kr/req/wmts/1.0.0/{VWORLD_KEY}/Hybrid/10/395/873.png");
        assert_eq!(
            r[0].q,
            vec![
                ("layer".to_string(), "Hybrid".to_string()),
                ("z".into(), "10".into()),
                ("x".into(), "873".into()),
                ("y".into(), "395".into())
            ]
        );
        assert_eq!(
            item("https://api.vworld.kr/req/wmts/1.0.0/k/Hybrid/10/395/873.png"),
            "브이월드 지도"
        );
        let r = routes(&format!("{SLIDE_IMG}?srs=3857&bbox=1,2,3,4&w=5&h=6"));
        assert_eq!((r[0].path, r[0].q.len()), ("/api/report-data/slide-img", 4));
        assert!(routes("https://sansatai.forest.go.kr/mhms_pub/x.do").is_empty());
    }

    fn by_path(p: &str) -> Result<Resp, NetErr> {
        let r = |status: u16, body: &[u8]| {
            Ok(Resp {
                status,
                body: body.to_vec(),
                ..Default::default()
            })
        };
        match p {
            "/api/report-data/aws-hourly" | "/api/report-data/tide" => r(404, b"{}"),
            "/api/report-data/slide-img" => Ok(Resp {
                status: 200,
                body: b"PNG".to_vec(),
                anal: Some("2026120714".into()),
                ..Default::default()
            }),
            _ => r(200, b"PASS"),
        }
    }

    #[test]
    fn report_data_fallbacks() {
        let awsh =
            "https://apihub-pub.kma.go.kr/api/typ01/url/awsh.php?tm=202612070100&help=0&authKey=";
        let tide = "https://apis.data.go.kr/1192136/surveyTideLevel/GetSurveyTideLevelApiService?serviceKey={DATA_GO_KR_KEY}&type=json&obsCode=DT_0062&reqDate=20261207";
        let slide = format!("{SLIDE_IMG}?srs=3857&bbox=1,2,3,4&w=5&h=6");
        // 정시 관측이 대시보드에 없으면(404) 대신 받기로 — 서버 갈래 그대로
        let (t, h) = (fake(true, by_path), Health::default());
        let g = run(fetch_as(&t, DataSource::Auto, &h, awsh, false, false));
        assert_eq!(
            (g.r.unwrap(), g.track),
            (b"PASS".to_vec(), Some(Track::Server))
        );
        // 조위 404 — 이 자료만 직접(서버는 쉬지 않는다), 서버만이면 실패
        let g = run(fetch_as(&t, DataSource::Auto, &h, tide, false, false));
        assert_eq!(g.track, Some(Track::Kma));
        assert!(g.fell_back.unwrap().contains("이 자료만"));
        assert!(!h.down());
        let e = run(fetch_as(&t, DataSource::ServerOnly, &h, tide, false, false))
            .r
            .unwrap_err();
        assert!(e.contains("조위") && e.contains("서버만"), "{e}");
        assert_eq!(t.kma_calls.load(Ordering::SeqCst), 1);
        // 산사태 그림 — 서버면 x-anal 까지, 기상청 직접만이면 아무 데도 부르지 않고 실패(부르는 쪽이 산림청 길로)
        let g = run(fetch_as(&t, DataSource::Auto, &h, &slide, false, false));
        assert_eq!(
            (g.r.unwrap(), g.anal.as_deref()),
            (b"PNG".to_vec(), Some("2026120714"))
        );
        let t2 = fake(true, by_path);
        assert!(
            run(fetch_as(&t2, DataSource::KmaOnly, &h, &slide, false, false))
                .r
                .is_err()
        );
        assert_eq!(
            (
                t2.server_calls.load(Ordering::SeqCst),
                t2.kma_calls.load(Ordering::SeqCst)
            ),
            (0, 0)
        );
    }
}

/// 같이 도는 보고서들이 나눠 쓰는 받기 — 같은 주소를 동시에 물으면 **한 번만** 부르고(나머지는 기다렸다 같은 답), 받은 것은 `ttl` 동안 다시 쓴다.
/// 막는(blocking) 쪽 — 보고서 일꾼 스레드(`spawn_blocking`)에서 부른다. 실패는 기억하지 않는다(기다리던 쪽만 같은 실패를 받는다).
/// 기억은 모두 `max_bytes` 까지(넘으면 오래된 것부터 버린다)
pub struct SharedCache {
    m: Mutex<SharedIn>,
    cv: std::sync::Condvar,
    ttl: Duration,
    max_bytes: usize,
}

/// 부른 답(기다리던 쪽에 나눠 준다)
type Flown = Result<std::sync::Arc<Vec<u8>>, String>;

#[derive(Default)]
struct SharedIn {
    done: std::collections::HashMap<String, (Instant, std::sync::Arc<Vec<u8>>)>,
    /// 부르는 중 → 끝나면 답(기다리는 쪽이 가져간다)
    /// (답, 기다리는 수)
    flying: std::collections::HashMap<String, (Option<Flown>, usize)>,
    bytes: usize,
    /// 실제로 부른 수 · 나눠 받은 수(시험 · 상태)
    calls: u64,
    shared: u64,
}

impl SharedCache {
    pub fn new(ttl: Duration, max_bytes: usize) -> Self {
        SharedCache {
            m: Mutex::default(),
            cv: std::sync::Condvar::new(),
            ttl,
            max_bytes,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SharedIn> {
        self.m.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 기억을 비운다 — 발표 대기가 새 발표를 본 뒤, 그 앞에 받아 둔 옛 답으로 만들지 않게
    pub fn clear(&self) {
        let mut g = self.lock();
        g.done.clear();
        g.bytes = 0;
    }

    /// (실제로 부른 수, 나눠 받은 수)
    pub fn counts(&self) -> (u64, u64) {
        let g = self.lock();
        (g.calls, g.shared)
    }

    /// 주소 하나 — 기억에 있으면 그것, 누가 부르는 중이면 기다렸다 그 답, 아니면 `f` 로 부른다. → (답, 나눠 받았나)
    pub fn get_or(
        &self,
        url: &str,
        f: impl FnOnce() -> Result<Vec<u8>, String>,
    ) -> (Result<Vec<u8>, String>, bool) {
        let mut g = self.lock();
        if let Some((t, b)) = g.done.get(url) {
            if t.elapsed() < self.ttl {
                let b = b.to_vec();
                g.shared += 1;
                return (Ok(b), true);
            }
            let n = b.len();
            g.done.remove(url);
            g.bytes -= n;
        }
        if let Some(fl) = g.flying.get_mut(url) {
            fl.1 += 1; // 기다린다
            loop {
                let fl = g.flying.get_mut(url).expect("부르는 중 자리");
                if let Some(r) = &fl.0 {
                    let r = r.clone().map(|b| b.to_vec());
                    fl.1 -= 1;
                    if fl.1 == 0 {
                        g.flying.remove(url); // 마지막으로 가져간 쪽이 지운다
                    }
                    g.shared += 1;
                    return (r, true);
                }
                g = self.cv.wait(g).unwrap_or_else(|e| e.into_inner());
            }
        }
        g.flying.insert(url.to_string(), (None, 0));
        g.calls += 1;
        drop(g);
        let r = f();
        let mut g = self.lock();
        let shared = r.clone().map(std::sync::Arc::new);
        if let Ok(b) = &shared
            && b.len() <= self.max_bytes
        {
            g.bytes += b.len();
            g.done.insert(url.to_string(), (Instant::now(), b.clone()));
            while g.bytes > self.max_bytes {
                let Some(old) = g
                    .done
                    .iter()
                    .min_by_key(|(_, (t, _))| *t)
                    .map(|(k, _)| k.clone())
                else {
                    break;
                };
                if let Some((_, b)) = g.done.remove(&old) {
                    g.bytes -= b.len();
                }
            }
        }
        let waiting = g.flying.get(url).map(|f| f.1).unwrap_or(0);
        if waiting == 0 {
            g.flying.remove(url);
        } else if let Some(fl) = g.flying.get_mut(url) {
            fl.0 = Some(shared); // 기다리던 쪽에 같은 답
            self.cv.notify_all();
        }
        (r, false)
    }
}

#[cfg(test)]
mod shared_tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn same_url_called_once_across_threads() {
        let c = Arc::new(SharedCache::new(Duration::from_secs(120), 1 << 20));
        let hits = Arc::new(AtomicUsize::new(0));
        let hs: Vec<_> = (0..6)
            .map(|_| {
                let (c, hits) = (c.clone(), hits.clone());
                std::thread::spawn(move || {
                    c.get_or("u", || {
                        hits.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(150));
                        Ok(b"X".to_vec())
                    })
                    .0
                    .unwrap()
                })
            })
            .collect();
        for h in hs {
            assert_eq!(h.join().unwrap(), b"X");
        }
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        // 기억 — 다시 물어도 부르지 않는다
        let (r, shared) = c.get_or("u", || unreachable!());
        assert_eq!((r.unwrap(), shared), (b"X".to_vec(), true));
        // 실패는 기억하지 않는다
        assert!(c.get_or("e", || Err("x".into())).0.is_err());
        assert_eq!(c.get_or("e", || Ok(b"Y".to_vec())).0.unwrap(), b"Y");
    }

    #[test]
    fn bounded_and_expires() {
        let c = SharedCache::new(Duration::from_millis(50), 10);
        c.get_or("a", || Ok(vec![0; 6])).0.unwrap();
        c.get_or("b", || Ok(vec![0; 6])).0.unwrap(); // a 를 밀어낸다
        assert!(!c.get_or("a", || Ok(vec![1])).1);
        std::thread::sleep(Duration::from_millis(60));
        assert!(!c.get_or("b", || Ok(vec![2])).1); // 지났다
    }
}
