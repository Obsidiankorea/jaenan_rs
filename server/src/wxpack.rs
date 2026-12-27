//! 일일상황보고 예보 미리 받기 — 매일 05:20(`WX_PREFETCH`)에 그날 06시 기준 단기 · 중기예보 · 기상개황(통보문)을 받아
//! `config/daily_src/<yyyymmdd>/wx.json` 에 `{주소: base64}` 로 둔다. PC 앱이 `GET /api/daily-wx/{yyyymmdd}` 로 받아
//! 그 주소는 기상청을 다시 부르지 않는다(app `kma::JobFetch::preload`). 05시 발표가 아직이면 10분마다 다시(06:30 까지) —
//! 단기예보와 통보문 둘 다 본다(통보문만 늦은 날이 있다, 2026-12-16). 통보문이 끝내 옛것이면 그 주소만 빼고 주어 PC 가 따로 받는다.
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

/// 05시(또는 더 늦은) 발표인가 — 발표 시각 'YYYYMMDDHHMM'
fn fresh(issue: &str, day: NaiveDate) -> bool {
    issue
        .get(..10)
        .is_some_and(|i| i >= format!("{}05", day.format("%Y%m%d")).as_str())
}

/// 단기예보가 05시 뒤 발표인가
fn short_ok(v: &Value, day: NaiveDate) -> bool {
    fresh(v["issue"].as_str().unwrap_or(""), day)
}
/// 통보문이 05시 뒤 발표인가(발표를 적지 않던 옛 파일은 모르는 것 — 아니라고 본다)
fn notice_ok(v: &Value, day: NaiveDate) -> bool {
    fresh(v["notice"].as_str().unwrap_or(""), day)
}
/// 둘 다 새것 — 그날은 다시 받지 않는다
fn done(v: &Value, day: NaiveDate) -> bool {
    short_ok(v, day) && notice_ok(v, day)
}

/// 새벽에 다시 받기를 멈추는 때
fn until(day: NaiveDate) -> NaiveDateTime {
    day.and_hms_opt(6, 30, 0).expect("06:30")
}

/// PC 가 물었을 때 있는 파일로 답할까 — 다 됐거나, 단기예보는 새것인데 통보문만 늦은 채로 방금(10분 안) 받았거나 06:30 이 지났을 때.
/// 아니면 지금 다시 받는다(물을 때마다 기상청을 부르지 않게 10분 사이를 둔다)
fn enough(v: &Value, age: Option<Duration>, now: NaiveDateTime, day: NaiveDate) -> bool {
    done(v, day)
        || (short_ok(v, day)
            && (now >= until(day) || age.is_some_and(|a| a < Duration::from_secs(600))))
}

/// PC 에 주는 답 — 통보문이 아직 옛것이면 그 주소를 뺀다. 빼지 않으면 PC 가 옛 통보문을 하루 종일 쓴다(빠진 주소는 PC 가 직접 묻는다)
fn answer(mut v: Value, day: NaiveDate) -> Value {
    if !notice_ok(&v, day)
        && let Some(u) = v["urls"].as_object_mut()
    {
        u.retain(|k, _| !k.contains("VilageFcstMsgService"));
    }
    v
}

/// 통보문 때문에 다시 받은 때 — 앞서 받아 둔 05시 단기예보를 잃지 않게, 받아 둔 것 위에 새로 받은 것만 덮는다
fn keep_old(
    old: Option<Value>,
    issue: String,
    new: Map<String, Value>,
    day: NaiveDate,
) -> (String, Map<String, Value>) {
    let Some(old) = old.filter(|v| short_ok(v, day)) else {
        return (issue, new);
    };
    let mut urls = old["urls"].as_object().cloned().unwrap_or_default();
    urls.extend(new);
    let had = old["issue"].as_str().unwrap_or("").to_string();
    (if fresh(&issue, day) { issue } else { had }, urls)
}

/// 받아서 파일로 — 막는 일이라 spawn_blocking 안에서. → (단기예보, 통보문) 발표 시각
fn gather(app: &App, day: NaiveDate) -> Result<(String, String), String> {
    let p = Arc::new(Mutex::new(Progress::new("예보 미리 받기")));
    let mut f = JobFetch::new(app.net.clone(), p);
    let mut ctx = jaenan_core::Ctx {
        tm: format!("{}0600", day.format("%Y%m%d")),
        now: Local::now().naive_local(),
        kind: jaenan_core::Kind::Daily,
        fetch: &mut f,
    };
    let mut v = jaenan_core::Values::new();
    let notice = jaenan_core::notice::fill(&mut ctx, &mut v).issue;
    let issue = jaenan_core::short::run(&mut ctx).issue;
    jaenan_core::mid::run(&mut ctx);
    drop(ctx);
    let _ = jaenan_core::temps::take_notes(); // 보고서 작업이 아니라 알림은 버린다(PC 가 채울 때 다시 난다)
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
    let (issue, urls) = keep_old(load(&app.conf.config, day), issue, urls, day);
    let out = json!({"day": day.format("%Y%m%d").to_string(), "at": Local::now().format("%H:%M").to_string(), "issue": issue, "notice": notice, "urls": urls});
    let file = path(&app.conf.config, day);
    std::fs::create_dir_all(file.parent().expect("폴더")).map_err(|e| e.to_string())?;
    let tmp = file.with_extension("part");
    std::fs::write(&tmp, out.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &file).map_err(|e| e.to_string())?;
    Ok((issue, notice))
}

/// 받아 둔 것(05시 발표가 든 것만 '다 됨')
pub fn load(config: &Path, day: NaiveDate) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path(config, day)).ok()?).ok()
}

/// `GET /api/daily-wx/{day}` 몸 — 받아 둔 것, 없거나 05시 발표가 아니면 지금 받아서(05:10 뒤 · 그날 · 그 전날만)
pub async fn get(app: Arc<App>, day: NaiveDate) -> Result<Value, String> {
    let now = Local::now().naive_local();
    let age = std::fs::metadata(path(&app.conf.config, day))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok());
    if let Some(v) = load(&app.conf.config, day)
        && enough(&v, age, now, day)
    {
        return Ok(answer(v, day));
    }
    if now < day.and_hms_opt(5, 10, 0).expect("05:10") {
        return Err("아직 05시 예보가 나오지 않았습니다".into());
    }
    let a = app.clone();
    let made = tokio::task::spawn_blocking(move || gather(&a, day))
        .await
        .map_err(|e| e.to_string())?;
    match (load(&app.conf.config, day), made) {
        // 다시 받기에 실패해도 받아 둔 05시 단기예보는 준다
        (Some(v), made) if made.is_ok() || short_ok(&v, day) => Ok(answer(v, day)),
        (_, Err(e)) => Err(e),
        _ => Err("받은 것을 못 읽음".into()),
    }
}

/// 하루 한 번 — 05:20 에 받고, 05시 발표가 아직이면 10분 뒤 다시(06:30 까지)
pub async fn run(app: Arc<App>) {
    loop {
        let now = Local::now().naive_local();
        let day = now.date();
        let start = at(day);
        if now >= until(day) || load(&app.conf.config, day).is_some_and(|v| done(&v, day)) {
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
            Ok(Ok((issue, notice))) => tracing::info!(
                "[예보 미리 받기] {} 단기 {issue} · 통보문 {notice} 발표",
                day.format("%m.%d.")
            ),
            Ok(Err(e)) => tracing::warn!("[예보 미리 받기] 못 받음 — {e}"),
            Err(e) => tracing::warn!("[예보 미리 받기] 멈춤 — {e}"),
        }
        if !load(&app.conf.config, day).is_some_and(|v| done(&v, day)) {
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

    /// 12-16 에 실제로 난 일 — 단기예보는 05시인데 통보문은 어제 17시. 다 된 것으로 굳히지 않고, 옛 통보문은 주지 않는다
    #[test]
    fn 통보문만_늦으면_다_된_것이_아니다() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();
        let at = |h, m| d.and_hms_opt(h, m, 0).unwrap();
        let v = |issue: &str, notice: &str| {
            json!({"issue": issue, "notice": notice, "urls": {
                "https://x/fct_afs_dl2.php?reg=": "a", "https://x/VilageFcstMsgService/getWthrSituation?stnId=159": "b"}})
        };
        let min = |n: u64| Some(Duration::from_secs(n * 60));
        let late = v("202612160500", "202612151700");
        assert!(!done(&late, d));
        assert!(
            !enough(&late, min(11), at(5, 40), d),
            "10분이 지나면 다시 받는다"
        );
        assert!(
            enough(&late, min(3), at(5, 40), d),
            "방금 받았으면 다시 부르지 않는다"
        );
        assert!(
            enough(&late, min(300), at(8, 0), d),
            "06:30 뒤에는 있는 것으로"
        );
        let a = answer(late, d);
        let urls: Vec<&String> = a["urls"].as_object().unwrap().keys().collect();
        assert_eq!(
            urls,
            ["https://x/fct_afs_dl2.php?reg="],
            "옛 통보문은 PC 가 따로"
        );

        let good = v("202612160500", "202612160500");
        assert!(done(&good, d) && enough(&good, None, at(5, 21), d));
        assert_eq!(answer(good.clone(), d), good, "다 새것이면 그대로 준다");
        // 단기예보가 옛것이면 06:30 뒤라도 지금처럼 다시 받는다
        assert!(!enough(
            &v("202612151700", "202612160500"),
            min(1),
            at(8, 0),
            d
        ));
        // 다시 받다가 단기예보를 놓쳐도 받아 둔 것은 남고, 새 통보문만 덮는다
        let (issue, urls) = keep_old(
            Some(v("202612160500", "202612151700")),
            String::new(),
            json!({"https://x/VilageFcstMsgService/getWthrSituation?stnId=159": "새것"})
                .as_object()
                .unwrap()
                .clone(),
            d,
        );
        assert_eq!(issue, "202612160500");
        assert_eq!(urls["https://x/fct_afs_dl2.php?reg="], "a");
        assert_eq!(
            urls["https://x/VilageFcstMsgService/getWthrSituation?stnId=159"],
            "새것"
        );
        // 발표를 적지 않던 옛 파일
        assert!(!done(&json!({"issue": "202612160500", "urls": {}}), d));
    }
}
