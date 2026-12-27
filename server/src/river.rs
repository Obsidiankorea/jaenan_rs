//! `GET /api/river?names=…` — 하천 수위 표 행(파이썬 `server/river.py` 의 서버 차례).
//!
//! ① 지도 서버 `/api/river`(10분마다 받아 둔 것, X-GN-Key) ② 안 되면 홍수통제소 OpenAPI 직접(`HRFCO_KEY`). 모두 안 되면 None(502).
//! 당분간 서버 경유(`source::VIA_SERVER`) 동안은 ① 만 — 홍수통제소에 직접 묻지 않는다. 지도 서버가 정말 멈췄을 때만(`source::server_dead`) ②.
//! 행 꼴 `{name, v, st, t, late, thr}` — 마지막 값이 90분보다 오래되면 비운다. 단계는 관심 · 주의 · 경계 · 심각 수위로.

use crate::fetch::Net;
use chrono::NaiveDateTime;
use serde_json::{Value, json};
use std::time::Duration;

pub const MEETING: [&str; 10] = [
    "성하리",
    "적포교",
    "남포동",
    "삼랑진교",
    "소랑교",
    "덕오리",
    "대사교",
    "황강교",
    "일중리",
    "읍내리",
];
/// (이름, 수위, 시각 YYYYMMDDHHMM, 기준 수위 넷)
pub type Line = (String, Option<f64>, String, Vec<Option<f64>>);
const STALE_MIN: i64 = 90;
const WORD: [&str; 5] = ["정상", "관심", "주의", "경계", "심각"];

fn f(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

/// 0~4(정상~심각). 제원이 비었거나 0 이면 -1
pub fn stage(wl: Option<f64>, thr: &[Option<f64>]) -> i32 {
    let Some(wl) = wl else { return -1 };
    if !thr.iter().any(|t| t.is_some_and(|x| x != 0.0)) {
        return -1;
    }
    let mut s = 0;
    for (i, t) in thr.iter().enumerate() {
        if let Some(t) = t
            && *t != 0.0
            && wl >= *t
        {
            s = i as i32 + 1;
        }
    }
    s
}

/// [(이름, 수위, 시각, 기준 수위)] → 표 행
pub fn rows(lines: Vec<Line>, now: NaiveDateTime) -> Vec<Value> {
    lines
        .into_iter()
        .map(|(n, v, t, thr)| {
            let late = !t.is_empty() && NaiveDateTime::parse_from_str(&t, "%Y%m%d%H%M").is_ok_and(|tt| (now - tt).num_seconds() > STALE_MIN * 60);
            let v = if late { None } else { v };
            let st = usize::try_from(stage(v, &thr)).ok().and_then(|i| WORD.get(i)).copied().unwrap_or("-");
            json!({"name": n, "v": v, "st": st, "t": if t.is_empty() { Value::Null } else { Value::String(t) }, "late": late, "thr": thr})
        })
        .collect()
}

/// 지도 서버 rows(kind=wl) → 표 행. 수위가 하나도 없으면 None
pub fn from_monitor(body: &Value, names: &[String], now: NaiveDateTime) -> Option<Vec<Value>> {
    let wl: Vec<&Value> = body["rows"]
        .as_array()?
        .iter()
        .filter(|x| x["kind"] == "wl")
        .collect();
    if wl.is_empty() {
        return None;
    }
    let null = Value::Null;
    let lines = names
        .iter()
        .map(|n| {
            let x = wl
                .iter()
                .find(|x| x["name"].as_str().unwrap_or("").contains(&format!("({n})")))
                .copied()
                .unwrap_or(&null);
            let t = match &x["t"] {
                Value::Null => String::new(),
                Value::String(s) => s.clone(),
                v => v.to_string(),
            };
            (
                n.clone(),
                f(&x["v"]),
                t,
                x["thr"]
                    .as_array()
                    .map(|a| a.iter().map(f).collect())
                    .unwrap_or_default(),
            )
        })
        .collect();
    Some(rows(lines, now))
}

/// 홍수통제소 제원 · 10분 자료 → 표 행
pub fn from_hrfco(
    info: &Value,
    latest: &Value,
    names: &[String],
    now: NaiveDateTime,
) -> Vec<Value> {
    let list = |b: &Value| -> Vec<Value> {
        b["content"]
            .as_array()
            .map(|a| a.iter().filter(|x| x.is_object()).cloned().collect())
            .unwrap_or_default()
    };
    let (info, latest) = (list(info), list(latest));
    let lines = names
        .iter()
        .map(|n| {
            let s = info.iter().find(|x| {
                x["obsnm"]
                    .as_str()
                    .unwrap_or("")
                    .contains(&format!("({n})"))
            });
            let r = s.and_then(|s| latest.iter().find(|r| r["wlobscd"] == s["wlobscd"]));
            let thr = s
                .map(|s| {
                    ["attwl", "wrnwl", "almwl", "srswl"]
                        .iter()
                        .map(|k| f(&s[*k]))
                        .collect()
                })
                .unwrap_or_default();
            let t = r
                .and_then(|r| {
                    r["ymdhm"]
                        .as_str()
                        .map(String::from)
                        .or_else(|| r["ymdhm"].as_i64().map(|v| v.to_string()))
                })
                .unwrap_or_default();
            (n.clone(), r.and_then(|r| f(&r["wl"])), t, thr)
        })
        .collect();
    rows(lines, now)
}

async fn monitor(net: &Net, names: &[String]) -> Option<Vec<Value>> {
    if !net.has_gn() {
        return None;
    }
    let r = net
        .gn_get("/api/river")
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .ok()?;
    if r.status().as_u16() != 200 {
        return None;
    }
    let b: Value = serde_json::from_slice(&r.bytes().await.ok()?).ok()?;
    from_monitor(&b, names, chrono::Local::now().naive_local())
}

async fn hrfco(net: &Net, names: &[String]) -> Option<Vec<Value>> {
    let k = net.key("HRFCO_KEY");
    if k.is_empty() {
        tracing::info!("[하천 수위] 홍수통제소 키(HRFCO_KEY) 없음");
        return None;
    }
    let get = |p: &str| {
        net.client
            .get(format!("https://api.hrfco.go.kr/{k}/waterlevel/{p}"))
            .timeout(Duration::from_secs(20))
            .send()
    };
    let info: Value =
        serde_json::from_slice(&get("info.json").await.ok()?.bytes().await.ok()?).ok()?;
    let latest: Value =
        serde_json::from_slice(&get("list/10M.json").await.ok()?.bytes().await.ok()?).ok()?;
    Some(from_hrfco(
        &info,
        &latest,
        names,
        chrono::Local::now().naive_local(),
    ))
}

/// 지도 서버 → 홍수통제소. 모두 안 되면 None
pub async fn levels(net: &Net, names: &[String]) -> Option<Vec<Value>> {
    if let Some(r) = monitor(net, names).await {
        tracing::info!(
            "[하천 수위] 지도 서버 — {}/{}곳",
            r.iter().filter(|x| !x["v"].is_null()).count(),
            r.len()
        );
        return Some(r);
    }
    if jaenan_core::source::VIA_SERVER && !jaenan_core::source::server_dead(net, &net.health).await
    {
        tracing::info!(
            "[하천 수위] 지도 서버에서 못 받음 — 당분간 서버 경유라 홍수통제소에 직접 묻지 않는다"
        );
        return None;
    }
    let r = hrfco(net, names).await;
    tracing::info!(
        "[하천 수위] 홍수통제소 — {}",
        r.as_ref()
            .map(|r| format!(
                "{}/{}곳",
                r.iter().filter(|x| !x["v"].is_null()).count(),
                r.len()
            ))
            .unwrap_or_else(|| "못 받음".into())
    );
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M").unwrap()
    }

    #[test]
    fn stages() {
        let thr = [Some(1.0), Some(2.0), Some(3.0), Some(4.0)];
        assert_eq!(stage(Some(0.5), &thr), 0);
        assert_eq!(stage(Some(2.5), &thr), 2);
        assert_eq!(stage(Some(9.0), &[None, Some(0.0)]), -1);
        assert_eq!(stage(None, &thr), -1);
    }

    #[test]
    fn monitor_rows() {
        let b = json!({"rows": [
            {"kind": "wl", "name": "창녕군(적포교)", "v": "2.5", "t": "202612071700", "thr": [1, 2, 3, 4]},
            {"kind": "wl", "name": "x(성하리)", "v": 1.0, "t": "202612071400", "thr": [1, 2, 3, 4]},
            {"kind": "rf", "name": "(남포동)", "v": 9}
        ]});
        let names: Vec<String> = ["적포교", "성하리", "남포동"].map(String::from).to_vec();
        let r = from_monitor(&b, &names, t("202612071710")).unwrap();
        assert_eq!(r[0]["st"], "주의");
        assert_eq!(r[0]["v"], 2.5);
        assert_eq!(r[1]["late"], true);
        assert!(r[1]["v"].is_null());
        assert_eq!(r[2]["st"], "-");
        assert!(from_monitor(&json!({"rows": []}), &names, t("202612071710")).is_none());
    }

    #[test]
    fn hrfco_rows() {
        let info = json!({"content": [{"obsnm": "창녕군(적포교)", "wlobscd": "1", "attwl": "1", "wrnwl": "2", "almwl": "3", "srswl": "4"}, null]});
        let latest = json!({"content": [{"wlobscd": "1", "wl": "3.2", "ymdhm": "202612071700"}]});
        let r = from_hrfco(&info, &latest, &["적포교".to_string()], t("202612071705"));
        assert_eq!(r[0]["st"], "경계");
    }
}
