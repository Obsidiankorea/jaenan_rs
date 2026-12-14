//! 스방(경남 스마트 통합 방재시스템, 내부망) — 파이썬 `bangjae_bridge` · 경남기상지도 `app/bangjae.py` 의 필요한 몫.
//!
//! - 닿나(`reachable`): 스방 서버에 TCP 로 1.5초 — 5분마다 다시. 환경변수 BANGJAE_ON=1 늘 켬 · 0 늘 끔
//! - 계정: api_keys.txt 의 BANGJAE_ID · BANGJAE_PW, 없으면 스방 프로그램 폴더의 `bangjae_account.json`
//!   (윈도에서 DPAPI 로 잠근 pw_dpapi 는 같은 PC · 같은 계정에서만 풀린다 — 평문 pw 도 읽는다)
//! - 로그인: POST /loginProcess {USER_ID, USER_PWD = SHA1(pw) hex}. GET 이 빈 배열이면 로그인이 필요하다는 뜻 → 로그인하고 한 번 더
//! - 현재기온: GET /dt091/list1?toDate=YYYYMMDD&toTime=HH → org_name 앞 두 글자 · nowtmpt_val. 빈 정시는 두 시간까지 당겨 본다
//! - [보고서 › 강우/강풍]: GET /dt090/list3?frDate=YYYYMMDD&toDate=YYYYMMDD&toTime=HH(시작은 날짜만) → 시군마다 한 줄
//!   (org_name · totalsum 기간누적 · rtu_name/rtu_rain_val 그 시군 다우지점). 일일상황보고 '강우/강풍 보고서 기준' · 스방 평균강수량.
//!   요청 모양은 경남기상지도 `app/bangjae.py sigun_rain`(옆 프로그램 bangjae 에서 실측으로 배운 것), 뽑는 규칙은 `bangjae_bridge.강우강풍보고` 그대로
//! - [보고서 › 시간강우량]: GET /dt096/list?orgCode=&rtuMbdy=total&toDate=YYYYMMDD&toTime=23 — 하루씩, 265개소(기상청 53 · 경남 212).
//!   일일상황보고 다우지점 '스방 데이터'와 기상청 지점 대조(장치코드 3자리 = 기상청). 계산은 [`crate::rain265`](스방 프로그램 `bangjae.py` 그대로)

use crate::home;
use chrono::{Duration, NaiveDateTime, Timelike};
use std::collections::HashMap;
use std::sync::Mutex;

const DEFAULT: &str = "http://112.100.10.186:8080";
static REACH: Mutex<Option<(std::time::Instant, bool)>> = Mutex::new(None);

pub fn base() -> String {
    std::env::var("BANGJAE_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let k = home::key("BANGJAE_BASE");
            if k.is_empty() { DEFAULT.into() } else { k }
        })
}

/// 스방 서버에 닿나(행망 PC 인가)
pub fn reachable() -> bool {
    match std::env::var("BANGJAE_ON").as_deref() {
        Ok("1") => return true,
        Ok("0") => return false,
        _ => {}
    }
    let mut g = REACH.lock().unwrap();
    if let Some((t, v)) = *g
        && t.elapsed().as_secs() < 300
    {
        return v;
    }
    let b = base();
    let hostport = b
        .split("://")
        .nth(1)
        .unwrap_or(&b)
        .split('/')
        .next()
        .unwrap_or("")
        .to_string();
    let hp = if hostport.contains(':') {
        hostport
    } else {
        format!("{hostport}:80")
    };
    use std::net::ToSocketAddrs;
    let ok = hp
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .is_some_and(|a| {
            std::net::TcpStream::connect_timeout(&a, std::time::Duration::from_millis(1500)).is_ok()
        });
    *g = Some((std::time::Instant::now(), ok));
    ok
}

/// 스방 프로그램 폴더 — 환경변수 BANGJAE_DIR → 전체설정 bangjae_dir(상대면 앱 폴더 기준) → 옆 폴더 ..\bangjae
fn bangjae_dir() -> std::path::PathBuf {
    if let Ok(d) = std::env::var("BANGJAE_DIR")
        && !d.is_empty()
    {
        return d.into();
    }
    let p = home::prefs();
    let v = p
        .get("bangjae_dir")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(r"..\bangjae")
        .replace('\\', std::path::MAIN_SEPARATOR_STR);
    let pb = std::path::PathBuf::from(&v);
    if pb.is_absolute() {
        pb
    } else {
        home::root().join(pb)
    }
}

#[cfg(windows)]
fn dpapi(b64: &str) -> Option<String> {
    use base64::Engine;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptUnprotectData};
    let mut data = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .ok()?;
    let inp = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_mut_ptr(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &inp,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            &mut out,
        )
    };
    if ok == 0 || out.pbData.is_null() {
        return None;
    }
    let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { windows_sys::Win32::Foundation::LocalFree(out.pbData as _) };
    String::from_utf8(v).ok()
}
#[cfg(not(windows))]
fn dpapi(_b64: &str) -> Option<String> {
    None
}

/// reqwest 오류 → 원인 사슬까지 한 줄로(“error sending request” 만으로는 무엇이 막혔는지 모른다)
fn why(e: &reqwest::Error) -> String {
    let mut s = e.to_string();
    let mut src = std::error::Error::source(e);
    while let Some(x) = src {
        let t = x.to_string();
        if !s.contains(&t) {
            s.push_str(" ← ");
            s.push_str(&t);
        }
        src = x.source();
    }
    if e.is_timeout() {
        s.push_str(" [시간 초과]");
    } else if e.is_connect() {
        s.push_str(" [연결 안 됨 — 방화벽 · 보안 프로그램 · 주소 확인]");
    }
    s
}

/// 본문 앞부분 한 줄(로그용)
fn peek(body: &str) -> String {
    let t: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        "빈 본문".into()
    } else {
        t.chars().take(120).collect()
    }
}

/// (아이디, 비밀번호) — 없으면 None
pub fn credentials() -> Option<(String, String)> {
    let (i, p) = (home::key("BANGJAE_ID"), home::key("BANGJAE_PW"));
    if !i.is_empty() && !p.is_empty() {
        return Some((i, p));
    }
    let d: serde_json::Value =
        serde_json::from_slice(&std::fs::read(bangjae_dir().join("bangjae_account.json")).ok()?)
            .ok()?;
    let uid = d["id"].as_str()?.to_string();
    if let Some(enc) = d["pw_dpapi"].as_str() {
        return dpapi(enc).map(|pw| (uid, pw));
    }
    d["pw"].as_str().map(|pw| (uid, pw.to_string()))
}

fn sha1_hex(s: &str) -> String {
    use sha1::{Digest, Sha1};
    Sha1::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub struct Client {
    c: reqwest::Client,
    base: String,
    logged: bool,
}

impl Client {
    pub fn new() -> Result<Self, String> {
        Self::with_base(&base())
    }

    /// 주소를 정해 — 시험은 가짜 스방(127.0.0.1)으로(환경변수를 바꾸면 같이 도는 시험끼리 엉킨다)
    pub fn with_base(b: &str) -> Result<Self, String> {
        let c = reqwest::Client::builder()
            .cookie_store(true)
            .no_proxy() // 내부망 주소 — 행망 PC 의 시스템 프록시(인터넷용)로 보내면 못 닿는다. 파이썬은 프록시 예외 목록을 따라 직접 붙었다
            .danger_accept_invalid_certs(true) // 내부망 장비가 인증서를 갈아 끼운다
            .connect_timeout(std::time::Duration::from_secs(5))
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            c,
            base: b.trim_end_matches('/').to_string(),
            logged: false,
        })
    }

    async fn login(&mut self) -> Result<(), String> {
        let (uid, pw) = credentials().ok_or("스방 계정이 없다 — api_keys.txt 에 BANGJAE_ID/BANGJAE_PW 를 넣거나 스방 프로그램에서 계정을 저장한다")?;
        let r = self
            .c
            .post(format!("{}/loginProcess", self.base))
            .json(&serde_json::json!({"USER_ID": uid, "USER_PWD": sha1_hex(&pw)}))
            .send()
            .await
            .map_err(|e| format!("스방 로그인 실패: {}", why(&e)))?;
        let (st, body) = (r.status(), r.text().await.unwrap_or_default());
        let d: serde_json::Value = serde_json::from_str(&body).map_err(|_| {
            format!(
                "스방 로그인 응답이 JSON 이 아니다(HTTP {st}: {})",
                peek(&body)
            )
        })?;
        if d["USER_OK"].as_bool() != Some(true)
            && d["USER_OK"]
                .as_str()
                .is_none_or(|s| s.is_empty() || s == "false")
        {
            return Err(
                if d["IS_LOCK"]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case("y"))
                {
                    "스방 로그인 실패가 쌓여 계정이 잠겼다".into()
                } else {
                    "스방 아이디 또는 비밀번호가 맞지 않는다".into()
                },
            );
        }
        self.logged = true;
        Ok(())
    }

    /// GET 한 번 → (HTTP 상태, 본문)
    async fn fetch(
        &self,
        url: &str,
        q: &[(&str, String)],
    ) -> Result<(reqwest::StatusCode, String), String> {
        let r = self
            .c
            .get(url)
            .query(q)
            .send()
            .await
            .map_err(|e| format!("스방 연결 실패: {}", why(&e)))?;
        Ok((r.status(), r.text().await.unwrap_or_default()))
    }

    /// GET — 빈 배열이거나 JSON 이 아니면(로그인 화면) 로그인하고 한 번 더. 그래도 JSON 이 아니면 상태 · 본문 앞부분을 Err 로
    pub async fn get(
        &mut self,
        path: &str,
        q: &[(&str, String)],
    ) -> Result<Vec<serde_json::Value>, String> {
        let url = format!("{}{path}", self.base);
        let (mut st, mut body) = self.fetch(&url, q).await?;
        let mut out = serde_json::from_str::<serde_json::Value>(&body).ok();
        if out
            .as_ref()
            .is_none_or(|v| v.as_array().is_some_and(|a| a.is_empty()))
            && !self.logged
        {
            self.login().await?;
            (st, body) = self.fetch(&url, q).await?;
            out = serde_json::from_str(&body).ok();
        }
        let Some(out) = out else {
            return Err(format!(
                "스방 응답이 JSON 이 아니다(HTTP {st}: {})",
                peek(&body)
            ));
        };
        Ok(out.as_array().cloned().unwrap_or_default())
    }
}

/// 스방 [보고서 › 기온] 현재기온 — ({시군: ℃}, 쓴 정시). 못 받거나 비면 Err
pub fn current_temps(at: NaiveDateTime) -> Result<(HashMap<String, f64>, NaiveDateTime), String> {
    if !reachable() {
        return Err(format!(
            "스방 서버 {} 에 닿지 않는다(행망 밖이거나 방화벽 · 보안 프로그램이 막음)",
            base()
        ));
    }
    tauri::async_runtime::block_on(async {
        let mut c = Client::new()?;
        let mut t = at.with_minute(0).unwrap().with_second(0).unwrap();
        for _ in 0..3 {
            let raw = c
                .get(
                    "/dt091/list1",
                    &[
                        ("toDate", t.format("%Y%m%d").to_string()),
                        ("toTime", format!("{:02}", t.hour())),
                    ],
                )
                .await?;
            let mut v = HashMap::new();
            for o in raw {
                let name: String = o["org_name"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .chars()
                    .take(2)
                    .collect();
                let x = o["nowtmpt_val"].as_f64().or_else(|| {
                    o["nowtmpt_val"]
                        .as_str()
                        .and_then(|s| s.trim().parse().ok())
                });
                if let Some(x) = x {
                    v.insert(name, x);
                }
            }
            if !v.is_empty() {
                return Ok((v, t));
            }
            t -= Duration::hours(1);
        }
        Err(format!(
            "스방 기온 화면이 비어 왔다({}시부터 두 시간 전까지)",
            at.format("%m.%d. %H")
        ))
    })
}

/// 스방 [보고서 › 강우/강풍] 화면 — 일일상황보고가 쓰는 몫(`bangjae_bridge.강우강풍보고` 의 평균 · 다우지점 · 시군다우).
/// shortcut: 화면 맨 아래 표(표 · 시간칸)는 옮기지 않았다 — 일일상황보고는 안 쓰고, 시간 칸 머리(`bangjae.시간컬럼`)가 스방 프로그램 안에 있다
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RainReport {
    /// {시군(스방이 준 이름 그대로 — '함양군'): 기간누적 mm} — 음수(누적계 보정)는 0
    pub avg: HashMap<String, f64>,
    /// 화면 위 '다우지점 순위' 그대로 — [(시군, 지점, mm)] ≤3
    pub top: Vec<(String, String, f64)>,
    /// 시군마다 한 곳 [(시군, 지점, mm)] — 목록(관제) 차례
    pub per_sigun: Vec<(String, String, f64)>,
}

/// 파이썬 float(x) 처럼 — 수 · 수 글자(앞뒤 빈칸 허용)면 값, 아니면 None
fn num(v: &serde_json::Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
}

/// dt090/list3 응답 → [`RainReport`]. 다우지점 순위는 화면 스크립트(dt090Page.do) 규칙 그대로 —
/// 값 내림차순(안정 정렬 — 동점은 목록 차례) → 이름 있고 0 보다 큰 것 → 3개 (`bangjae_bridge.강우강풍보고`)
pub fn parse_list3(raw: &[serde_json::Value]) -> RainReport {
    let mut r = RainReport::default();
    for o in raw {
        let sigun = o["org_name"]
            .as_str()
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if sigun.is_empty() {
            continue;
        }
        if let Some(v) = num(&o["totalsum"]) {
            r.avg.insert(sigun.clone(), v.max(0.0)); // 누적계 보정으로 음수가 실제로 온다
        }
        let name = o["rtu_name"]
            .as_str()
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if let Some(v) = num(&o["rtu_rain_val"])
            && !name.is_empty()
        {
            r.per_sigun.push((sigun, name, v));
        }
    }
    let mut rank = r.per_sigun.clone();
    rank.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal)); // sort_by 는 안정 정렬
    r.top = rank
        .into_iter()
        .filter(|t| !t.1.is_empty() && t.2 > 0.0)
        .take(3)
        .collect();
    r
}

/// list3 요청 인자 — 시작은 날짜만(스방 화면도 날짜만 받는다), 끝은 날짜 · 시
fn list3_query(st: NaiveDateTime, en: NaiveDateTime) -> Vec<(&'static str, String)> {
    vec![
        ("frDate", st.format("%Y%m%d").to_string()),
        ("toDate", en.format("%Y%m%d").to_string()),
        ("toTime", format!("{:02}", en.hour())),
    ]
}

async fn list3_with(
    c: &mut Client,
    st: NaiveDateTime,
    en: NaiveDateTime,
) -> Result<Vec<serde_json::Value>, String> {
    c.get("/dt090/list3", &list3_query(st, en)).await
}

/// 스방 [보고서 › 강우/강풍]의 강풍 목록(list2) — 시군마다 한 줄(org_name · winds_val · tm · lnk_id). 쿼리는 list3 와 같다(없으면 HTTP 400)
async fn list2_with(
    c: &mut Client,
    st: NaiveDateTime,
    en: NaiveDateTime,
) -> Result<Vec<serde_json::Value>, String> {
    c.get("/dt090/list2", &list3_query(st, en)).await
}

/// list2 행 → {시군: 풍속 m/s}. winds_val 은 '숫자.숫자' 글(숫자로 와도 받는다), 못 읽는 줄은 건너뛴다
pub fn parse_list2(raw: &[serde_json::Value]) -> HashMap<String, f64> {
    raw.iter()
        .filter_map(|r| {
            let name = r.get("org_name")?.as_str()?.trim().to_string();
            let v = r.get("winds_val")?;
            let v = v
                .as_f64()
                .or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))?;
            (!name.is_empty() && v >= 0.0).then_some((name, v))
        })
        .collect()
}

/// 스방 시군 최대풍속 {시군: m/s} — 강우/강풍 화면의 강풍 목록(list2). 못 받거나 비면 Err(부르는 쪽이 기상청 AWS 로 대신하고 알린다)
pub fn sigun_wind(st: NaiveDateTime, en: NaiveDateTime) -> Result<HashMap<String, f64>, String> {
    if !reachable() {
        return Err(not_reachable());
    }
    tauri::async_runtime::block_on(async {
        let mut c = Client::new()?;
        let m = parse_list2(&list2_with(&mut c, st, en).await?);
        if m.is_empty() {
            Err("스방 강풍 목록이 비어 왔다".into())
        } else {
            Ok(m)
        }
    })
}

fn not_reachable() -> String {
    format!(
        "스방 서버 {} 에 닿지 않는다(행망 밖이거나 방화벽 · 보안 프로그램이 막음)",
        base()
    )
}

/// 스방 [보고서 › 강우/강풍] 화면 그대로 — 일일상황보고 '강우/강풍 보고서 기준'. 못 받거나 비어 오면 Err(그때 기상청으로 대신하지 않는 것은 부르는 쪽 몫)
pub fn rain_report(st: NaiveDateTime, en: NaiveDateTime) -> Result<RainReport, String> {
    if !reachable() {
        return Err(not_reachable());
    }
    tauri::async_runtime::block_on(async {
        let mut c = Client::new()?;
        rain_report_with(&mut c, st, en).await
    })
}

async fn rain_report_with(
    c: &mut Client,
    st: NaiveDateTime,
    en: NaiveDateTime,
) -> Result<RainReport, String> {
    let raw = list3_with(c, st, en).await?;
    if raw.is_empty() {
        return Err("스방 강우/강풍 보고서가 비어 왔다(로그인 · 점검 확인)".into());
    }
    Ok(parse_list3(&raw))
}

/// 스방 시군 평균강수량 {시군: mm} — 강우/강풍 화면(list3)의 기간누적(`bangjae_bridge.평균강수량` — '강수량 보고서가 쓰는 바로 그 값').
/// 못 받거나 비면 Err(부르는 쪽이 기상청 AWS 로 대신하고 알린다)
pub fn sigun_avg(st: NaiveDateTime, en: NaiveDateTime) -> Result<HashMap<String, f64>, String> {
    if !reachable() {
        return Err(not_reachable());
    }
    tauri::async_runtime::block_on(async {
        let mut c = Client::new()?;
        sigun_avg_with(&mut c, st, en).await
    })
}

async fn sigun_avg_with(
    c: &mut Client,
    st: NaiveDateTime,
    en: NaiveDateTime,
) -> Result<HashMap<String, f64>, String> {
    let m = parse_list3(&list3_with(c, st, en).await?).avg;
    if m.is_empty() {
        Err("스방 평균강수량이 비어 왔다".into())
    } else {
        Ok(m)
    }
}

/// dt096 하루치(toTime=23 — times00=00시 … times23=23시). 로그인 없이도 열려 있다(2026-12-14 행망 실측)
async fn dt096_with(
    c: &mut Client,
    day: chrono::NaiveDate,
) -> Result<Vec<serde_json::Value>, String> {
    c.get(
        "/dt096/list",
        &[
            ("orgCode", String::new()),
            ("rtuMbdy", "total".into()),
            ("toDate", day.format("%Y%m%d").to_string()),
            ("toTime", "23".into()),
        ],
    )
    .await
}

async fn rain_points_with(
    c: &mut Client,
    st: NaiveDateTime,
    en: NaiveDateTime,
) -> Result<Vec<crate::rain265::Point>, String> {
    let mut raw = vec![];
    for d in crate::rain265::days(st, en) {
        let rows = dt096_with(c, d).await?;
        if rows.is_empty() {
            return Err(format!(
                "스방 시간강우량(dt096)이 {} 치를 비워 보냈다",
                d.format("%m.%d.")
            ));
        }
        raw.push((d, rows));
    }
    Ok(crate::rain265::points(&raw, st, en))
}

/// 스방 265개소 지점별 기간 강우 — 많이 온 차례(`bangjae.방재시스템.시간강우`). 못 받으면 Err
pub fn rain_points(
    st: NaiveDateTime,
    en: NaiveDateTime,
) -> Result<Vec<crate::rain265::Point>, String> {
    if !reachable() {
        return Err(not_reachable());
    }
    tauri::async_runtime::block_on(async {
        let mut c = Client::new()?;
        rain_points_with(&mut c, st, en).await
    })
}

#[cfg(test)]
mod tests {
    /// 가짜 스방 — dt096 을 기간의 날마다 한 번(toTime=23) · 녹화 응답으로 지점 합
    #[test]
    fn dt096_days_request() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let seen2 = seen.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut b = [0u8; 4096];
                let n = s.read(&mut b).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                seen2.lock().unwrap().push(
                    String::from_utf8_lossy(&b[..n])
                        .lines()
                        .next()
                        .unwrap_or("")
                        .to_string(),
                );
                let body = r#"[{"gubun":"시간","lnk_id":"906","org_name":"하동군","rtu_name":"화개","times00":"1.0","times05":"2.0","times23":"4.0"}]"#;
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        let at = |s: &str| chrono::NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M").unwrap();
        let p = tauri::async_runtime::block_on(async {
            let mut c = super::Client::with_base(&format!("http://127.0.0.1:{port}")).unwrap();
            c.logged = true;
            super::rain_points_with(&mut c, at("202612130000"), at("202612140600"))
                .await
                .unwrap()
        });
        // 13일 00 · 05 · 23 + 14일 00 · 05 = 10.0
        assert_eq!(
            (p[0].name.as_str(), p[0].sum, p[0].kma),
            ("화개", 10.0, true)
        );
        let seen = seen.lock().unwrap();
        assert_eq!(
            *seen,
            [
                "GET /dt096/list?orgCode=&rtuMbdy=total&toDate=20261213&toTime=23 HTTP/1.1",
                "GET /dt096/list?orgCode=&rtuMbdy=total&toDate=20261214&toTime=23 HTTP/1.1"
            ]
        );
    }

    /// 시스템 프록시가 잡혀 있어도(행망) 스방은 직접 붙는다 · JSON 이 아니면 상태와 본문 앞부분을 알려 준다
    #[test]
    fn direct_and_detail() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let mut i = 0;
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut b = [0u8; 4096];
                // 같이 도는 시험의 닿음 확인(reachable — BANGJAE_URL 로 TCP 만 붙고 끊는다)은 요청이 없다 — 세지 않는다
                if s.read(&mut b).unwrap_or(0) == 0 {
                    continue;
                }
                i += 1;
                let body = if i == 1 {
                    r#"[{"org_name":"창원시","nowtmpt_val":"3.2"}]"#
                } else {
                    "<html>차단된 페이지</html>"
                };
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        unsafe {
            std::env::set_var("HTTP_PROXY", "http://127.0.0.1:1");
            std::env::set_var("http_proxy", "http://127.0.0.1:1");
            std::env::set_var("BANGJAE_URL", format!("http://127.0.0.1:{port}"));
        }
        tauri::async_runtime::block_on(async {
            let mut c = super::Client::new().unwrap();
            c.logged = true; // 로그인은 건너뜀
            let v = c.get("/dt091/list1", &[]).await.unwrap();
            assert_eq!(v[0]["nowtmpt_val"], "3.2");
            let e = c.get("/dt091/list1", &[]).await.unwrap_err();
            assert!(e.contains("HTTP 200") && e.contains("차단된 페이지"), "{e}");
        });
    }

    fn list3(rows: &[(&str, &str, f64, f64)]) -> Vec<serde_json::Value> {
        rows.iter()
            .map(|(s, n, v, t)| serde_json::json!({"org_name": s, "rtu_name": n, "rtu_rain_val": v.to_string(), "totalsum": t.to_string(), "rtu_area": if n.is_empty() { String::new() } else { format!("{n}({v})") }}))
            .collect()
    }

    /// tests/test_rain_report_basis.py 강우강풍보고 와 같은 줄 · 같은 답(2026-10-30 06시 실측 화면 규칙)
    #[test]
    fn list3_screen_rule_top3() {
        let rows = [
            ("창원시", "중리", 0.5, 0.1),
            ("남해군", "남해", 0.6, 0.3),
            ("산청군", "지리산", 4.5, 0.8),
            ("함양군", "평정", 5.5, 3.5),
            ("거창군", "북상", 4.5, 1.7),
            ("합천군", "김봉", 2.5, 1.1),
            ("사천시", "", 0.0, 0.0),
        ];
        let r = super::parse_list3(&list3(&rows));
        let t = |s: &str, n: &str, v: f64| (s.to_string(), n.to_string(), v);
        assert_eq!(
            r.top,
            vec![
                t("함양군", "평정", 5.5),
                t("산청군", "지리산", 4.5),
                t("거창군", "북상", 4.5)
            ]
        ); // 동점은 목록 차례
        assert_eq!(r.avg["함양군"], 3.5);
        assert_eq!(r.avg["사천시"], 0.0);
        assert_eq!(r.per_sigun.len(), 6); // 이름 없는 사천은 시군다우에 없다
        let r = super::parse_list3(&list3(&[
            ("창원시", "중리", 0.5, 0.1),
            ("사천시", "", 0.0, 0.0),
            ("진주시", "x", 0.0, 0.0),
        ]));
        assert_eq!(r.top, vec![t("창원시", "중리", 0.5)]); // 비 온 곳이 적으면 적게
        // 음수 기간누적(누적계 보정)은 0 · 수가 아닌 값 · 시군 이름 없는 줄은 건너뜀
        let r = super::parse_list3(&[
            serde_json::json!({"org_name": " 김해시 ", "totalsum": "-0.5", "rtu_name": "a", "rtu_rain_val": "x"}),
            serde_json::json!({"org_name": "", "totalsum": "9"}),
        ]);
        assert_eq!(
            (r.avg.len(), r.avg["김해시"], r.per_sigun.len()),
            (1, 0.0, 0)
        );
    }

    /// 가짜 스방 — 요청 인자(시작은 날짜만 · toTime 두 자리)와 비어 온 응답을 실패로 보는지
    #[test]
    fn list3_request_and_empty() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let seen2 = seen.clone();
        std::thread::spawn(move || {
            for (i, s) in l.incoming().enumerate() {
                let mut s = s.unwrap();
                let mut b = [0u8; 4096];
                let n = s.read(&mut b).unwrap_or(0);
                seen2.lock().unwrap().push(
                    String::from_utf8_lossy(&b[..n])
                        .lines()
                        .next()
                        .unwrap_or("")
                        .to_string(),
                );
                let body = if i == 0 {
                    r#"[{"org_name":"함양군","rtu_name":"평정","rtu_rain_val":"5.5","totalsum":"3.5"}]"#
                } else {
                    "[]"
                };
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        let at = |s: &str| chrono::NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M").unwrap();
        tauri::async_runtime::block_on(async {
            let mut c = super::Client::with_base(&format!("http://127.0.0.1:{port}")).unwrap();
            c.logged = true; // 로그인은 건너뜀(빈 배열이면 로그인하고 한 번 더 — 이미 했다고 친다)
            let r = super::rain_report_with(&mut c, at("202610290600"), at("202610300600"))
                .await
                .unwrap();
            assert_eq!(r.top, vec![("함양군".to_string(), "평정".to_string(), 5.5)]);
            let e = super::rain_report_with(&mut c, at("202610290000"), at("202610300700"))
                .await
                .unwrap_err();
            assert!(e.contains("비어 왔다"), "{e}");
            assert!(
                super::sigun_avg_with(&mut c, at("202610290000"), at("202610300700"))
                    .await
                    .is_err()
            );
        });
        let seen = seen.lock().unwrap();
        assert_eq!(
            seen[0],
            "GET /dt090/list3?frDate=20261029&toDate=20261030&toTime=06 HTTP/1.1"
        );
        assert_eq!(
            seen[1],
            "GET /dt090/list3?frDate=20261029&toDate=20261030&toTime=07 HTTP/1.1"
        );
    }
}

#[cfg(test)]
mod list2_tests {
    #[test]
    fn 강풍_목록은_시군_풍속만_읽는다() {
        let raw: Vec<serde_json::Value> = serde_json::from_str(
            r#"[{"org_name":"창원시","winds_val":"12.3","tm":"2026-12-12 05:10:00","lnk_id":"1_2","alin_seq_ord":"1"},
                {"org_name":"거창군","winds_val":4.5},
                {"org_name":"고성군","winds_val":"-"},
                {"winds_val":"9.9"}]"#,
        )
        .unwrap();
        let m = super::parse_list2(&raw);
        assert_eq!(m.len(), 2);
        assert_eq!(m["창원시"], 12.3);
        assert_eq!(m["거창군"], 4.5);
        assert_eq!(jaenan_core::rain::find(&m, "거창"), Some(4.5));
    }
}
