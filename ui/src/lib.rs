//! 화면(`webui/static` — app.js)이 부르는 것 가운데 **PC 앱과 보고서 서버가 같이 쓰는 몫**.
//!
//! 화면은 하나다. PC 앱은 Tauri 로(`app/src/shim.js` → `invoke('api')` → `app/src/api.rs`),
//! 웹은 보고서 서버로(`webui/static/web.js` → `POST /api/ui/{이름}` → `server/src/ui.rs`) 같은 이름 · 같은 답 꼴을 부른다.
//! 두 입구가 같은 답을 내도록 카드 · 작업 이름 · 기억한 옵션 · 특보 목록 · 옵션 미리 채우기는 여기 한 벌만 둔다.
//! 창 · 파일 열기 · 폴더 고르기처럼 자리마다 다른 것은 각 입구에 남는다.

pub mod cards;

use jaenan_core::Ctx;
use serde_json::{Value, json};

/// '[단계] 특보 이력 12.3초 · 강수 표 40.1초' — 1초 못 되는 단계는 뺀다. 단계가 없으면 None
pub fn step_line(v: &[(String, std::time::Instant)], end: std::time::Instant) -> Option<String> {
    let parts: Vec<String> = v
        .iter()
        .enumerate()
        .filter_map(|(i, (n, t))| {
            let d = v.get(i + 1).map_or(end, |x| x.1).duration_since(*t);
            (d.as_secs_f64() >= 1.0).then(|| format!("{n} {:.1}초", d.as_secs_f64()))
        })
        .collect();
    (!v.is_empty()).then(|| {
        format!(
            "[단계] {}",
            if parts.is_empty() {
                "모두 1초 안".into()
            } else {
                parts.join(" · ")
            }
        )
    })
}

/// 특보 자료 주소(기상청 API허브 — 키는 받는 쪽이 붙인다)
pub fn alerts_url(tm: &str) -> String {
    format!(
        "{}/api/typ01/url/wrn_now_data.php?fe=f&tm={tm}&disp=0&help=0&authKey=",
        jaenan_core::kma::HOST
    )
}

/// 오른쪽 칸 경남 특보 목록 — 화면 `alerts(tm)` 의 답 {ok, items} · 못 받으면 {ok: false, items: [], err}.
/// `fetch` 는 주소 → 글(PC: 기상 서버 중계 · 기상청 직접, 서버: 서버 받는 길). 읽기는 `jaenan_core::alerts`
pub async fn alerts<F, Fut>(tm: &str, fetch: F) -> Value
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = Result<String, String>>,
{
    use jaenan_core::alerts::{data_lines, items, pending, restore};
    let tm: String = tm.chars().filter(|c| c.is_ascii_digit()).take(12).collect();
    let text = match fetch(alerts_url(&tm)).await {
        Ok(t) => t,
        Err(e) => {
            return json!({"ok": false, "items": [], "err": e.chars().take(120).collect::<String>()});
        }
    };
    let mut lines = data_lines(&text);
    let base = if tm.is_empty() {
        chrono::Local::now().format("%Y%m%d%H%M").to_string()
    } else {
        tm.clone()
    };
    for (before, keys) in pending(&lines, &base) {
        if let Ok(t) = fetch(alerts_url(&before)).await {
            let add = restore(&data_lines(&t), &keys, &base);
            lines.extend(add);
        }
    }
    json!({"ok": true, "items": items(&lines)})
}

/// 옵션 창 미리 채우기 — {title, start, end}(YYYYMMDDHHMM). 보고서와 같은 제목 함수(`jaenan_reports::defaults`).
/// `o` = {kinds, typ, start, end}. `ctx` 는 부르는 쪽이 자기 받는 길로 만든다(기준 시각 = 화면의 기준)
pub fn defaults(ctx: &mut Ctx, job: &str, o: &Value) -> Value {
    let dt = |k: &str| {
        o.get(k)
            .and_then(|v| v.as_str())
            .filter(|v| v.len() >= 12)
            .and_then(|v| chrono::NaiveDateTime::parse_from_str(&v[..12], "%Y%m%d%H%M").ok())
    };
    let typ = o.get("typ").and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
    });
    let d = jaenan_reports::defaults::defaults(
        ctx,
        job,
        &list(o, "kinds"),
        typ.map(|v| v as u32),
        dt("start"),
        dt("end"),
    );
    let t = |x: Option<chrono::NaiveDateTime>| x.map(|v| v.format("%Y%m%d%H%M").to_string());
    json!({"title": d.title, "start": t(d.start), "end": t(d.end)})
}

/// 'a,b' 글 또는 배열 → 목록
pub fn list(a: &Value, k: &str) -> Vec<String> {
    match a.get(k) {
        Some(Value::Array(v)) => v
            .iter()
            .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(t)) => t
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        _ => vec![],
    }
}

/// 서버 출력 이름(`YYYYMMDD_HHMMSS_[k_]<작업>_<원래 이름>`) → 원래 이름(파이썬 판 output/ 과 같은 이름)
pub fn local_name(server_name: &str, job: &str) -> String {
    let re = regex::Regex::new(&format!(
        r"^\d{{8}}_\d{{6}}_(?:\d+_)?{}_",
        regex::escape(job)
    ))
    .unwrap();
    let n = re.replace(server_name, "").to_string();
    if n.is_empty() {
        format!("{job}.bin")
    } else {
        n
    }
}

/// 기준 일시 글 → 숫자 12자리(비면 지금)
pub fn tm12(dt: &str) -> String {
    let d: String = dt.chars().filter(|c| c.is_ascii_digit()).take(12).collect();
    if d.is_empty() {
        chrono::Local::now().format("%Y%m%d%H%M").to_string()
    } else {
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 단계 한 줄 — 다음 단계(마지막은 끝)까지가 그 단계 시간, 1초 못 되는 것은 뺀다
    #[test]
    fn step_line_times() {
        use std::time::{Duration, Instant};
        let t = Instant::now();
        let v = vec![
            ("준비".to_string(), t),
            ("특보 이력".to_string(), t + Duration::from_millis(300)),
            ("강수 표".to_string(), t + Duration::from_millis(12_600)),
        ];
        assert_eq!(
            step_line(&v, t + Duration::from_millis(52_700)).unwrap(),
            "[단계] 특보 이력 12.3초 · 강수 표 40.1초"
        );
        assert!(step_line(&[], t).is_none());
    }

    #[test]
    fn lists() {
        assert_eq!(list(&json!({"k": "a, b,"}), "k"), ["a", "b"]);
        assert_eq!(list(&json!({"k": ["x", " "]}), "k"), ["x"]);
        assert_eq!(tm12("2026-12-09T13:05"), "202612091305");
    }
}
