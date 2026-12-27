//! 기상청 호출 지키미 — 파이썬 `server/kma_guard.py`(서버 쪽 규칙). 보고서 하나 동안 쓰는 [`JobFetch`] 가 `jaenan_core::Fetch` 다.
//!
//! **어디서 받나는 `jaenan_core::source`** 한 곳(PC 앱과 같다) — 자료 받는 곳 `auto`(서버 먼저) · `server`(서버만) · `kma`(기상청 직접만).
//! 고르기: 환경변수 `GN_DATA_SOURCE` → 설정 폴더 `launcher_prefs.json` 의 `data_source` → 기본 `auto`. `PUT /api/data-source` 로 바꾼다.
//! **당분간 서버 경유**(`source::VIA_SERVER`, 2026-12-26 기상청 API 호출 한도 초과) 동안은 고르기와 상관없이 키로 부르는 것을 지도 서버로만 받는다
//! — 아래 3 은 키 없는 바깥(날씨누리 · 태풍 지도 · 산림청)과, 지도 서버가 정말 멈춘 것을 확인했을 때(`source::server_dead`, 2분씩)에만 남는다.
//!
//! 기상청 주소 하나를 받는 차례(`source::fetch`):
//! 1. 이번 작업에서 같은 자료가 6번 넘게 끝내 실패하고 성공보다 많으면 묻지 않고 '건너뜀'
//! 2. 지도 서버 갈래(`auto` 면 쉬는 중이 아닐 때) — 특보 현황 `/api/alerts/raw` · 받아 둔 원문 `/api/kma/raw`(5초) → `/api/kma/pass`(제 키로 대신,
//!    90초 · 늦은 작업 20초). 성공이든 '기상청 실패'(502 + `X-GN-Kma-Fail`)든 그 답을 쓴다. 시간 초과면 실패(같은 기상청을 또 두드리지 않는다).
//!    못 닿거나 다른 답이면 `auto` 는 2분 동안 기상청 직접, `server` 는 실패. 지도 서버에 길이 없는 자료(날씨누리 · 태풍 지도)는 `server` 면 실패
//! 3. 기상청 직접(이 서버 `ORG_API_KEY`, [`Net`] 의 `Transport::kma`) — 30초(작업 7분이 넘으면 15초 · 한 번만), 끊기거나 502~504 면 1초 뒤 한 번 더.
//!    동시 호출은 `KMA_CONCURRENCY` 자리
//!
//! 지도 서버 부름에는 `X-GN-Key: <GN_API_KEY>` 를 붙인다. 열쇠가 없으면 지도 서버는 부르지 않는다(파이썬 `jobs.py` 와 같다).
//! 기상청이 아닌 주소(조위 · 브이월드 · 지도 서버 /api/river 등)는 그냥 받는다(지도 서버 주소면 열쇠를 붙인다).
//! 사유 글 · 로그에는 주소를 싣지 않는다(인증키가 들어 있다).

use crate::keys::Keys;
use jaenan_core::source::{self, DataSource, Health, NetErr, Resp, Track};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use jaenan_core::source::item as label;

pub const CAP_S: u64 = 30;
pub const BREAK_N: u32 = 6;
pub const SLOW_S: u64 = 420;
/// 시간 예산을 넘겨 멈춘 작업의 받기가 내는 까닭
pub const CANCELLED: &str = "시간 초과로 멈춘 작업 — 더 받지 않음";

/// 서버 하나에 하나 — 연결 · 지도 서버 주소와 열쇠 · 기상청 자리 · 자료 받는 곳
pub struct Net {
    pub client: reqwest::Client,
    pub gn_url: String,
    gn_key: String,
    org_key: String,
    keys: Keys,
    slots: Arc<tokio::sync::Semaphore>,
    pub handle: tokio::runtime::Handle,
    /// 갈래 상태 — 마지막으로 쓴 갈래 · 서버 갈래 건강(`/health` · `/api/data-source`)
    pub health: Health,
    /// (고른 것, 어디서 — env · file · default)
    mode: Mutex<(DataSource, &'static str)>,
    /// 고른 것을 적는 파일(`launcher_prefs.json`)
    prefs_file: Mutex<Option<PathBuf>>,
    /// 같이 도는 보고서들이 나눠 쓰는 받기(같은 주소는 한 번 · 2분 기억 · 256MB 까지)
    pub shared: source::SharedCache,
    /// 지도 서버 동시 부름 자리(`GN_CONCURRENCY`, 기본 4 — 대시보드 대신 받기 동시 3 · 타일 4)
    gn_slots: tokio::sync::Semaphore,
}

impl Net {
    /// 지도 서버: api_keys 의 `GN_URL`(없으면 환경변수 `GN_URL`, 기본 `http://172.17.0.1:8002`) · `GN_API_KEY` — 열쇠가 없으면 지도 서버를 안 부른다
    pub fn new(keys: &Keys, slots: usize, handle: tokio::runtime::Handle) -> Self {
        let gn_key = keys.get("GN_API_KEY");
        let url = Some(keys.get("GN_URL"))
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| "http://172.17.0.1:8002".into());
        Net {
            client: reqwest::Client::builder()
                .user_agent("jaenan-report-server/1")
                .connect_timeout(Duration::from_secs(10))
                .build()
                .unwrap_or_default(),
            gn_url: if gn_key.is_empty() {
                String::new()
            } else {
                url.trim_end_matches('/').to_string()
            },
            gn_key,
            org_key: keys.get("ORG_API_KEY"),
            keys: keys.clone(),
            slots: Arc::new(tokio::sync::Semaphore::new(slots.max(1))),
            handle,
            health: Health::default(),
            mode: Mutex::new((DataSource::Auto, "default")),
            prefs_file: Mutex::new(None),
            shared: source::SharedCache::new(
                Duration::from_secs(
                    std::env::var("CACHE_SEC")
                        .ok()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(120),
                ),
                256 << 20,
            ),
            gn_slots: tokio::sync::Semaphore::new(
                std::env::var("GN_CONCURRENCY")
                    .ok()
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(4)
                    .max(1),
            ),
        }
    }

    pub fn has_gn(&self) -> bool {
        !self.gn_url.is_empty()
    }

    pub fn gn_get(&self, path: &str) -> reqwest::RequestBuilder {
        self.gn_get_as(path, true)
    }

    /// `strict` = 기한 지난 특보는 주지 말라(`source::STRICT`). 중계(`/api/kma`)만 부른 앱을 따른다 — 옛 앱은 실패를 빈칸으로 적는다
    pub fn gn_get_as(&self, path: &str, strict: bool) -> reqwest::RequestBuilder {
        let rb = self
            .client
            .get(format!("{}{path}", self.gn_url))
            .header("X-GN-Key", &self.gn_key);
        if strict {
            rb.header(source::STRICT.0, source::STRICT.1)
        } else {
            rb
        }
    }

    pub fn org_key(&self) -> &str {
        &self.org_key
    }

    pub fn key(&self, name: &str) -> String {
        self.keys.get(name)
    }

    /// 주소 안 `{DATA_GO_KR_KEY}` · `{VWORLD_KEY}` 자리를 키로 — 직접 길에서만(지도 서버 길은 키를 보내지 않는다)
    pub fn fill_keys(&self, url: &str) -> Result<String, String> {
        let mut out = url.to_string();
        for (name, what) in [
            ("DATA_GO_KR_KEY", "공공데이터포털(조위)"),
            ("VWORLD_KEY", "브이월드(지도)"),
        ] {
            let slot = format!("{{{name}}}");
            if out.contains(&slot) {
                let k = self.key(name);
                if k.is_empty() {
                    return Err(format!("{what} 키가 없습니다 — api_keys.txt 에 {name}"));
                }
                let enc: String = form_urlencoded::byte_serialize(k.as_bytes()).collect();
                out = out.replace(&slot, &enc);
            }
        }
        Ok(out)
    }

    /// 자료 받는 곳을 읽어 둔다 — 환경변수 `GN_DATA_SOURCE` → `launcher_prefs.json` → 기본
    pub fn load_mode(&self, prefs_file: PathBuf) {
        let p = crate::store::read_json(&prefs_file);
        let env = std::env::var(source::ENV_KEY).ok();
        let m = DataSource::resolve(env.as_deref(), &p);
        if let Some(e) = env.as_deref().filter(|e| DataSource::parse(e).is_none()) {
            tracing::warn!(
                "[자료 받는 곳] {} 값 '{e}' 를 모른다 — auto · server · kma 중 하나",
                source::ENV_KEY
            );
        }
        tracing::info!("[자료 받는 곳] {}({}) — {}", m.0.label(), m.0.as_str(), m.1);
        *self.mode.lock().unwrap_or_else(|e| e.into_inner()) = m;
        *self.prefs_file.lock().unwrap_or_else(|e| e.into_inner()) = Some(prefs_file);
    }

    pub fn mode(&self) -> (DataSource, &'static str) {
        *self.mode.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 바꾸고 파일에 적는다(다른 열쇠는 그대로). 환경변수가 있으면 파일만 바뀌고 환경변수가 이긴다 → 지금 쓰는 것
    pub fn set_mode(&self, m: DataSource) -> Result<(DataSource, &'static str), String> {
        let path = self
            .prefs_file
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(path) = path {
            let mut p = crate::store::read_json(&path);
            p.extend(m.to_prefs());
            crate::store::write_json(&path, &serde_json::Value::Object(p))
                .map_err(|e| format!("저장 못 함: {e}"))?;
        }
        let env = std::env::var(source::ENV_KEY).ok();
        let now = match env.as_deref().and_then(DataSource::parse) {
            Some(e) => (e, "env"),
            None => (m, "file"),
        };
        *self.mode.lock().unwrap_or_else(|e| e.into_inner()) = now;
        tracing::info!(
            "[자료 받는 곳] {}({}) 로 바꿈 — 지금 {}",
            m.label(),
            m.as_str(),
            now.0.as_str()
        );
        Ok(now)
    }

    /// 상태 — 고른 것 · 서버 갈래 건강 · 마지막 갈래(비밀 없음)
    pub fn source_json(&self) -> serde_json::Value {
        let (m, from) = self.mode();
        let mut v = self.health.json(m, from, self.has_gn());
        v["server"]["url"] = self.gn_url.clone().into();
        v["server"]["key_set"] = (!self.gn_key.is_empty()).into();
        v["kma"]["key_set"] = (!self.org_key.is_empty()).into();
        v
    }
}

/// 실제로 보내기 — 지도 서버(`X-GN-Key`) · 기상청 직접(자리 · 다시 묻기)
impl source::Transport for Net {
    const PEER: &'static str = "지도 서버";
    const HERE: &'static str = "보고서 서버에";

    fn server_ready(&self) -> bool {
        self.has_gn()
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
        if !self.has_gn() {
            return Err(NetErr::Other("지도 서버 열쇠 없음".into()));
        }
        let _slot = self.gn_slots.acquire().await;
        let r = self
            .gn_get(path)
            .query(query)
            .timeout(timeout)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() && !e.is_connect() {
                    NetErr::Timeout
                } else if e.is_connect() {
                    NetErr::Connect
                } else {
                    NetErr::Other("요청 실패".into())
                }
            })?;
        let status = r.status().as_u16();
        let h = r.headers();
        let kma_fail = (h.contains_key("X-GN-Kma-Fail") || h.contains_key("X-GN-Upstream-Fail"))
            && status >= 400;
        let text = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).map(String::from);
        let (anal, got_at) = (text("x-anal"), text(source::GOT_AT));
        let body = r
            .bytes()
            .await
            .map_err(|_| NetErr::Other("답을 못 읽음(지도 서버 경유)".into()))?;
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
        let url = self.fill_keys(url)?; // 조위 · 브이월드 키 — 없으면 부르지 않는다
        let mut u = reqwest::Url::parse(&url).map_err(|e| format!("주소가 잘못됨: {e}"))?;
        let has_auth = u
            .query_pairs()
            .any(|(a, _)| a.eq_ignore_ascii_case("authkey"));
        if has_auth && self.org_key.is_empty() {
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
        // 기관 계정 · 일반 계정 키 어느 것이든 — 통하는 주소로(core::kma::by_account)
        jaenan_core::kma::by_account(u.as_str(), &self.org_key, |u| self.ask(u, slow)).await
    }
}

impl Net {
    /// 기상청에 한 번(끊기거나 502~504 면 1초 뒤 한 번 더) — (상태, 몸)
    async fn ask(&self, u: String, slow: bool) -> Result<(u16, Vec<u8>), String> {
        let cap = Duration::from_secs(if slow { 15 } else { CAP_S });
        let tries = if slow { 1 } else { 2 };
        let ua = !u.starts_with("https://apihub");
        let mut last = String::new();
        for n in 0..tries {
            if n == 1 {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            let _slot = self.slots.acquire().await;
            let mut rb = self.client.get(&u).timeout(cap);
            if ua {
                rb = rb.header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)"); // 날씨누리 · 태풍 지도
            }
            match rb.send().await {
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
}

/// 원문 열쇠 — `jaenan_core::source::raw_key`(지도 서버 `kma.raw_key` 와 같다)
#[cfg(test)]
pub fn raw_key(path: &str, params: &[(String, String)]) -> String {
    source::raw_key(path, params)
}

/// 보고서 단계 하나(`jaenan_core::steps::step`) — 이름 · 시작 · 걸린 시간(끝났으면)
#[derive(Debug)]
pub struct StepRec {
    pub name: String,
    pub t0: Instant,
    pub took: Option<Duration>,
}

fn secs1(d: Duration) -> f64 {
    (d.as_secs_f64() * 10.0).round() / 10.0
}

/// 진행 — `/api/progress` 가 읽는다(작업마다 하나)
#[derive(Debug)]
pub struct Progress {
    pub job: String,
    pub t0: Instant,
    /// 받은 때(유닉스 초) — 먼저 받은 것부터 늘어놓는다
    pub got_at: f64,
    /// 자료 이름 → (성공, 실패, 마지막 까닭)
    pub stat: BTreeMap<String, (u32, u32, String)>,
    pub last: Option<(String, Instant)>,
    pub basis: Vec<serde_json::Value>,
    /// 갈래별 받은 수 [지도 서버, 기상청 직접]
    pub tracks: [u32; 2],
    /// 지나온 단계 — 마지막 것이 지금 단계(끝나지 않았으면 `took` 이 None)
    pub steps: Vec<StepRec>,
    /// 시간 예산을 넘겨 멈추라 — 받기([`JobFetch`])가 더 부르지 않고 바로 실패한다
    pub cancelled: bool,
}

impl Progress {
    pub fn new(job: &str) -> Self {
        let got_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        Progress {
            job: job.into(),
            t0: Instant::now(),
            got_at,
            stat: BTreeMap::new(),
            last: None,
            basis: vec![],
            tracks: [0, 0],
            steps: vec![],
            cancelled: false,
        }
    }

    /// 새 단계 — 앞 단계를 닫고 그 (이름, 걸린 시간)을 돌려준다
    pub fn step(&mut self, name: &str) -> Option<(String, Duration)> {
        let prev = self.end_step();
        self.steps.push(StepRec {
            name: name.into(),
            t0: Instant::now(),
            took: None,
        });
        prev
    }

    /// 지금 단계를 닫는다(끝 · 멈춤)
    pub fn end_step(&mut self) -> Option<(String, Duration)> {
        let s = self.steps.last_mut().filter(|s| s.took.is_none())?;
        let d = s.t0.elapsed();
        s.took = Some(d);
        Some((s.name.clone(), d))
    }

    /// 지금(또는 마지막) 단계 이름 — 없으면 '시작 전'
    pub fn step_name(&self) -> String {
        self.steps
            .last()
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "시작 전".into())
    }

    /// 단계마다 [{name, sec, done}] — sec 는 끝난 것은 걸린 시간, 도는 것은 지금까지
    pub fn steps_json(&self) -> Vec<serde_json::Value> {
        self.steps
            .iter()
            .map(|s| {
                serde_json::json!({"name": s.name, "sec": secs1(s.took.unwrap_or_else(|| s.t0.elapsed())), "done": s.took.is_some()})
            })
            .collect()
    }

    /// 로그 한 줄 — '특보 이력 12.3초 · 강수 표 40.1초(도는 중)'. 1초 못 되는 단계는 뺀다
    pub fn steps_line(&self) -> String {
        let v: Vec<String> = self
            .steps
            .iter()
            .filter_map(|s| {
                let d = s.took.unwrap_or_else(|| s.t0.elapsed());
                (d.as_secs_f64() >= 1.0 || s.took.is_none()).then(|| {
                    format!(
                        "{} {}초{}",
                        s.name,
                        secs1(d),
                        if s.took.is_none() { "(도는 중)" } else { "" }
                    )
                })
            })
            .collect();
        if v.is_empty() {
            "-".into()
        } else {
            v.join(" · ")
        }
    }

    pub fn json(&self) -> serde_json::Value {
        let cur = self.steps.last().filter(|s| s.took.is_none());
        serde_json::json!({
            "running": true,
            "job": self.job,
            "elapsed": self.t0.elapsed().as_secs(),
            "calls": self.stat.iter().map(|(k, (ok, fail, _))| serde_json::json!({"label": k, "ok": ok, "fail": fail})).collect::<Vec<_>>(),
            "last": self.last.as_ref().map(|(l, t)| serde_json::json!({"label": l, "ago": t.elapsed().as_secs()})),
            "step": cur.map(|s| serde_json::json!({"name": s.name, "sec": secs1(s.t0.elapsed())})),
            "steps": self.steps_json(),
            "cancelled": self.cancelled,
            "basis": self.basis,
            "tracks": {"server": self.tracks[0], "kma": self.tracks[1]},
            "받은때": self.got_at,
        })
    }

    /// 끝내 실패한 자료 — [{label, fail, total, why}], 많이 실패한 것부터
    pub fn warn(&self) -> Vec<serde_json::Value> {
        let mut v: Vec<(&String, &(u32, u32, String))> =
            self.stat.iter().filter(|(_, s)| s.1 > 0).collect();
        v.sort_by(|a, b| {
            let fa = a.1.1 as f64 / (a.1.0 + a.1.1) as f64;
            let fb = b.1.1 as f64 / (b.1.0 + b.1.1) as f64;
            fb.partial_cmp(&fa)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.0.cmp(b.0))
        });
        v.into_iter().map(|(k, (ok, f, w))| serde_json::json!({"label": k, "fail": f, "total": ok + f, "why": w})).collect()
    }
}

/// 사람이 읽는 한 줄 — '기상특보 18/207번 · 파고 1/1번(못 받음)'
pub fn warn_line(w: &[serde_json::Value]) -> String {
    w.iter()
        .map(|x| {
            let (f, t) = (
                x["fail"].as_u64().unwrap_or(0),
                x["total"].as_u64().unwrap_or(0),
            );
            format!(
                "{} {f}/{t}번{}",
                x["label"].as_str().unwrap_or(""),
                if f == t { "(못 받음)" } else { "" }
            )
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// 보고서 하나 동안의 받기. ⚠️ 막는(blocking) 함수 — `spawn_blocking` 안에서 부른다
pub struct JobFetch {
    pub net: Arc<Net>,
    pub progress: Arc<Mutex<Progress>>,
    memo: HashMap<String, Vec<u8>>,
    pub calls: usize,
    /// `sample=` 재현 중이면 저장본(기상청 · 날씨누리)
    pub replay: Option<crate::sample::Replay>,
    /// 마지막 지도 서버 답의 x-anal(산사태 그림)
    anal: Option<String>,
    /// 같이 도는 보고서와 나눠 받기(2분 기억) — 감시처럼 늘 새 것이 필요하면 false
    pub share: bool,
}

impl JobFetch {
    /// 이번에 받은 것 {주소: 몸} — 예보 미리 받기(wxpack)가 꺼내 둔다
    pub fn memo(&self) -> &HashMap<String, Vec<u8>> {
        &self.memo
    }

    pub fn new(net: Arc<Net>, progress: Arc<Mutex<Progress>>) -> Self {
        JobFetch {
            net,
            progress,
            memo: HashMap::new(),
            calls: 0,
            replay: None,
            anal: None,
            share: true,
        }
    }

    fn count(&self, label: &str, ok: bool, why: &str) {
        if let Ok(mut p) = self.progress.lock() {
            let s = p.stat.entry(label.to_string()).or_default();
            if ok {
                s.0 += 1;
            } else {
                s.1 += 1;
                s.2 = why.to_string();
            }
        }
    }

    fn broken(&self, label: &str) -> bool {
        self.progress
            .lock()
            .ok()
            .and_then(|p| p.stat.get(label).map(|s| s.1 >= BREAK_N && s.1 > s.0))
            .unwrap_or(false)
    }

    fn slow(&self) -> bool {
        self.progress
            .lock()
            .map(|p| p.t0.elapsed().as_secs() > SLOW_S)
            .unwrap_or(false)
    }

    async fn other(net: &Net, u: &reqwest::Url) -> Result<Vec<u8>, String> {
        let mut rb = net
            .client
            .get(u.as_str())
            .timeout(Duration::from_secs(CAP_S))
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)");
        if net.has_gn() && u.as_str().starts_with(&net.gn_url) {
            rb = rb
                .header("X-GN-Key", &net.gn_key)
                .header(source::STRICT.0, source::STRICT.1);
        }
        let r = rb.send().await.map_err(|e| {
            if e.is_timeout() {
                "응답 없음(시간 초과)".to_string()
            } else {
                "닿지 않음".to_string()
            }
        })?;
        let st = r.status().as_u16();
        let b = r.bytes().await.map_err(|_| "답을 못 읽음".to_string())?;
        if st >= 400 {
            Err(format!("HTTP {st}"))
        } else {
            Ok(b.to_vec())
        }
    }

    /// 주소 하나 — 위 차례대로
    fn fetch(&mut self, url: &str) -> Result<Vec<u8>, String> {
        if let Some(b) = self.replay.as_mut().and_then(|r| r.get(url)) {
            return Ok(b); // 저장본
        }
        if self.progress.lock().is_ok_and(|p| p.cancelled) {
            return Err(CANCELLED.into()); // 시간 예산을 넘겨 멈춘 작업 — 남은 단계가 빨리 끝나게
        }
        let net = self.net.clone();
        if !source::governed(url) {
            let url = net.fill_keys(url)?;
            let u = reqwest::Url::parse(&url).map_err(|e| format!("주소가 잘못됨: {e}"))?;
            return net.handle.block_on(Self::other(&net, &u));
        }
        let lab = label(url);
        if let Ok(mut p) = self.progress.lock() {
            p.last = Some((lab.clone(), Instant::now()));
        }
        if self.broken(&lab) {
            let why = "기상청이 계속 답하지 않아 건너뜀";
            self.count(&lab, false, why);
            return Err(format!("{lab} — {why}"));
        }
        let slow = self.slow();
        self.calls += 1;
        let (mode, _) = net.mode();
        let got = net
            .handle
            .block_on(source::fetch(&*net, mode, &net.health, url, slow));
        self.anal = got.anal.clone();
        if let Some(fb) = &got.fell_back {
            tracing::warn!("[자료 받는 곳] {lab}: {fb}");
        }
        if let Some(t) = got.track {
            tracing::debug!("[자료 받는 곳] {lab} ← {}", t.label());
            if let Ok(mut p) = self.progress.lock() {
                p.tracks[(t == Track::Kma) as usize] += 1;
            }
        }
        match &got.r {
            Ok(_) => self.count(&lab, true, ""),
            Err(e) => self.count(&lab, false, e),
        }
        got.r
    }
}

impl jaenan_core::Fetch for JobFetch {
    fn last_anal(&self) -> Option<String> {
        self.anal.clone()
    }

    fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
        if let Some(b) = self.memo.get(url) {
            return Ok(b.clone()); // 한 번 만드는 동안 같은 주소는 한 번만
        }
        if self.progress.lock().is_ok_and(|p| p.cancelled) {
            return Err(CANCELLED.into()); // 같이 받기 자리도 잡지 않는다(다른 작업이 이 실패를 나눠 받지 않게)
        }
        // 산사태 그림은 x-anal 이 같이 와야 해서 나눠 받지 않는다
        if self.replay.is_some() || !self.share || url.starts_with(source::SLIDE_IMG) {
            let r = self.fetch(url); // 저장본 재현 · 감시 — 나눠 쓰지 않는다
            if self.replay.is_none() {
                source::note_used(&self.net.health, url);
            }
            if let Ok(b) = &r {
                self.memo.insert(url.to_string(), b.clone());
            }
            return r;
        }
        // 같이 도는 보고서와 나눠 받기 — 같은 주소는 한 번만 부르고 2분 동안 다시 쓴다
        let net = self.net.clone();
        let (r, shared) = net.shared.get_or(url, || self.fetch(url));
        source::note_used(&net.health, url); // 기한 지난 자료 · 지도 서버가 멈춰 직접 받는 중 — 보고서 메모로
        if shared && source::governed(url) {
            let lab = label(url);
            match &r {
                Ok(_) => self.count(&lab, true, ""),
                Err(e) => self.count(&lab, false, e),
            }
        }
        if let Ok(b) = &r {
            self.memo.insert(url.to_string(), b.clone());
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(
            label("https://apihub-pub.kma.go.kr/api/typ01/url/unknown.php?a=aws"),
            "unknown.php"
        );
    }

    #[test]
    fn raw_keys() {
        let q = vec![
            ("tm2".to_string(), "2".to_string()),
            ("authKey".into(), "x".into()),
            ("disp".into(), "0".into()),
            ("help".into(), "1".into()),
            ("tm1".into(), "1".into()),
        ];
        assert_eq!(raw_key("/p", &q), "/p?help=1&tm1=1&tm2=2");
    }

    /// 단계 — 새 단계가 앞 단계를 닫고, 진행 JSON 에 지금 단계 · 단계마다 시간, 멈추면 받기가 바로 실패
    #[test]
    fn steps_and_cancel() {
        use jaenan_core::Fetch;
        let p = Arc::new(Mutex::new(Progress::new("nature")));
        assert_eq!(p.lock().unwrap().step_name(), "시작 전");
        assert!(p.lock().unwrap().step("특보 이력").is_none());
        let prev = p.lock().unwrap().step("강수 표").unwrap();
        assert_eq!(prev.0, "특보 이력");
        let j = p.lock().unwrap().json();
        assert_eq!(j["step"]["name"], "강수 표");
        assert_eq!(j["steps"].as_array().unwrap().len(), 2);
        assert_eq!(j["steps"][0]["done"], true);
        assert_eq!(j["steps"][1]["done"], false);
        // 걸린 시간은 그때그때 다르다(바쁜 컴퓨터에서는 0초가 아니라 0.1초) — 이름과 '도는 중' 만 본다
        let line = p.lock().unwrap().steps_line();
        let last = line.rsplit(" · ").next().unwrap();
        assert!(
            last.starts_with("강수 표 ") && last.ends_with("초(도는 중)"),
            "{line}"
        );
        p.lock().unwrap().end_step();
        assert!(p.lock().unwrap().json()["step"].is_null());
        // 멈춘 작업 — 바깥을 부르지 않고 바로 실패(주소는 닿지 않는 곳이어도 상관없다)
        let rt = tokio::runtime::Runtime::new().unwrap();
        let net = Arc::new(Net::new(&Keys::from_pairs(&[]), 1, rt.handle().clone()));
        p.lock().unwrap().cancelled = true;
        let mut f = JobFetch::new(net, p.clone());
        assert_eq!(
            f.get("https://apihub-pub.kma.go.kr/api/typ01/url/wrn_now_data.php?authKey=")
                .unwrap_err(),
            CANCELLED
        );
        assert_eq!(f.calls, 0);
    }

    #[test]
    fn warn_sorted() {
        let mut p = Progress::new("x");
        p.stat.insert("파고".into(), (0, 1, "HTTP 504".into()));
        p.stat
            .insert("기상특보".into(), (189, 18, "시간 초과".into()));
        p.stat.insert("통보문".into(), (3, 0, String::new()));
        let w = p.warn();
        assert_eq!(w.len(), 2);
        assert_eq!(w[0]["label"], "파고");
        assert_eq!(warn_line(&w), "파고 1/1번(못 받음) · 기상특보 18/207번");
    }
}

#[cfg(test)]
mod loopback {
    //! 가짜 지도 서버(루프백)로 지키미 차례를 본다 — 기상청은 부르지 않는다
    use super::*;
    use axum::{Router, http::HeaderMap, routing::get};
    use jaenan_core::Fetch;

    #[tokio::test(flavor = "multi_thread")]
    async fn monitor_first() {
        let fake = Router::new()
            .route("/api/alerts/raw", get(|| async { "ALERT-RAW" }))
            .route(
                "/api/kma/raw",
                get(|q: axum::extract::RawQuery| async move {
                    if q.0.unwrap_or_default().contains("nph-aws2_min") {
                        "MIN-RAW".to_string()
                    } else {
                        String::new()
                    }
                }),
            )
            .route(
                "/api/kma/pass",
                get(|h: HeaderMap, q: axum::extract::RawQuery| async move {
                    let q = q.0.unwrap_or_default();
                    assert_eq!(h.get("x-gn-key").unwrap(), "gk");
                    assert_eq!(h.get("x-gn-strict").unwrap(), "1");
                    assert!(!q.to_lowercase().contains("authkey"), "{q}");
                    if q.contains("fail") {
                        (
                            axum::http::StatusCode::BAD_GATEWAY,
                            [("X-GN-Kma-Fail", "1")],
                            "x".to_string(),
                        )
                    } else {
                        (
                            axum::http::StatusCode::OK,
                            [("X-GN-Kma-Fail", "")],
                            format!("PASS {q}"),
                        )
                    }
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gn = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
        let keys = Keys::from_pairs(&[("GN_URL", &gn), ("GN_API_KEY", "gk")]);
        let net = Arc::new(Net::new(&keys, 2, tokio::runtime::Handle::current()));
        let prog = Arc::new(Mutex::new(Progress::new("t")));
        let p2 = prog.clone();
        tokio::task::spawn_blocking(move || {
            let mut f = JobFetch::new(net, p2);
            let h = "https://apihub-pub.kma.go.kr";
            assert_eq!(
                f.get(&format!(
                    "{h}/api/typ01/url/wrn_now_data.php?fe=f&tm=&disp=0&help=1&authKey="
                ))
                .unwrap(),
                b"ALERT-RAW"
            );
            assert_eq!(
                f.get(&format!(
                    "{h}/api/typ01/cgi-bin/url/nph-aws2_min?tm1=1&stn=0&disp=0&help=0&authKey="
                ))
                .unwrap(),
                b"MIN-RAW"
            );
            let b = f
                .get(&format!("{h}/api/typ01/url/fct_afs_dl.php?reg=&authKey="))
                .unwrap();
            assert!(
                String::from_utf8_lossy(&b)
                    .starts_with("PASS path=%2Fapi%2Ftyp01%2Furl%2Ffct_afs_dl.php")
            );
            let e = f
                .get(&format!("{h}/api/typ01/url/fail.php?authKey="))
                .unwrap_err();
            assert!(e.contains("502"), "{e}");
        })
        .await
        .unwrap();
        let p = prog.lock().unwrap();
        assert_eq!(p.stat["기상특보"], (1, 0, String::new()));
        assert_eq!(p.stat["fail.php"].1, 1);
    }

    /// 자료 받는 곳 — 서버만 · 서버 먼저 · 기상청 직접만. 기상청 키는 비워 두어 기상청 쪽 길은 '키 없음'으로 드러난다(바깥에 안 나간다)
    #[tokio::test(flavor = "multi_thread")]
    async fn modes_with_loopback() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static HITS: AtomicUsize = AtomicUsize::new(0);
        let fake = Router::new().route(
            "/api/kma/pass",
            get(|| async {
                HITS.fetch_add(1, Ordering::SeqCst);
                "PASS"
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
        // 닫힌 자리 — 지도 서버가 꺼졌다
        let dead = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            format!("http://{}", l.local_addr().unwrap())
        };
        let u = "https://apihub-pub.kma.go.kr/api/typ01/url/fct_afs_dl.php?reg=&authKey=";
        let run = |gn: String, mode: DataSource| async move {
            let keys = Keys::from_pairs(&[("GN_URL", &gn), ("GN_API_KEY", "gk")]);
            let net = Arc::new(Net::new(&keys, 2, tokio::runtime::Handle::current()));
            net.set_mode(mode).unwrap();
            let n2 = net.clone();
            let r = tokio::task::spawn_blocking(move || {
                let mut f = JobFetch::new(n2, Arc::new(Mutex::new(Progress::new("t"))));
                f.get(u)
            })
            .await
            .unwrap();
            (r, net)
        };
        let (r, net) = run(up.clone(), DataSource::Auto).await;
        assert_eq!(r.unwrap(), b"PASS");
        assert_eq!(net.health.last_track(), Some(Track::Server));
        // 당분간 서버 경유 동안 — 무엇을 골랐든 서버에만 묻고, 꺼져 있으면 안내와 함께 실패(이 서버 키로는 부르지 않는다)
        if source::VIA_SERVER {
            let hits = HITS.load(Ordering::SeqCst);
            let (r, net) = run(up, DataSource::KmaOnly).await;
            assert_eq!(r.unwrap(), b"PASS");
            assert_eq!(HITS.load(Ordering::SeqCst), hits + 1);
            assert_eq!(net.source_json()["via_server"], source::VIA_SERVER_NOTE);
            // 닫힌 자리 = 지도 서버가 멈춤 → 이 서버 키로 직접 — 이 시험엔 키가 없어 '키 없음'으로 드러난다(바깥에 안 나간다)
            let (r, net) = run(dead, DataSource::KmaOnly).await;
            let e = r.unwrap_err();
            assert!(
                e.contains("지도 서버가 멈췄고 보고서 서버에 기상청 키가 없습니다")
                    && e.contains("단기 · 중기예보"),
                "{e}"
            );
            assert_eq!(net.source_json()["server"]["state"], "dead");
            assert_eq!(net.source_json()["kma"]["fail"], 0);
            return;
        }
        let (r, net) = run(dead.clone(), DataSource::Auto).await;
        assert!(r.unwrap_err().contains("ORG_API_KEY")); // 서버가 꺼져 기상청 직접으로 갔다
        assert_eq!(net.source_json()["server"]["state"], "down");
        let (r, _) = run(dead, DataSource::ServerOnly).await;
        let e = r.unwrap_err();
        assert!(e.contains("서버만") && e.contains("단기 · 중기예보"), "{e}");
        let before = HITS.load(Ordering::SeqCst);
        let (r, net) = run(up, DataSource::KmaOnly).await;
        assert!(r.unwrap_err().contains("ORG_API_KEY"));
        assert_eq!(HITS.load(Ordering::SeqCst), before); // 지도 서버를 부르지 않았다
        assert_eq!(net.health.last_track(), Some(Track::Kma));
    }

    /// 보고서 자료 길(`/api/report-data/*`) — 정시 관측 · 조위 · 브이월드 · 산사태 그림, 그리고 '서버만' · '기상청 직접만'이 바깥 · 대시보드를 부르지 않는지
    #[tokio::test(flavor = "multi_thread")]
    async fn report_data_with_loopback() {
        use axum::extract::RawQuery;
        use std::sync::atomic::{AtomicUsize, Ordering};
        static HITS: AtomicUsize = AtomicUsize::new(0);
        let key_ok = |h: &HeaderMap| {
            HITS.fetch_add(1, Ordering::SeqCst);
            h.get("x-gn-key").map(|v| v.as_bytes()) == Some(b"gk")
        };
        let fake = Router::new()
            .route(
                "/api/report-data/aws-hourly",
                get(move |h: HeaderMap, q: RawQuery| async move {
                    let q = q.0.unwrap_or_default();
                    assert!(
                        key_ok(&h) && q.starts_with("format=awsh&") && !q.contains("authKey"),
                        "{q}"
                    );
                    if q.contains("tm=202612070100") {
                        (axum::http::StatusCode::OK, "AWSH".to_string())
                    } else {
                        (axum::http::StatusCode::NOT_FOUND, "{}".to_string())
                    }
                }),
            )
            .route(
                "/api/kma/pass",
                get(move |h: HeaderMap| async move {
                    assert!(key_ok(&h));
                    "PASS"
                }),
            )
            .route(
                "/api/report-data/tide",
                get(move |h: HeaderMap, q: RawQuery| async move {
                    let q = q.0.unwrap_or_default();
                    assert!(key_ok(&h) && !q.contains("serviceKey"), "{q}");
                    if q.contains("reqDate=20261207") {
                        (axum::http::StatusCode::OK, "TIDE".to_string())
                    } else {
                        (axum::http::StatusCode::NOT_FOUND, "{}".to_string())
                    }
                }),
            )
            .route(
                "/api/report-data/vworld-tile",
                get(move |h: HeaderMap, q: RawQuery| async move {
                    assert!(key_ok(&h));
                    assert_eq!(q.0.unwrap_or_default(), "layer=Satellite&z=10&x=873&y=395");
                    "TILE"
                }),
            )
            .route(
                "/api/report-data/slide-img",
                get(move |h: HeaderMap| async move {
                    assert!(key_ok(&h));
                    ([("x-anal", "2026120714")], "PNG")
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gn = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
        let keys = Keys::from_pairs(&[("GN_URL", &gn), ("GN_API_KEY", "gk")]); // 기상청 · 조위 · 브이월드 키 없음 — 직접 길은 '키 없음'
        let net = Arc::new(Net::new(&keys, 2, tokio::runtime::Handle::current()));
        let n2 = net.clone();
        tokio::task::spawn_blocking(move || {
            let mut f = JobFetch::new(n2.clone(), Arc::new(Mutex::new(Progress::new("t"))));
            let h = "https://apihub-pub.kma.go.kr/api/typ01/url/awsh.php";
            let tide = "https://apis.data.go.kr/1192136/surveyTideLevel/GetSurveyTideLevelApiService?serviceKey={DATA_GO_KR_KEY}&type=json&obsCode=DT_0062";
            let tile = "https://api.vworld.kr/req/wmts/1.0.0/{VWORLD_KEY}/Satellite/10/395/873.jpeg";
            let slide = format!("{}?srs=3857&bbox=1,2,3,4&w=5&h=6", source::SLIDE_IMG);
            // 서버 먼저
            assert_eq!(f.get(&format!("{h}?var=RN&tm=202612070100&help=0&authKey=")).unwrap(), b"AWSH");
            assert_eq!(f.get(&format!("{h}?tm=202612070200&help=0&authKey=")).unwrap(), b"PASS"); // 404 → 대신 받기
            assert_eq!(f.get(&format!("{tide}&reqDate=20261207")).unwrap(), b"TIDE");
            let e = f.get(&format!("{tide}&reqDate=20200101")).unwrap_err(); // 404 → 이 자료만 직접 → 키 없음(바깥에 안 나감). 당분간 서버 경유 동안은 직접 길이 없다
            assert!(e.contains(if source::VIA_SERVER { source::VIA_SERVER_NOTE } else { "DATA_GO_KR_KEY" }), "{e}");
            assert!(!n2.health.down());
            assert_eq!(f.get(tile).unwrap(), b"TILE");
            use jaenan_core::Fetch;
            assert_eq!(f.get(&slide).unwrap(), b"PNG");
            assert_eq!(f.last_anal().as_deref(), Some("2026120714"));
            // 서버만 — 지도 서버 길이 없는 태풍 지도는 바깥에 안 나가고 실패
            n2.set_mode(DataSource::ServerOnly).unwrap();
            let e = f.get("https://typgis.kma.go.kr/typhoon/typhoon/wms?SERVICE=WMS").unwrap_err();
            assert!(e.contains("서버만"), "{e}");
            // 기상청 직접만 — 대시보드를 부르지 않는다(브이월드 키가 없어 바깥도 안 부른다)
            n2.set_mode(DataSource::KmaOnly).unwrap();
            if source::VIA_SERVER {
                assert_eq!(f.get(&format!("{slide}&g=1")).unwrap(), b"PNG"); // 당분간은 이것도 서버에서
                return;
            }
            let before = HITS.load(Ordering::SeqCst);
            let e = f
                .get("https://api.vworld.kr/req/wmts/1.0.0/{VWORLD_KEY}/Hybrid/10/395/873.png")
                .unwrap_err();
            assert!(e.contains("VWORLD_KEY"), "{e}");
            assert!(f.get(&format!("{slide}&g=1")).is_err());
            assert_eq!(HITS.load(Ordering::SeqCst), before);
        })
        .await
        .unwrap();
    }

    /// 같이 도는 보고서 넷이 같은 자료를 물어도 지도 서버는 한 번만 부른다(나눠 받기)
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn shared_fetch_across_jobs() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static HITS: AtomicUsize = AtomicUsize::new(0);
        let fake = Router::new().route(
            "/api/kma/pass",
            get(|| async {
                HITS.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(200)).await;
                "PASS"
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gn = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
        let keys = Keys::from_pairs(&[("GN_URL", &gn), ("GN_API_KEY", "gk")]);
        let net = Arc::new(Net::new(&keys, 2, tokio::runtime::Handle::current()));
        let u = "https://apihub-pub.kma.go.kr/api/typ01/url/fct_afs_dl.php?reg=&tmfc=1&authKey=";
        let hs: Vec<_> = (0..4)
            .map(|i| {
                let net = net.clone();
                tokio::task::spawn_blocking(move || {
                    let p = Arc::new(Mutex::new(Progress::new(&format!("job{i}"))));
                    let mut f = JobFetch::new(net, p.clone());
                    let b = f.get(u).unwrap();
                    let ok = p.lock().unwrap().stat["단기 · 중기예보"].0;
                    (b, ok)
                })
            })
            .collect();
        for h in hs {
            let (b, ok) = h.await.unwrap();
            assert_eq!((b.as_slice(), ok), (&b"PASS"[..], 1)); // 작업마다 제 진행에 성공 1
        }
        assert_eq!(HITS.load(Ordering::SeqCst), 1);
        assert_eq!(net.shared.counts(), (1, 3));
    }
}
