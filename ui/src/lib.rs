//! 화면(`webui/static` — app.js)이 부르는 것 가운데 **PC 앱과 보고서 서버가 같이 쓰는 몫**.
//!
//! 화면은 하나다. PC 앱은 Tauri 로(`app/src/shim.js` → `invoke('api')` → `app/src/api.rs`),
//! 웹은 보고서 서버로(`webui/static/web.js` → `POST /api/ui/{이름}` → `server/src/ui.rs`) 같은 이름 · 같은 답 꼴을 부른다.
//! 두 입구가 같은 답을 내도록 카드 · 작업 이름 · 기억한 옵션 · 특보 목록 · 옵션 미리 채우기는 여기 한 벌만 둔다.
//! 창 · 파일 열기 · 폴더 고르기처럼 자리마다 다른 것은 각 입구에 남는다.

pub mod cards;
pub mod opts;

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

/// 통째로 못 받은 자료 이름 — `warn` = [{label, fail, total}]. 완료 알림이 이 이름을 띄운다.
/// 일부만 못 받은 것은 넣지 않는다 — 기상청은 날마다 한둘씩 늦어, 그것까지 알리면 아무도 안 보게 된다([자료 기준] 빨간 점으로만)
pub fn lost(warn: &Value) -> Vec<String> {
    // 받는 쪽이 이름을 모르는 주소는 파일 이름으로 온다(`jaenan_core::source::item`)
    const NAMES: [(&str, &str); 7] = [
        ("river", "하천 수위"),
        ("wrn_met_data", "특보 이력"),
        ("wrn_reg", "특보 구역"),
        ("kma_snow", "적설"),
        ("rdr", "레이더"),
        ("sat_file", "위성영상"),
        ("list.do", "날씨해설"),
    ];
    warn.as_array()
        .into_iter()
        .flatten()
        .filter(|w| w["fail"].as_u64().is_some_and(|f| f > 0) && w["fail"] == w["total"])
        .filter_map(|w| w["label"].as_str())
        .map(|l| {
            NAMES
                .iter()
                .find(|(k, _)| l.contains(k))
                .map_or(l, |(_, n)| n)
                .to_string()
        })
        .collect()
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
        // 표가 아닌 답(점검 안내)은 못 받은 것 — '발효 중인 특보 없음' 으로 보이지 않게
        Ok(t) if !jaenan_core::kma::is_sheet(&t) => {
            return json!({"ok": false, "items": [], "err": "기상청 특보 답이 표가 아닙니다"});
        }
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
    if job == "nature" {
        // 호우 대처상황 보고 — 보고서와 같은 기간(nature::period) · 같은 제목 함수. 이름 · 꼬리는 옵션 판(nature_kind · nature_tail)이 넘긴다
        let txt = |k: &str| {
            o.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let kind = Some(txt("kind"))
            .filter(|k| !k.is_empty())
            .unwrap_or_else(|| "호우".into());
        let t = |x: chrono::NaiveDateTime| x.format("%Y%m%d%H%M").to_string();
        return match jaenan_reports::nature::period(ctx, dt("start"), dt("end")) {
            Ok((s, e)) => {
                json!({"title": jaenan_reports::nature::title_text(s, e, &kind, &txt("tail")), "start": t(s), "end": t(e)})
            }
            Err(_) => json!({}),
        };
    }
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

/// 하천 주요지점별 수위 — 보고서 표와 같은 지점 · 값(`nature::river_rows`)을 화면 표로.
/// `url` = 지도 서버 /api/river(받는 길은 부르는 쪽 ctx 것). 없으면 못 받음
pub fn river(ctx: &mut Ctx, url: Option<&str>) -> Value {
    let Some(u) = url else {
        return json!({"ok": false, "err": "하천 수위를 받을 지도 서버가 없습니다"});
    };
    match jaenan_reports::nature::river_rows(ctx, u) {
        Some(rows) => json!({
            "ok": true,
            "at": ctx.now.format("%m.%d. %H:%M").to_string(),
            "rows": rows.iter().map(|r| json!({
                "name": r.name, "v": r.v, "st": r.st, "t": r.t, "late": r.late, "thr": r.thr,
            })).collect::<Vec<_>>(),
        }),
        None => json!({"ok": false, "err": "수위를 못 받았습니다"}),
    }
}

/// [범위] 그림 종류 — 파일 이름(견본 그림)으로도 쓰니 짧은 영문 · 숫자 · _ 만
pub fn pic_kind_ok(k: &str) -> bool {
    !k.is_empty() && k.len() <= 16 && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// [범위] 저장 인자 → 0~1 네모(배열 넷이 아니면 None = 지우기 · 그림 전체)
pub fn pic_box_arg(v: &Value) -> Option<[f64; 4]> {
    let a: Vec<f64> = v.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
    (a.len() == 4).then(|| [a[0], a[1], a[2], a[3]].map(|x| x.clamp(0.0, 1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 범위 — 종류 이름은 파일 이름으로 써도 되는 것만, 네모는 넷일 때만
    #[test]
    fn pic_box_args() {
        assert!(pic_kind_ok("dist3h") && pic_kind_ok("n_radar"));
        assert!(!pic_kind_ok("../x") && !pic_kind_ok("") && !pic_kind_ok("a/b"));
        assert_eq!(
            pic_box_arg(&json!([0.1, 0.2, 1.5, 0.9])),
            Some([0.1, 0.2, 1.0, 0.9])
        );
        assert_eq!(pic_box_arg(&json!(null)), None);
        assert_eq!(pic_box_arg(&json!([0.1, 0.2])), None);
    }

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

    /// 완료 알림 — 통째로 못 받은 것만, 정상이면 아무것도
    #[test]
    fn 통째로_못_받은_것만_이름을_댄다() {
        let w = json!([
            {"label": "통보문", "fail": 2, "total": 2, "why": "HTTP 502"},
            {"label": "기상특보", "fail": 1, "total": 207, "why": "HTTP 504"},
            {"label": "wrn_met_data.php", "fail": 1, "total": 1, "why": "HTTP 502"},
        ]);
        assert_eq!(lost(&w), ["통보문", "특보 이력"]);
        assert!(lost(&json!([])).is_empty());
        assert!(lost(&Value::Null).is_empty());
    }

    /// 점검 안내 같은 답을 '특보 없음' 으로 보이지 않는다 — 특보 없는 날의 표(머리만)는 그대로 빈 목록
    #[test]
    fn 표가_아닌_특보_답은_못_받은_것() {
        let ask = |body: &'static str| {
            let mut f = std::pin::pin!(alerts("", |_| std::future::ready(Ok(body.to_string()))));
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            match f.as_mut().poll(&mut cx) {
                std::task::Poll::Ready(v) => v,
                std::task::Poll::Pending => panic!("기다릴 것이 없다"),
            }
        };
        let bad = ask("<html>서비스 점검 중입니다</html>");
        assert_eq!((&bad["ok"], &bad["items"]), (&json!(false), &json!([])));
        assert_eq!(
            ask("#START7777\n# REG_UP, REG_UP_KO\n#7777END\n"),
            json!({"ok": true, "items": []})
        );
    }

    #[test]
    fn lists() {
        assert_eq!(list(&json!({"k": "a, b,"}), "k"), ["a", "b"]);
        assert_eq!(list(&json!({"k": ["x", " "]}), "k"), ["x"]);
        assert_eq!(tm12("2026-12-09T13:05"), "202612091305");
    }
}
