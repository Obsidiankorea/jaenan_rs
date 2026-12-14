//! 일일상황보고 원자료(1쪽 경남소방 · 2쪽 행안부 일일상황 한글 파일) — 이 PC 에서 찾고, 없으면 홈페이지에서 받는다.
//! 두 곳 다 그날 06시 조금 넘어 올라온다(보고서는 07시). 받기는 홈페이지 직접 → 안 되면 보고서 서버 중계
//! (`/api/daily-src/{fire|mois}/{yyyymmdd}` — 행망 PC 는 홈페이지에 못 닿아도 보고서 서버에는 닿는다).
//! 받은 파일은 `받은자료/` 에 두고 다음에는 그것을 쓴다.

use crate::{home, server};
use chrono::NaiveDate;
use jaenan_reports::web::{self, Src};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 받은 파일을 두는 곳
pub fn dir() -> PathBuf {
    home::root().join("받은자료")
}

/// 찾는 폴더 — 지난번 고른 파일 폴더 · 받은자료 · 내려받기 · 바탕화면 · 문서
pub fn dirs(last: Option<&str>, extra: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    if let Some(d) = last
        .filter(|f| !f.trim().is_empty())
        .and_then(|f| Path::new(f).parent().map(PathBuf::from))
    {
        v.push(d);
    }
    v.push(dir());
    if extra.is_empty() {
        if let Some(h) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            let h = PathBuf::from(h);
            v.extend(["Downloads", "Desktop", "Documents"].map(|n| h.join(n)));
        }
    } else {
        v.extend(extra);
    }
    v
}

/// 이 PC 에서 그날 파일 찾기
pub fn find(src: Src, dirs: &[PathBuf], day: NaiveDate) -> Option<PathBuf> {
    match src {
        Src::Fire => jaenan_reports::fire::find(dirs, day),
        Src::Mois => jaenan_reports::mois::find(dirs, &day.format("%y%m%d").to_string()),
    }
}

async fn direct(u: String) -> Result<Vec<u8>, String> {
    // 행안부 첨부는 Content-Disposition 이름이 깨진 글자(0x04 등)라 hyper 가 답을 버린다 — 틀린 머리는 건너뛰게(이름은 글에서 읽는다)
    let c = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .http1_ignore_invalid_headers_in_responses(true)
        .build()
        .map_err(|_| "연결을 못 만듦".to_string())?;
    let r = c
        .get(&u)
        .header(reqwest::header::USER_AGENT, "Mozilla/5.0")
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| "홈페이지에 닿지 않음".to_string())?;
    if !r.status().is_success() {
        return Err(format!("홈페이지 답 {}", r.status().as_u16()));
    }
    r.bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|_| "홈페이지 답을 못 읽음".into())
}

async fn relay(src: Src, day: NaiveDate) -> Result<(String, Vec<u8>), String> {
    let t = home::key("WEATHER_SERVER_TOKEN");
    let mut rb = server::client(120).get(format!(
        "{}/api/daily-src/{}/{}",
        home::server_url(),
        src.key(),
        day.format("%Y%m%d")
    ));
    if !t.is_empty() {
        rb = rb.bearer_auth(t);
    }
    let r = rb
        .send()
        .await
        .map_err(|_| "보고서 서버에 닿지 않음".to_string())?;
    let st = r.status().as_u16();
    let name = r
        .headers()
        .get("x-name")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| reqwest::Url::parse(&format!("x:?n={v}")).ok())
        .and_then(|u| u.query_pairs().next().map(|(_, n)| n.to_string()))
        .unwrap_or_default();
    let b = r
        .bytes()
        .await
        .map_err(|_| "서버 답을 못 읽음".to_string())?;
    if st != 200 {
        let e = serde_json::from_slice::<serde_json::Value>(&b)
            .ok()
            .and_then(|v| v.get("error").and_then(|x| x.as_str()).map(String::from))
            .unwrap_or_else(|| format!("서버 답 {st}"));
        return Err(e);
    }
    let name = if name.is_empty() {
        format!("{}_{}.hwpx", src.name(), day.format("%Y%m%d"))
    } else {
        web::safe_name(&name)
    };
    Ok((name, b.to_vec()))
}

/// 홈페이지에서 받아 `받은자료/` 에 둔다 → 그 파일. 직접이 안 되면 보고서 서버로
pub async fn download(src: Src, day: NaiveDate) -> Result<PathBuf, String> {
    let (name, b) = match web::fetch(src, day, direct).await {
        Ok(x) => x,
        // 글이 아직 없다는 답은 서버에 물어도 같다
        Err(e) if e.contains("아직 없습니다") => return Err(e),
        Err(e1) => relay(src, day)
            .await
            .map_err(|e2| format!("{e1} · 보고서 서버로도 안 됨 — {e2}"))?,
    };
    let d = dir();
    std::fs::create_dir_all(&d).map_err(|e| format!("받은자료 폴더를 못 만듦: {e}"))?;
    let f = d.join(&name);
    std::fs::write(&f, &b).map_err(|e| format!("{name} 저장 못 함: {e}"))?;
    Ok(f)
}

/// 찾고, 없으면 받기(막히는 판 — 보고서 만드는 일꾼 스레드에서)
pub fn find_or_get(
    src: Src,
    last: Option<&str>,
    day: NaiveDate,
    log: &mut Vec<String>,
) -> Option<PathBuf> {
    if let Some(f) = find(src, &dirs(last, vec![]), day) {
        return Some(f);
    }
    if crate::sample::active() {
        return None; // 샘플 재생 · 시험 — 홈페이지에 묻지 않는다
    }
    // 못 받은 것은 1분 기억 — 실시간 미리보기가 옵션을 고칠 때마다 게시판을 다시 긁지 않게(06시 전 · 막힘)
    static MISS: std::sync::Mutex<Vec<(&'static str, NaiveDate, std::time::Instant, String)>> =
        std::sync::Mutex::new(Vec::new());
    {
        let mut m = MISS.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|x| x.2.elapsed().as_secs() < 60);
        if let Some(x) = m.iter().find(|x| x.0 == src.key() && x.1 == day) {
            log.push(format!(
                "⚠️ [{}] 그날 파일을 받지 못했습니다 — {} (1분 안에 다시 묻지 않음)",
                src.name(),
                x.3
            ));
            return None;
        }
    }
    let r = tauri::async_runtime::block_on(download(src, day));
    if let Err(e) = &r {
        MISS.lock().unwrap_or_else(|e| e.into_inner()).push((
            src.key(),
            day,
            std::time::Instant::now(),
            e.clone(),
        ));
    }
    match r {
        Ok(f) => {
            log.push(format!(
                "[{}] 홈페이지에서 받음 — {}",
                src.name(),
                f.file_name()
                    .map(|n| n.to_string_lossy())
                    .unwrap_or_default()
            ));
            Some(f)
        }
        Err(e) => {
            log.push(format!(
                "⚠️ [{}] 그날 파일을 받지 못했습니다 — {e}",
                src.name()
            ));
            None
        }
    }
}
