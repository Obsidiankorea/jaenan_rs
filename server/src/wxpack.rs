//! 일일상황보고 예보 미리 받기 — 매일 05:20(`WX_PREFETCH`)에 그날 06시 기준 단기 · 중기예보 · 기상개황(통보문)을 받아
//! `config/daily_src/<yyyymmdd>/wx.json` 에 `{주소: base64}` 로 둔다. PC 앱이 `GET /api/daily-wx/{yyyymmdd}` 로 받아
//! 그 주소는 기상청을 다시 부르지 않는다(app `kma::JobFetch::preload`). 05시 발표가 아직이면 10분마다 다시(06:30 까지).
//! 관측(06시 기온 · 강수량) · 특보는 넣지 않는다 — 06시 뒤에 바뀌므로 PC 가 그때 받는다(사용자 2026-12-13).

use crate::App;
use crate::fetch::{JobFetch, Progress};
use base64::Engine;
use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// 예보 주소만 — 단기(fct_afs_dl · dl2) · 중기(fct_afs_wl · wc · do) · 기상개황(VilageFcstMsgService)
pub fn want(url: &str) -> bool {
    url.contains("/fct_afs_") || url.contains("VilageFcstMsgService")
}

pub fn path(config: &Path, day: NaiveDate) -> PathBuf {
    crate::autodaily::dir(config, day).join("wx.json")
}

fn at(day: NaiveDate) -> NaiveDateTime {
    let t = std::env::var("WX_PREFETCH")
        .ok()
        .and_then(|v| NaiveTime::parse_from_str(v.trim(), "%H:%M").ok())
        .unwrap_or_else(|| NaiveTime::from_hms_opt(5, 20, 0).expect("05:20"));
    day.and_time(t)
}

/// 05시(또는 더 늦은) 발표가 들었나 — 쓴 단기예보 발표 'YYYYMMDDHHMM'
fn fresh(issue: &str, day: NaiveDate) -> bool {
    issue
        .get(..10)
        .is_some_and(|i| i >= format!("{}05", day.format("%Y%m%d")).as_str())
}

/// 받아서 파일로 — 막는 일이라 spawn_blocking 안에서. → 단기예보 발표 시각
fn gather(app: &App, day: NaiveDate) -> Result<String, String> {
    let p = Arc::new(Mutex::new(Progress::new("예보 미리 받기")));
    let mut f = JobFetch::new(app.net.clone(), p);
    let mut ctx = jaenan_core::Ctx {
        tm: format!("{}0600", day.format("%Y%m%d")),
        now: Local::now().naive_local(),
        kind: jaenan_core::Kind::Daily,
        fetch: &mut f,
    };
    let mut v = jaenan_core::Values::new();
    jaenan_core::notice::fill(&mut ctx, &mut v);
    let issue = jaenan_core::short::run(&mut ctx).issue;
    jaenan_core::mid::run(&mut ctx);
    drop(ctx);
    let urls: Map<String, Value> = f
        .memo()
        .iter()
        .filter(|(u, _)| want(u))
        .map(|(u, b)| {
            (
                u.clone(),
                json!(base64::engine::general_purpose::STANDARD.encode(b)),
            )
        })
        .collect();
    if urls.is_empty() {
        return Err("기상청 예보를 하나도 받지 못함".into());
    }
    let out = json!({"day": day.format("%Y%m%d").to_string(), "at": Local::now().format("%H:%M").to_string(), "issue": issue, "urls": urls});
    let file = path(&app.conf.config, day);
    std::fs::create_dir_all(file.parent().expect("폴더")).map_err(|e| e.to_string())?;
    let tmp = file.with_extension("part");
    std::fs::write(&tmp, out.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &file).map_err(|e| e.to_string())?;
    Ok(issue)
}

/// 받아 둔 것(05시 발표가 든 것만 '다 됨')
pub fn load(config: &Path, day: NaiveDate) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path(config, day)).ok()?).ok()
}

/// `GET /api/daily-wx/{day}` 몸 — 받아 둔 것, 없거나 05시 발표가 아니면 지금 받아서(05:10 뒤 · 그날 · 그 전날만)
pub async fn get(app: Arc<App>, day: NaiveDate) -> Result<Value, String> {
    if let Some(v) = load(&app.conf.config, day)
        && fresh(v["issue"].as_str().unwrap_or(""), day)
    {
        return Ok(v);
    }
    let now = Local::now().naive_local();
    if now < day.and_hms_opt(5, 10, 0).expect("05:10") {
        return Err("아직 05시 예보가 나오지 않았습니다".into());
    }
    let a = app.clone();
    tokio::task::spawn_blocking(move || gather(&a, day))
        .await
        .map_err(|e| e.to_string())??;
    load(&app.conf.config, day).ok_or_else(|| "받은 것을 못 읽음".into())
}

/// 하루 한 번 — 05:20 에 받고, 05시 발표가 아직이면 10분 뒤 다시(06:30 까지)
pub async fn run(app: Arc<App>) {
    loop {
        let now = Local::now().naive_local();
        let day = now.date();
        let start = at(day);
        let until = day.and_hms_opt(6, 30, 0).expect("06:30");
        let done = load(&app.conf.config, day)
            .is_some_and(|v| fresh(v["issue"].as_str().unwrap_or(""), day));
        if done || now >= until {
            let next = at(day.succ_opt().unwrap_or(day));
            tokio::time::sleep(Duration::from_secs(
                (next - now).num_seconds().max(60) as u64
            ))
            .await;
            continue;
        }
        if now < start {
            tokio::time::sleep(Duration::from_secs(
                (start - now).num_seconds().max(1) as u64
            ))
            .await;
            continue;
        }
        let a = app.clone();
        match tokio::task::spawn_blocking(move || gather(&a, day)).await {
            Ok(Ok(issue)) => tracing::info!(
                "[예보 미리 받기] {} 단기 {issue} 발표",
                day.format("%m.%d.")
            ),
            Ok(Err(e)) => tracing::warn!("[예보 미리 받기] 못 받음 — {e}"),
            Err(e) => tracing::warn!("[예보 미리 받기] 멈춤 — {e}"),
        }
        if !load(&app.conf.config, day)
            .is_some_and(|v| fresh(v["issue"].as_str().unwrap_or(""), day))
        {
            tokio::time::sleep(Duration::from_secs(600)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 예보_주소만() {
        assert!(want(
            "https://apihub-pub.kma.go.kr/api/typ01/url/fct_afs_dl2.php?reg=&tmfc1=2026121305&authKey="
        ));
        assert!(want(
            "https://apihub-pub.kma.go.kr/api/typ01/url/fct_afs_wl.php?reg=11H20000&authKey="
        ));
        assert!(want(
            "https://apihub-pub.kma.go.kr/api/typ02/openApi/VilageFcstMsgService/getWthrSituation?stnId=159&authKey="
        ));
        assert!(!want(
            "https://apihub-pub.kma.go.kr/api/typ01/url/wrn_now_data.php?authKey="
        ));
        assert!(!want(
            "https://apihub-pub.kma.go.kr/api/typ01/url/awsh.php?tm=202612130600&authKey="
        ));
    }

    #[test]
    fn 오전_다섯시_발표부터() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        assert!(fresh("202612130500", d) && fresh("2026121308", d));
        assert!(!fresh("202612130200", d) && !fresh("202612121700", d) && !fresh("", d));
    }
}
