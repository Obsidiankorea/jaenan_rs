//! 카드(보고서) 목록 · 화면 카드 → 서버 작업 이름 · 카드마다 기억한 옵션 — PC 앱(`app/src/api.rs`)과
//! 보고서 서버 웹 입구(`server/src/ui.rs`)가 같이 쓴다.
//!
//! 기억(설정 `card_opts` · 판 설정)은 부르는 쪽이 읽어 넘긴다 — PC 는 `main_prefs.json`, 서버는 웹 설정 파일.

use serde_json::{Map, Value, json};

/// 파이썬 판 카드 자료(webui/app.py features · SERVER, 서식 자리까지).
/// 기능 목록이 바뀌면 다시 뽑는다(docs/Rust 리빌드 계획.md 1단계).
pub const CARDS: &str = include_str!("cards.json");

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

/// 화면 `init` 의 카드 두 줄 {features, server} — `local` 은 이 자리에서 만드는 보고서(PC: `LOCAL_JOBS`, 서버: 없음),
/// `prefs` 의 `card_opts` 는 지난번 고른 것(서랍이 그대로 보여 준다)
pub fn cards(prefs: &Map<String, Value>, local: &[&str]) -> (Value, Value) {
    let mut c: Value = serde_json::from_str(CARDS).expect("cards.json");
    // 기능 켜고 끄기(plugins_off)는 옛 런처 몫 — Rust 판엔 그 판이 없으니 끈 카드를 되살릴 길이 없다. 다 보인다(2026-12-05)
    if let Some(fs) = c["features"].as_array_mut() {
        for f in fs.iter_mut() {
            let k = s(&f["key"]);
            // 서버에서 만드는 카드는 판 없이 바로 ▶(옛 '창 기능' 표시는 뗀다). 대시보드 · 감시는 왼쪽 메뉴 그대로
            if !matches!(k.as_str(), "dashboard" | "watch") {
                f["gui"] = json!(false);
            }
            if local.contains(&k.as_str()) {
                f["server"] = json!(false); // 이 PC 에서 만든다 — 카드 아래 'rhwp · 이 PC'
            } else if job_of(&k, &k).is_some() {
                f["server"] = json!(true); // 카드 아래 'server · 이 PC'(화면은 server 카드처럼 그린다)
            }
            let saved = saved_opts(prefs, &k);
            for o in f["opts"].as_array_mut().into_iter().flatten() {
                if let Some(v) = saved.get(&s(&o["k"])) {
                    o["default"] = v.clone();
                }
            }
            if let Some(ts) = f["tasks"].as_array_mut() {
                ts.retain(|t| job_of(&k, &s(&t["key"])).is_some());
            }
        }
    }
    if let Some(ss) = c["server"].as_array_mut() {
        for f in ss.iter_mut() {
            let saved = saved_opts(prefs, &s(&f["key"]));
            for o in f["opts"].as_array_mut().into_iter().flatten() {
                if let Some(v) = saved.get(&s(&o["k"])) {
                    o["default"] = v.clone();
                }
            }
            if local.contains(&s(&f["key"]).as_str()) {
                f["server"] = json!(false);
            }
        }
    }
    (c["features"].take(), c["server"].take())
}

/// 카드(+하위 작업) 이름 — 진행 칸 · 기록에
pub fn card_name(key: &str, task: &str) -> String {
    let c: Value = serde_json::from_str(CARDS).unwrap_or_default();
    for list in ["features", "server"] {
        for f in c[list].as_array().into_iter().flatten() {
            if s(&f["key"]) == key {
                if task != key {
                    for t in f["tasks"].as_array().into_iter().flatten() {
                        if s(&t["key"]) == task {
                            return s(&t["name"]);
                        }
                    }
                }
                return s(&f["name"]);
            }
        }
    }
    key.to_string()
}

/// 카드 · 하위 작업 → 서버 작업 이름과 덧붙일 인자. 서버에 없는 것은 None
pub fn job_of(key: &str, task: &str) -> Option<(&'static str, Value)> {
    Some(match (key, task) {
        (_, "quickfc3") => ("forecast", json!({"hours": "3"})),
        (_, "quickfc6") => ("forecast", json!({"hours": "6"})),
        (_, "quickrain") => ("rain", json!({})),
        (_, "quickcombo") => ("combo", json!({})),
        (_, "quickgif") => ("gif", json!({})),
        (k, t) if k != t => return None, // 06시 입력 · 호우 데모 — 이 PC 한글 길
        ("weather", _) => ("weather", json!({})),
        ("daily", _) => ("daily", json!({})),
        ("nature", _) => ("nature", json!({})),
        ("emergency", _) => ("report", json!({})),
        ("alertimg", _) => ("alert", json!({})),
        ("kakao", _) => ("kakao", json!({})),
        // 긴급보고서 빠른 단추를 재난상황과 카드로도(2026-11-27) — 설정은 긴급보고서 ⚙ 그대로
        ("combo", _) => ("combo", json!({})),
        ("gif", _) => ("gif", json!({})),
        ("rain", _) => ("rain", json!({})),
        ("forecast", _) => ("forecast", json!({"hours": "3"})),
        (k, _) => {
            let known = [
                "meeting",
                "outlook",
                "rainfc",
                "typhoon",
                "typhoon_brief",
                "winter",
                "winter5",
                "cold",
                "respond",
                "snow",
            ];
            (*known.iter().find(|x| **x == k)?, json!({}))
        }
    })
}

/// 카드 옵션 가운데 고르는 것(choice · multi — 그림 칸 · 현재기온 출처 · 재난 종류 …)은 기억한다.
/// 제목 · 기간 · 번호처럼 그때그때 다른 글 칸은 빼고
fn picked_keys(key: &str) -> Vec<String> {
    let c: Value = serde_json::from_str(CARDS).unwrap_or_default();
    c["features"]
        .as_array()
        .into_iter()
        .chain(c["server"].as_array())
        .flatten()
        .filter(|f| s(&f["key"]) == key)
        .flat_map(|f| f["opts"].as_array().cloned().unwrap_or_default())
        .filter(|o| matches!(o["type"].as_str(), Some("choice" | "multi")))
        .map(|o| s(&o["k"]))
        .collect()
}

/// 설정 `card_opts` = {카드: {옵션: 값}} 에서 이 카드 것
pub fn saved_opts(prefs: &Map<String, Value>, key: &str) -> Map<String, Value> {
    prefs
        .get("card_opts")
        .and_then(|m| m.get(key))
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default()
}

/// 이번에 고른 옵션을 기억할 새 `card_opts` 전체 — 바뀐 것이 없으면 None(저장하지 않는다)
pub fn remember(
    prefs: &Map<String, Value>,
    key: &str,
    args: &Map<String, Value>,
) -> Option<Map<String, Value>> {
    let keep: Map<String, Value> = picked_keys(key)
        .into_iter()
        .filter_map(|k| args.get(&k).map(|v| (k, v.clone())))
        .collect();
    if keep.is_empty() || keep == saved_opts(prefs, key) {
        return None;
    }
    let mut all = prefs
        .get("card_opts")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    all.insert(key.into(), Value::Object(keep));
    Some(all)
}

/// 기능 ⚙ 에 저장된 런처 설정 → 서버판 인자(파이썬 webui/app.py `_rhwp인자` 와 같은 표).
/// 카드 ▶ 도 지난번 고른 그대로. `emergency` 는 긴급보고서 판 설정(PC `emergency_prefs.json`), `tm` 은 만들 기준 일시(YYYYMMDDHHMM)
pub fn prefs_args(
    prefs: &Map<String, Value>,
    emergency: &Map<String, Value>,
    key: &str,
    tm: &str,
) -> Map<String, Value> {
    let p = prefs;
    let mut out = saved_opts(p, key);
    let mut take = |from: &str, to: &str, src: &Map<String, Value>| {
        if let Some(v) = src.get(from).filter(|v| !v.is_null() && *v != "") {
            out.insert(to.to_string(), v.clone());
        }
    };
    let common = [
        ("wicon_mm", "wicon_mm"),
        ("hwp_alert_compact", "alert_compact"),
        ("hwp_alert_compact_threshold", "alert_compact_n"),
    ];
    match key {
        "weather" => {
            take("wicon_weather", "wicon", p);
            take("alert_pre_weather", "alert_pre", p);
            take("prc_days", "prc_days", p);
            common.iter().for_each(|(a, b)| take(a, b, p));
        }
        "daily" => {
            take("wicon_daily", "wicon", p);
            take("alert_pre_daily", "alert_pre", p);
            common.iter().for_each(|(a, b)| take(a, b, p));
            take("daw_per_sigun", "daw_per", p);
            take("daw_total", "daw_total", p);
        }
        "nature" => {
            for k in [
                "start",
                "end",
                "kind",
                "tail",
                "wrn",
                "stage",
                "step",
                "daw_mode",
                "dist_days",
            ] {
                take(&format!("nature_{k}"), k, p);
            }
        }
        "kakao" => {
            take("do_precip", "do_precip", p);
            // 기간 시작은 날짜가 박힌 값 — 그날 적은 것만(어제 적은 시작이 오늘 ▶ 에 쓰여 이틀이 사흘 누적이 됐다)
            if let Some(v) = crate::opts::day_value(p, "kk_start", "kk_start_day", tm) {
                out.insert("precip_start".into(), v.into());
            }
        }
        "emergency" => {
            for k in [
                "codes",
                "rain_mode",
                "rain_days",
                "rain_hours",
                "forecast",
                "interval",
                "fc_hours",
                "fc_per",
                "fc_max",
                "per_sigun",
                "daw_max",
            ] {
                take(k, k, emergency);
            }
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_map() {
        assert_eq!(job_of("emergency", "emergency").unwrap().0, "report");
        assert_eq!(job_of("emergency", "quickfc6").unwrap().1["hours"], "6");
        assert!(job_of("daily", "temponly").is_none());
        assert_eq!(job_of("kakao", "kakao").unwrap().0, "kakao");
        assert_eq!(job_of("snow", "snow").unwrap().0, "snow");
    }

    #[test]
    fn 카톡_강수_시작은_그날_적은_것만() {
        let p: Map<String, Value> = serde_json::from_value(
            json!({"do_precip": true, "precip_start": "2026-12-20 00", "kk_start": "2026-12-25 00", "kk_start_day": "20261226"}),
        )
        .unwrap();
        let a = |tm| prefs_args(&p, &Map::new(), "kakao", tm);
        assert_eq!(a("202612261700")["precip_start"], "2026-12-25 00");
        assert!(
            a("202612270500").get("precip_start").is_none(),
            "어제 적은 시작"
        );
        assert_eq!(a("202612270500")["do_precip"], true);
    }

    #[test]
    fn cards_parse() {
        let (f, sv) = cards(&Map::new(), &[]);
        assert!(f.as_array().unwrap().len() >= 6);
        assert_eq!(sv.as_array().unwrap().len(), 10); // 강우/결빙(PC 앱만 — 서버 화면은 server/src/ui.rs 가 뺀다)
        // 이 자리에서 만들지 않으면(서버) 서버에 있는 카드는 server 표시
        let w = f
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["key"] == "weather")
            .unwrap();
        assert_eq!(w["server"], true);
    }

    #[test]
    fn remembers_only_picks() {
        let mut p = Map::new();
        let args: Map<String, Value> =
            serde_json::from_value(json!({"kind": ["호우"], "title": "「x」"})).unwrap();
        let all = remember(&p, "meeting", &args);
        // 상황판단회의 재난 종류(multi)는 기억, 제목(글)은 아니다
        if let Some(all) = all {
            assert!(all["meeting"].get("title").is_none());
            p.insert("card_opts".into(), Value::Object(all));
            assert!(remember(&p, "meeting", &args).is_none());
        }
    }
}
