//! 기상청 자료 받기 — `jaenan_core` 가 만든 주소(끝이 `authKey=`)를 진짜로 받는다.
//!
//! **어디서 받나는 `jaenan_core::source`**(보고서 서버와 같은 한 곳) — 설정 › 자료 받는 곳(`main_prefs.json` 의 `data_source`):
//! - `auto`(서버 먼저, 기본) — 지도 서버(`GN_URL` · `GN_API_KEY`) → 안 되면 2분 동안 기상청 직접(이 PC `ORG_API_KEY`)
//! - `server`(서버만) — 기상청에 직접 묻지 않는다. 지도 서버에 길이 없는 자료(날씨누리 통보문 PDF 등)는 이름을 대며 실패
//! - `kma`(기상청 직접만) — 지도 서버를 부르지 않는다. 옛 설정 `kma_first: "kma"`('API 직접')는 이것으로 읽는다
//!
//! **당분간 서버 경유**(`source::VIA_SERVER`, 2026-12-26 기상청 API 호출 한도 초과) — 켜져 있는 동안은 위 고르기와 상관없이
//! 키로 부르는 것(기상청 API 허브 · 조위 · 브이월드)을 서버로만 받는다. 이 PC 키로는 부르지 않는다
//! — 나스가 정말 멈춘 것을 확인했을 때만 2분씩 이 PC 키로 직접(`source::server_dead`).
//!
//! 서버 갈래는 지도 서버에 바로 간다. 지도 서버 열쇠가 없고 기상 서버 토큰(`WEATHER_SERVER_TOKEN`)만 있으면 보고서 서버 중계
//! (`{기상 서버}/api/kma{경로}` — 서버가 지도 서버 · 제 키로 대신)로 간다 — 행망 PC 는 기상청에 직접 못 닿는다.
//! 기상청 직접은 30초 기다리고, 끊기거나 502~504 면 1초 뒤 한 번 더. 작업 하나 안에서 같은 자료가 6번 넘게 실패하고 성공보다 많으면 더 묻지 않는다([`JobFetch`]).

use crate::{home, server};
use jaenan_core::source::{self, DataSource, Health, NetErr, Resp};
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Duration;

const CAP_S: u64 = 30;
const RELAY_S: u64 = 40; // 서버가 기상청을 기다리며 한 번 더 묻는 시간까지
const BREAK_N: u32 = 6;

/// 갈래 상태(이 PC 하나) — 서버 갈래 쉬는 때 · 마지막 갈래. 설정 › 자료 받는 곳이 보인다
pub static HEALTH: LazyLock<Health> = LazyLock::new(Health::default);

/// 같이 도는 보고서들이 나눠 쓰는 받기 — 같은 주소는 한 번만 부르고 2분 동안 다시 쓴다(128MB 까지)
pub static SHARED: LazyLock<source::SharedCache> =
    LazyLock::new(|| source::SharedCache::new(Duration::from_secs(120), 128 << 20));

fn slots(env: &str, d: usize) -> tokio::sync::Semaphore {
    tokio::sync::Semaphore::new(
        std::env::var(env)
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(d)
            .max(1),
    )
}
/// 기상청 직접 동시 호출 자리(`KMA_CONCURRENCY`, 기본 3 — 같은 키 동시 요청은 기상청이 버거워한다) · 지도 서버 동시 부름(`GN_CONCURRENCY`, 기본 4)
static KMA_SLOTS: LazyLock<tokio::sync::Semaphore> = LazyLock::new(|| slots("KMA_CONCURRENCY", 3));
static GN_SLOTS: LazyLock<tokio::sync::Semaphore> = LazyLock::new(|| slots("GN_CONCURRENCY", 4));

/// 지금 고른 곳(설정 파일)
pub fn mode() -> DataSource {
    DataSource::from_prefs(&home::prefs())
}

/// 이 PC 의 두 갈래 — 지도 서버 주소 · 열쇠(없으면 기상 서버 중계) · 기상청 키
pub struct AppNet {
    pub gn_url: String,
    pub gn_key: String,
    pub org_key: String,
    relay_token: String,
}

impl AppNet {
    /// api_keys.txt 에서 — `GN_URL`(없으면 기본 `https://gisang.day`) · `GN_API_KEY` · `ORG_API_KEY` · `WEATHER_SERVER_TOKEN`
    pub fn load() -> Self {
        Self::with(&home::key("GN_URL"), &home::key("GN_API_KEY"))
    }

    /// 지도 서버 주소 · 열쇠만 바꿔서(저장 전 [연결 확인]). 열쇠가 비었으면 같은 서버의 `GN_SERVER_KEY`([`key_for`])
    pub fn with(gn_url: &str, gn_key: &str) -> Self {
        let url = gn_or_default(gn_url);
        let dash = (crate::panels2::dash_url(), home::key("GN_SERVER_KEY"));
        AppNet {
            gn_key: key_for(&url, &[(url.clone(), gn_key.into()), dash]),
            gn_url: url,
            org_key: home::key("ORG_API_KEY").trim().into(),
            relay_token: home::key("WEATHER_SERVER_TOKEN").trim().into(),
        }
    }

    fn direct_gn(&self) -> bool {
        !self.gn_key.is_empty()
    }
}

/// 지도 서버 바깥 주소(대시보드)
pub const DEFAULT_GN: &str = "https://gisang.day";

fn gn_or_default(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    if u.is_empty() { DEFAULT_GN } else { u }.to_string()
}

/// `url` 로 보낼 열쇠 — (주소, 열쇠) 차례대로, 주소가 같고 비지 않은 첫 것. 다른 서버로는 열쇠를 보내지 않는다.
///
/// 지도 서버의 같은 열쇠를 두 이름으로 나눠 주었다: `GN_API_KEY`(보고서 자료, `GN_URL`) · `GN_SERVER_KEY`([런처 열기], 대시보드 서버 주소).
/// 한쪽만 적힌 PC 는 다른 쪽이 '열쇠 없음'이 되어 보고서를 만들 때마다 기상청에 직접 물었다 — 서로 대신 쓴다
fn key_for(url: &str, cands: &[(String, String)]) -> String {
    let u = url.trim().trim_end_matches('/');
    cands
        .iter()
        .find(|(h, k)| h.trim().trim_end_matches('/') == u && !k.trim().is_empty())
        .map(|(_, k)| k.trim().to_string())
        .unwrap_or_default()
}

/// 대시보드 서버(`server`)로 보낼 열쇠 — `GN_SERVER_KEY`, 비었으면 같은 서버의 `GN_API_KEY`
pub fn dash_key(server: &str) -> String {
    key_for(
        server,
        &[
            (server.into(), home::key("GN_SERVER_KEY")),
            (gn_or_default(&home::key("GN_URL")), home::key("GN_API_KEY")),
        ],
    )
}

fn net_err(e: &reqwest::Error) -> NetErr {
    if e.is_timeout() && !e.is_connect() {
        NetErr::Timeout
    } else if e.is_connect() {
        NetErr::Connect
    } else {
        NetErr::Other("요청 실패".into())
    }
}

/// 보내기 — 앱 공용 연결(시스템 프록시). 시험에서는 프록시 없이(다른 시험이 HTTP_PROXY 를 죽은 자리로 바꿔 둔다 — bangjae.rs)
fn client(secs: u64) -> reqwest::Client {
    if cfg!(test) {
        return reqwest::Client::builder()
            .timeout(Duration::from_secs(secs))
            .no_proxy()
            .build()
            .expect("http client");
    }
    server::client(secs)
}

impl source::Transport for AppNet {
    fn server_ready(&self) -> bool {
        self.direct_gn() || !self.relay_token.is_empty()
    }

    fn kma_ready(&self) -> bool {
        !self.org_key.is_empty()
    }

    async fn server(
        &self,
        path: &str,
        query: &[(String, String)],
        timeout: Duration,
    ) -> Result<Resp, NetErr> {
        let rb = if self.direct_gn() {
            client(timeout.as_secs().max(1) + 5)
                .get(format!("{}{path}", self.gn_url))
                .query(query)
                .header("X-GN-Key", &self.gn_key)
                .header(source::STRICT.0, source::STRICT.1)
        } else if path == source::HEALTHZ {
            client(timeout.as_secs().max(1) + 5).get(format!("{}/health", home::server_url())) // 중계로 쓰는 PC — 살아 있나도 보고서 서버에
        } else if path == "/api/kma/pass" && !self.relay_token.is_empty() {
            // 보고서 서버 중계 — 그 서버가 지도 서버 · 제 키로 대신 받는다
            let p = query
                .iter()
                .find(|(k, _)| k == "path")
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            let q: Vec<_> = query.iter().filter(|(k, _)| k != "path").cloned().collect();
            client(RELAY_S)
                .get(format!("{}/api/kma{p}", home::server_url()))
                .query(&q)
                .bearer_auth(&self.relay_token)
                .header(source::STRICT.0, source::STRICT.1)
        } else {
            return Err(NetErr::Other("중계로는 없는 길".into()));
        };
        let wait = if self.direct_gn() || path == source::HEALTHZ {
            timeout
        } else {
            Duration::from_secs(RELAY_S)
        };
        let _slot = GN_SLOTS.acquire().await;
        let r = rb.timeout(wait).send().await.map_err(|e| net_err(&e))?;
        let status = r.status().as_u16();
        // 보고서 서버 중계의 4xx 는 기상청 답 그대로(서버는 닿았다) — 기상청 실패로 쓴다
        let h = r.headers();
        let kma_fail = status >= 400
            && (h.contains_key("X-GN-Kma-Fail")
                || h.contains_key("X-GN-Upstream-Fail")
                || (!self.direct_gn() && status < 500 && status != 401 && status != 403));
        let text = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).map(String::from);
        let (anal, got_at) = (text("x-anal"), text(source::GOT_AT));
        let body = r
            .bytes()
            .await
            .map_err(|_| NetErr::Other("답을 못 읽음".into()))?;
        Ok(Resp {
            status,
            kma_fail,
            anal,
            got_at,
            body: body.to_vec(),
        })
    }

    async fn pause(&self, d: Duration) {
        tokio::time::sleep(if cfg!(test) { d / 100 } else { d }).await;
    }

    async fn kma(&self, url: &str, slow: bool) -> Result<Vec<u8>, String> {
        let url = fill_keys(url)?; // 조위 · 브이월드 키 — 없으면 부르지 않는다(지도 서버 길은 키를 보내지 않는다)
        let mut u = reqwest::Url::parse(&url).map_err(|e| format!("주소가 잘못됨: {e}"))?;
        if u.query_pairs()
            .any(|(a, _)| a.eq_ignore_ascii_case("authkey"))
        {
            if self.org_key.is_empty() {
                return Err("기상청 키(ORG_API_KEY)가 없습니다".into());
            }
            let q: Vec<(String, String)> = u
                .query_pairs()
                .map(|(a, b)| {
                    if a.eq_ignore_ascii_case("authkey") {
                        (a.into_owned(), self.org_key.clone())
                    } else {
                        (a.into_owned(), b.into_owned())
                    }
                })
                .collect();
            u.query_pairs_mut().clear().extend_pairs(&q);
        }
        // 기관 계정 · 일반 계정 키 어느 것이든 — 통하는 주소로(core::kma::by_account)
        jaenan_core::kma::by_account(u.as_str(), &self.org_key, |u| ask(u, slow)).await
    }
}

/// 기상청에 한 번(끊기거나 502~504 면 1초 뒤 한 번 더) — (상태, 몸)
async fn ask(u: String, slow: bool) -> Result<(u16, Vec<u8>), String> {
    let mut last = String::new();
    for n in 0..if slow { 1 } else { 2 } {
        if n == 1 {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        let _slot = KMA_SLOTS.acquire().await;
        match client(CAP_S)
            .get(&u)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .send()
            .await
        {
            Err(e) if e.is_connect() && !e.is_timeout() => {
                return Err("기상청에 닿지 않음".into());
            }
            Err(e) => {
                last = if e.is_timeout() {
                    "응답 없음(시간 초과)".into()
                } else {
                    "연결 실패".into()
                }
            }
            Ok(r) => {
                let st = r.status().as_u16();
                if matches!(st, 502..=504) {
                    last = format!("HTTP {st}");
                    continue;
                }
                let b = r
                    .bytes()
                    .await
                    .map_err(|_| "기상청 답을 못 읽음".to_string())?;
                return Ok((st, b.to_vec()));
            }
        }
    }
    Err(last)
}

/// 이 PC 의 기상청 키를 부를 주소(PC 대시보드의 자체 수집에 넘긴다) — 지금 특보(작은 자료)로 한 번 물어 계정에 맞는 쪽을 안다.
/// 닿지 못하거나 둘 다 거부하면 기관 계정 주소
pub async fn kma_base() -> &'static str {
    let n = AppNet::load();
    let u = format!(
        "{}/api/typ01/url/wrn_now_data.php?fe=f&tm=&disp=0&help=0&authKey=",
        jaenan_core::kma::HOST
    );
    let _ = source::Transport::kma(&n, &u, true).await;
    jaenan_core::kma::base_for(&n.org_key)
}

/// 기상청이 아닌 주소 — 기상 서버면 토큰을, 지도 서버면 열쇠를 붙이고, 그 밖(조위 · 브이월드)은 그냥 받는다
async fn other(u: &reqwest::Url) -> Result<Vec<u8>, String> {
    let srv = home::server_url();
    let mut rb = server::client(30)
        .get(u.as_str())
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)");
    if u.as_str().starts_with(srv.trim_end_matches('/')) {
        let t = home::key("WEATHER_SERVER_TOKEN");
        if !t.is_empty() {
            rb = rb.bearer_auth(t.trim());
        }
    } else {
        let n = AppNet::load();
        if n.direct_gn() && u.as_str().starts_with(&n.gn_url) {
            rb = rb
                .header("X-GN-Key", &n.gn_key)
                .header(source::STRICT.0, source::STRICT.1);
        }
    }
    let r = rb.send().await.map_err(|e| format!("닿지 않음: {e}"))?;
    let st = r.status().as_u16();
    let b = r.bytes().await.map_err(|_| "답을 못 읽음".to_string())?;
    if st >= 400 {
        Err(format!("HTTP {st}"))
    } else {
        Ok(b.to_vec())
    }
}

/// 주소 안 `{DATA_GO_KR_KEY}` · `{VWORLD_KEY}` 자리를 키로(퍼센트 인코딩) — 보고서 코드는 키를 모른다(조위 · 산사태 바탕 지도)
fn fill_keys(url: &str) -> Result<String, String> {
    let mut out = url.to_string();
    for (name, what) in [
        ("DATA_GO_KR_KEY", "공공데이터포털(조위)"),
        ("VWORLD_KEY", "브이월드(지도)"),
    ] {
        let slot = format!("{{{name}}}");
        if out.contains(&slot) {
            let k = home::key(name);
            if k.is_empty() {
                return Err(format!("{what} 키가 없습니다 — api_keys.txt 에 {name}"));
            }
            let enc: String = k
                .bytes()
                .map(|b| {
                    if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                        (b as char).to_string()
                    } else {
                        format!("%{b:02X}")
                    }
                })
                .collect();
            out = out.replace(&slot, &enc);
        }
    }
    Ok(out)
}

/// 주소 하나(끝이 `authKey=`) → 바이트 — 고르기가 다스리는 주소면 자료 받는 곳대로(`source::fetch`)
pub async fn get(url: &str) -> Result<Vec<u8>, String> {
    get_with_anal(url).await.0
}

/// [`get`] + 지도 서버 답의 x-anal(산사태 그림)
pub async fn get_with_anal(url: &str) -> (Result<Vec<u8>, String>, Option<String>) {
    if !source::governed(url) {
        let u = match fill_keys(url)
            .and_then(|u| reqwest::Url::parse(&u).map_err(|e| format!("주소가 잘못됨: {e}")))
        {
            Ok(u) => u,
            Err(e) => return (Err(e), None),
        };
        return (other(&u).await, None); // 기상 서버 /api/river 등
    }
    let got = source::fetch(&AppNet::load(), mode(), &HEALTH, url, false).await;
    if let Some(fb) = &got.fell_back {
        eprintln!("[자료 받는 곳] {}: {fb}", source::item(url));
    }
    (got.r, got.anal)
}

/// 날씨누리 특보 지도 — 자료 받는 곳대로(`source::nuri_maps`). `direct` = 날씨누리에 직접. → (지도 둘, 로그 한 줄)
pub async fn nuri_maps<F, Fut>(direct: F) -> (Vec<Option<Vec<u8>>>, String)
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Vec<Option<Vec<u8>>>>,
{
    source::nuri_maps(&AppNet::load(), mode(), &HEALTH, direct).await
}

/// 자료 이름 — 실패 세기 · 요약에 쓴다(`jaenan_core::source::item`)
pub fn label(url: &str) -> String {
    source::item(url)
}

/// 보고서 하나 동안 쓰는 받기 — `jaenan_core::Fetch`. ⚠️ 막는(blocking) 함수라 `spawn_blocking` 안에서 부른다
#[derive(Default)]
pub struct JobFetch {
    /// 자료 이름 → (성공, 실패, 마지막 까닭)
    pub stat: HashMap<String, (u32, u32, String)>,
    /// 한 번 만드는 동안 같은 주소는 한 번만(파이썬 서버판 kma_cache 와 같은 뜻 — 단기예보 전국 파일을 여러 번 부른다)
    memo: HashMap<String, Vec<u8>>,
    /// 아직 못 받은 주소 — 다시 물어 받으면 뺀다(결국 받은 것은 못 받음이 아니다)
    lost: std::collections::HashSet<String>,
    /// 실제로 부른 주소 수
    pub calls: usize,
    /// 마지막 지도 서버 답의 x-anal(산사태 그림)
    anal: Option<String>,
}

impl JobFetch {
    /// 미리 받아 둔 몸 — 이 주소는 부르지 않는다(서버가 05:20 에 받아 둔 예보, local::preload_wx)
    pub fn preload(&mut self, url: String, body: Vec<u8>) {
        self.memo.insert(url, body);
    }

    /// 끝내 실패한 자료 — "통보문 2/3(HTTP 504)" 꼴, 많이 실패한 것부터. 화면으로는 [`warn_of`] 가 옮긴다
    pub fn summary(&self) -> Vec<String> {
        let lost: std::collections::HashSet<String> = self.lost.iter().map(|u| label(u)).collect();
        // 받은 수 — 미리 받아 둔 예보(preload)도 받은 것이다(그 자료를 '통째로 못 받음'으로 세지 않게)
        let mut have: HashMap<String, u32> = HashMap::new();
        for u in self.memo.keys() {
            *have.entry(label(u)).or_default() += 1;
        }
        let mut v: Vec<(&String, u32, u32, &String)> = self
            .stat
            .iter()
            .filter(|(k, s)| s.1 > 0 && lost.contains(*k))
            .map(|(k, (ok, f, w))| (k, (*ok).max(have.get(k).copied().unwrap_or(0)), *f, w))
            .collect();
        v.sort_by(|a, b| {
            (b.2 * (a.1 + a.2))
                .cmp(&(a.2 * (b.1 + b.2)))
                .then(a.0.cmp(b.0))
        });
        v.into_iter()
            .map(|(k, ok, f, w)| format!("{k} {f}/{}({w})", ok + f))
            .collect()
    }
}

#[cfg(test)]
impl JobFetch {
    /// 시험용 — 모든 자료를 '계속 실패한 것'으로 해 둔다(부르지 않고 건너뛴다)
    pub fn stop_all(&mut self) {
        for u in [
            "surveyTideLevel",
            "wrn_now_data",
            "nph-wrn7",
            "awsh.php",
            "nph-aws2_min",
            "kma_sfctm",
            "aws",
            "fct_afs_do",
            "fct_afs_dl",
            "fct_afs_wc",
            "fct_afs_wl",
            "getWthrSituation",
            "fct_afs_ds",
            "qpf",
            "vsrt",
            "dfs_",
            "warning.do",
        ] {
            self.stat.insert(label(u), (0, BREAK_N, "HTTP 502".into()));
        }
    }
}

/// 로그 줄 머리 — 뒤에 [`JobFetch::summary`] 한 줄
pub const LOST: &str = "⚠️ 기상청 못 받음 — ";

/// '⚠️ 기상청 못 받음 — 통보문 2/3(HTTP 504)' → 화면 `warn` 한 칸 {label, fail, total, why}(보고서 서버 답과 같은 꼴)
pub fn warn_of(line: &str) -> Option<serde_json::Value> {
    static RE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?s)^(.+?) (\d+)/(\d+)\((.*)\)$").unwrap());
    let m = RE.captures(line.strip_prefix(LOST)?)?;
    let n = |i: usize| m[i].parse::<u32>().ok();
    Some(serde_json::json!({"label": &m[1], "fail": n(2)?, "total": n(3)?, "why": &m[4]}))
}

impl jaenan_core::Fetch for JobFetch {
    fn last_anal(&self) -> Option<String> {
        self.anal.clone()
    }

    fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
        if let Some(r) = crate::sample::get(url) {
            return r; // 실제 사례 샘플 재생 중 — 녹화만(src/sample.rs)
        }
        if let Some(b) = self.memo.get(url) {
            return Ok(b.clone());
        }
        let l = label(url);
        let s = self.stat.entry(l.clone()).or_default();
        if s.1 >= BREAK_N && s.1 > s.0 {
            s.1 += 1;
            s.2 = "기상청이 계속 답하지 않아 건너뜀".into();
            self.lost.insert(url.to_string());
            return Err(format!("{l} — {}", s.2));
        }
        // 같이 도는 보고서와 나눠 받기 — 같은 주소는 한 번만(부르는 중이면 기다렸다 같은 답) · 2분 기억
        let mut anal = None;
        let fetch_one = |calls: &mut usize, anal: &mut Option<String>| {
            *calls += 1;
            let (r, a) = tauri::async_runtime::block_on(get_with_anal(url));
            *anal = a;
            r
        };
        // 산사태 그림은 x-anal(분석 시각)이 같이 와야 해서 나눠 받지 않는다
        let (r, shared) = if url.starts_with(source::SLIDE_IMG) {
            (fetch_one(&mut self.calls, &mut anal), false)
        } else {
            SHARED.get_or(url, || fetch_one(&mut self.calls, &mut anal))
        };
        source::note_used(&HEALTH, url); // 기한 지난 자료 · 나스가 멈춰 직접 받는 중 — 보고서 메모로
        self.anal = if shared { None } else { anal };
        if let Ok(b) = &r {
            self.memo.insert(url.to_string(), b.clone());
            self.lost.remove(url);
        }
        let s = self.stat.entry(l).or_default();
        match &r {
            Ok(_) => s.0 += 1,
            // 지도 서버 길만 있는 자료를 건너뛴 것 — 부르는 쪽이 직접 길로 받는다(산사태 그림 → 산림청). 못 받음으로 세지 않는다
            Err(e) if e.contains(source::SERVER_ONLY) => {}
            Err(e) => {
                s.1 += 1;
                s.2 = e.clone();
                self.lost.insert(url.to_string());
            }
        }
        r
    }
}

/// 설정 파일(main_prefs.json)에서 칸 값 옵션 — 없는 키는 파이썬 기본값
pub fn opts(tm12: &str) -> jaenan_core::Opts {
    opts_from(&home::prefs(), tm12)
}

/// [`opts`] 를 주어진 설정으로(실시간 미리보기 — 저장 전 옵션). `tm12` 는 보고 기준 일시 — 강수 시작은 그날 적은 것만 쓴다
pub fn opts_from(p: &serde_json::Map<String, serde_json::Value>, tm12: &str) -> jaenan_core::Opts {
    let b = |k: &str, d: bool| p.get(k).and_then(|v| v.as_bool()).unwrap_or(d);
    jaenan_core::Opts {
        precip_start: jaenan_ui::opts::daily_start(p, tm12),
        alerts: jaenan_core::alerts::TextOpts {
            valid_only: b("alert_valid_only", true),
            soon_hours: p
                .get("alert_soon_hours")
                .and_then(|v| {
                    v.as_i64()
                        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                })
                .unwrap_or(0),
            show_places: b("alert_show_places", true),
            pre: false, // 예비특보 포함은 보고서마다(alert_pre_weather · alert_pre_daily) — local.rs situation 이 정한다
            // 한글 보고서 옵션 '특보 지역 축약'(hwp_alert_compact · hwp_alert_compact_threshold, 기본 5)
            compact: b("hwp_alert_compact", false).then(|| {
                p.get("hwp_alert_compact_threshold")
                    .and_then(|v| {
                        v.as_u64()
                            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                    })
                    .unwrap_or(5) as usize
            }),
            now: false,
        },
        rain: None, // 기상청 AWS — 일일상황보고 스방 선택은 local.rs 가 정한다(crate::daily)
        rain_rows: None, // 일일상황보고 강수량 줄도 local.rs 가 정한다
        rain_more: vec![],
    }
}

/// 보고서 칸 값을 이 PC 에서 — (칸 값, 실패 요약). 보고서 만들기는 local.rs(core::full)로 가고, 이것은 실제로 받기 시험(live_values)이 쓴다
#[cfg_attr(not(test), allow(dead_code))]
pub async fn values(tm: String, kind: jaenan_core::Kind) -> (jaenan_core::Values, Vec<String>) {
    let o = opts(&tm);
    tauri::async_runtime::spawn_blocking(move || {
        let mut f = JobFetch::default();
        let mut ctx = jaenan_core::Ctx {
            tm,
            now: chrono::Local::now().naive_local(),
            kind,
            fetch: &mut f,
        };
        let v = jaenan_core::values(&mut ctx, &o);
        (v, f.summary())
    })
    .await
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jaenan_core::Fetch;
    use std::time::Instant;

    #[test]
    fn labels() {
        assert_eq!(
            label("https://apihub-pub.kma.go.kr/api/typ01/url/fct_afs_dl.php?reg=&authKey="),
            "단기 · 중기예보"
        );
        assert_eq!(
            label("https://apihub-pub.kma.go.kr/api/typ01/url/wrn_now_data.php?fe=f&authKey="),
            "기상특보"
        );
        assert_eq!(label("https://x/y/unknown.php?a=aws"), "unknown.php"); // 질의 글자는 보지 않는다
    }

    #[test]
    fn breaks_after_repeated_failures() {
        let mut f = JobFetch::default();
        f.stat
            .insert("파고".into(), (1, BREAK_N, "HTTP 504".into()));
        let e = f
            .get("https://apihub-pub.kma.go.kr/api/typ01/url/fct_afs_do.php?authKey=")
            .unwrap_err();
        assert!(e.contains("건너뜀"), "{e}");
        assert_eq!(f.stat["파고"].1, BREAK_N + 1);
        assert_eq!(
            f.summary(),
            vec![format!(
                "파고 {}/{}(기상청이 계속 답하지 않아 건너뜀)",
                BREAK_N + 1,
                BREAK_N + 2
            )]
        );
    }

    /// 화면으로 옮길 못 받은 자료 — 통째로(fail == total) · 일부 · 결국 받은 것은 빼고 · 미리 받아 둔 예보는 받은 것으로
    #[test]
    fn 못_받은_자료를_화면_꼴로() {
        let h = "https://apihub-pub.kma.go.kr/api/typ01/url";
        let mut f = JobFetch::default();
        let fail = |f: &mut JobFetch, u: String, n: u32| {
            f.stat.insert(label(&u), (0, n, "HTTP 502".into()));
            f.lost.insert(u);
        };
        fail(&mut f, format!("{h}/awsh.php?tm=1&authKey="), 2);
        // 단기예보는 서버가 받아 둔 것이 있고 한 주소만 못 받았다 — 통째로가 아니다
        f.preload(format!("{h}/fct_afs_dl.php?tmfc=1&authKey="), b"x".to_vec());
        fail(&mut f, format!("{h}/fct_afs_dl.php?tmfc=2&authKey="), 1);
        // 파고는 한 번 실패했지만 다시 물어 받았다
        f.stat.insert("파고".into(), (1, 1, "HTTP 504".into()));
        let v: Vec<_> = f
            .summary()
            .iter()
            .filter_map(|x| warn_of(&format!("{LOST}{x}")))
            .collect();
        assert_eq!(
            v,
            vec![
                serde_json::json!({"label": "기온(관측)", "fail": 2, "total": 2, "why": "HTTP 502"}),
                serde_json::json!({"label": "단기 · 중기예보", "fail": 1, "total": 2, "why": "HTTP 502"}),
            ]
        );
        assert!(warn_of("[특보] 예비특보 포함 켬").is_none());
        assert!(JobFetch::default().summary().is_empty(), "정상이면 빈 목록");
    }

    /// 실제로 받아 칸 값 — `KMA_LIVE=<기상|일일>[:YYYYMMDDHHMM] cargo test -p jaenan-app live_values -- --nocapture`
    #[test]
    fn live_values() {
        let Ok(arg) = std::env::var("KMA_LIVE") else {
            return;
        };
        let (k, tm) = arg.split_once(':').unwrap_or((&arg, ""));
        let kind = if k.starts_with('일') {
            jaenan_core::Kind::Daily
        } else {
            jaenan_core::Kind::Weather
        };
        let tm = if tm.is_empty() {
            chrono::Local::now().format("%Y%m%d%H00").to_string()
        } else {
            tm.to_string()
        };
        let t0 = Instant::now();
        let (v, fails) = tauri::async_runtime::block_on(values(tm.clone(), kind));
        let filled = v
            .values()
            .filter(|s| s.as_str() != "none" && !s.is_empty())
            .count();
        println!(
            "LIVE {} {tm}: 칸 {} 중 채움 {filled} · {:.1}초 · 실패 {fails:?}",
            kind.name(),
            v.len(),
            t0.elapsed().as_secs_f64()
        );
        for (k, s) in &v {
            println!("  {k} = {s:?}");
        }
    }

    /// 가짜 지도 서버(루프백, 표준 TcpListener) — `X-GN-Key: gk` 면 200 "PASS", 아니면 401. 부른 수를 센다
    fn fake_gn() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let h2 = hits.clone();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                h2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let (mut got, mut buf) = (Vec::new(), [0u8; 4096]);
                while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                    match c.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => got.extend_from_slice(&buf[..n]),
                    }
                }
                let req = String::from_utf8_lossy(&got).to_ascii_lowercase();
                let (st, body) = if req.contains("x-gn-key: gk") {
                    ("200 OK", "PASS")
                } else {
                    ("401 Unauthorized", "no")
                };
                let _ = write!(
                    c,
                    "HTTP/1.1 {st}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (url, hits)
    }

    /// 키 파일을 읽지 않는 이 PC 갈래(시험용)
    fn net(gn_url: &str, gn_key: &str) -> AppNet {
        AppNet {
            gn_url: gn_url.into(),
            gn_key: gn_key.into(),
            org_key: String::new(),
            relay_token: String::new(),
        }
    }

    /// 나눠 준 이름이 달라도(GN_API_KEY · GN_SERVER_KEY) 같은 서버면 쓰고, 다른 서버로는 보내지 않는다
    #[test]
    fn server_key_by_either_name() {
        let gd = || DEFAULT_GN.to_string();
        let c = |api: &str, srv: &str| [(gd(), api.to_string()), (gd(), srv.to_string())];
        assert_eq!(key_for(DEFAULT_GN, &c("a", "s")), "a");
        assert_eq!(key_for("https://gisang.day/", &c(" ", " s ")), "s");
        assert_eq!(key_for(DEFAULT_GN, &c("", "")), "");
        assert_eq!(key_for("http://10.0.0.9:8002", &c("a", "s")), "");
        assert_eq!(gn_or_default(" "), DEFAULT_GN);
    }

    #[test]
    fn modes_with_loopback() {
        use std::sync::atomic::Ordering;
        let (gn, hits) = fake_gn();
        let u = "https://apihub-pub.kma.go.kr/api/typ01/url/fct_afs_dl.php?reg=&authKey=";
        let run = |n: &AppNet, m: DataSource, h: &Health| {
            tauri::async_runtime::block_on(source::fetch(n, m, h, u, false))
        };
        // 서버 먼저 — 지도 서버가 답한다
        let h = Health::default();
        let g = run(&net(&gn, "gk"), DataSource::Auto, &h);
        assert_eq!(g.r.as_deref(), Ok(&b"PASS"[..]), "{g:?}");
        assert_eq!(h.last_track(), Some(source::Track::Server));
        // 당분간 서버 경유 동안 — 무엇을 골랐든 서버에만 묻고, 이 PC 키로는 부르지 않는다(키가 없다는 말이 나오면 직접 길로 샌 것)
        if source::VIA_SERVER {
            for m in DataSource::ALL {
                let e = run(&net(&gn, "bad"), m, &Health::default()).r.unwrap_err();
                assert!(
                    e.contains("401") && e.contains(source::VIA_SERVER_NOTE),
                    "{m:?} {e}"
                );
                let g = run(&net(&gn, "gk"), m, &Health::default());
                assert_eq!(g.r.as_deref(), Ok(&b"PASS"[..]), "{m:?}");
            }
            let v = tauri::async_runtime::block_on(source::check(&net(&gn, "gk")));
            assert_eq!(v["server"]["ok"], true, "{v}");
            assert!(v["kma"]["ok"].is_null(), "{v}");
            // 나스가 멈춤(닫힌 자리) — 이 PC 키로 직접 가려 한다. 이 시험엔 키가 없어 부르지 않고 그렇다고 알린다
            let dead = {
                let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                format!("http://{}", l.local_addr().unwrap())
            };
            let h = Health::default();
            let e = run(&net(&dead, "gk"), DataSource::Auto, &h).r.unwrap_err();
            assert!(
                e.contains("나스가 멈췄고 이 PC 에 기상청 키가 없습니다"),
                "{e}"
            );
            assert_eq!(
                h.json(DataSource::Auto, "file", true)["server"]["state"],
                "dead"
            );
            return;
        }
        // 열쇠가 틀리면(401) 서버 먼저는 기상청 직접으로 — 이 시험엔 기상청 키가 없어 '키 없음'으로 드러난다(바깥에 안 나간다)
        let g = run(&net(&gn, "bad"), DataSource::Auto, &h);
        assert!(g.r.unwrap_err().contains("ORG_API_KEY"));
        assert!(g.fell_back.unwrap().contains("401"));
        // 서버만 — 기상청에 묻지 않는다
        let e = run(&net(&gn, "bad"), DataSource::ServerOnly, &Health::default())
            .r
            .unwrap_err();
        assert!(e.contains("서버만") && e.contains("401"), "{e}");
        // 기상청 직접만 — 지도 서버를 부르지 않는다
        let before = hits.load(Ordering::SeqCst);
        let g = run(&net(&gn, "gk"), DataSource::KmaOnly, &Health::default());
        assert!(g.r.unwrap_err().contains("ORG_API_KEY"));
        assert_eq!(hits.load(Ordering::SeqCst), before);
        // 연결 확인 — 서버는 열쇠를 받고, 기상청 키는 없다
        let v = tauri::async_runtime::block_on(source::check(&net(&gn, "gk")));
        assert_eq!(
            (v["server"]["ok"].as_bool(), v["kma"]["ok"].as_bool()),
            (Some(true), Some(false)),
            "{v}"
        );
        let v = tauri::async_runtime::block_on(source::check(&net(&gn, "bad")));
        assert!(v["server"]["msg"].as_str().unwrap().contains("거절"), "{v}");
    }
}
