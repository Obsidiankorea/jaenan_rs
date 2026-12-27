//! 보고서 옵션 서랍 판(webui/static/panels/opt_hwp.js · opt_kakao.js · opt_alertimg.js · opt_nature.js)의 읽기 · 저장 꼴 —
//! PC 앱(`app/src/panels.rs`, main_prefs.json)과 보고서 서버 웹 창(`server/src/ui.rs`, ui_prefs.json)이 같이 쓴다.
//! 설정 파일을 읽고 쓰는 것은 부르는 쪽 몫 — 여기서는 판에 보일 값과 저장할 키만 만든다.
//! 기본값 · 키 표는 `schema.json`(tools/rust_schema.py 가 파이썬에서 뽑는다).
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::sync::LazyLock;

pub static SCHEMA: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("schema.json")).expect("schema.json"));

/// 이 모듈이 맡는 옵션 서랍 판
pub const PANELS: [&str; 5] = [
    "opt_weather",
    "opt_daily",
    "opt_kakao",
    "opt_alertimg",
    "opt_nature",
];

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

// ── Rust 판이 아직 따르지 않는 스방 선택 — 판에 빨간 글로(화면 webui/static/panels/opt_hwp.js · opt_kakao.js · opt_emergency.js 의 d.warn,
//    파이썬 판 읽기는 warn 을 주지 않아 그쪽 화면은 그대로). 옮기면 여기서 뺀다 ──

// ── 키 표(파이썬 판 모듈의 키들 그대로) ──

pub const KEYS_WEATHER: &[&str] = &[
    "hwp_open_mode",
    "wicon_weather",
    "wicon_mm",
    "daw_src",
    "daw_per_sigun",
    "daw_total",
    "hwp_alert_compact",
    "hwp_alert_compact_threshold",
    "alert_pre_weather",
    "wait_1700",
    "alert_end",       // 특보 해제 표시 plain · sup · ruby
    "alert_end_below", // 덧말을 아래에
    "prc_days",        // 날마다 칸에 예상 강수량 줄(기본 끔)
    // 기상상황보고 창 — 그날 다듬은 기상 글(wxw_*, 일일상황보고 wx_* 와 따로) · 다듬기 프롬프트(함께 씀)
    "wxw_pick", // 기상 글 원문(raw, 기본) · AI(ai)
    "wxw_day",
    "wxw_now",
    "wxw_d1",
    "wxw_d2",
    "wxw_d3",
    "wxw_prc",
    "wxw_src",
    "wx_prompt",
];
pub const KEYS_DAILY: &[&str] = &[
    "hwp_open_mode",
    "wicon_daily",
    "wicon_mm",
    "do_precip",
    "precip_start",
    "precip_day", // 기간 시작을 적은 보고일(YYYYMMDD) — 그날 보고에만 쓴다(day_value)
    "precip_days",
    "rain1",
    "rain2",
    "rain_report_basis",
    "daily_rain_src",
    "precip_src",
    "daw_src",
    "daw_per_sigun",
    "daw_total",
    "hwp_alert_compact",
    "hwp_alert_compact_threshold",
    "alert_pre_daily",
    "p2_ndms_kind",
    "p2_ndms_time",
    "p2_ndms_sigun",
    "p2_ndms_day", // 훈련 시군을 적은 보고일 — 그날 보고에만 쓴다
    "p2_etc",
    "p2_mois",
    "p2_pick_b",
    "p2_ai",
    "p2_pick_a",
    "p2_pick_x", // 행안부 상자(한랭질환 · 회의 …) 고른 제목들
    "p1_fire",
    "p1_pick",
    "p1_ai",
    "pick_day",
    "pick_at",
    "daw_show",        // 고르기 창 다우지점 체크(끄면 [다우지점] 줄을 뺀다)
    "logo",            // 미리보기에서 고른 로고 — 설정 › 일반 [로고]와 같은 칸
    "alert_end",       // 특보 해제 표시 plain · sup · ruby
    "alert_end_below", // 덧말을 아래에
    "wx_pick",         // 기상상황 원문(raw, 기본) · 다듬은 글(ai)
    "wx_now",          // 그날 다듬은 [기상현황]
    "wx_d1",           // 그날 다듬은 오늘 칸
    "wx_d2",
    "wx_d3",
    "wx_prc",
    "wx_src", // 다듬을 때의 원문 {키: 글} — 원문이 바뀌면 다듬은 글을 버린다    // 그날 다듬은 내일 칸
    "wx_day", // 그 글의 보고일(YYYYMMDD)
    "wx_prompt", // ✨ 다듬기 프롬프트(⚙)
];
pub const KEYS_KAKAO: &[&str] = &[
    "do_precip",
    "kakao_pre_no_fc", // 예비특보 줄 발표 시각 빼기
    "kk_start",        // 강수 기간 시작 — 일일상황보고(precip_start)와 따로
    "kk_start_day",    // 그것을 적은 날(YYYYMMDD) — 그날 카톡에만 쓴다
    "precip_src",
    "wait_0500",
    // 카톡보고 창 — 그날 다듬은 기상 글(kkw_*: 종합 now · 전망 d1 · 예상 강수 prc) · 다듬기 프롬프트(일일 · 기상상황보고와 함께 씀)
    "kkw_pick", // 기상 글 원문(raw, 기본) · AI(ai)
    "kkw_day",
    "kkw_now",
    "kkw_d1",
    "kkw_prc",
    "kkw_src",
    "wx_prompt",
];
pub const KEYS_ALERT: &[&str] = &[
    "alert_image_wrn",
    "alert_only_active",
    "alert_show_pending",
    "alert_image_prelim",
    "temp_table",
    "temp_extra_n",
    "alert_compact",
    "alert_compact_threshold",
];
pub const KEYS_NATURE: &[&str] = &[
    "nature_start",
    "nature_end",
    "nature_kind",
    "nature_tail",
    "nature_wrn",
    "nature_stage",
    "nature_rain_src",
    "nature_wind_src",
    "nature_daw_mode",
    "nature_dist_days",
    "nature_acc_view",
    "nature_radar_view",
    "nature_demo",
    "nature_step",
    "nature_template",
];
pub const NATURE_WRN: [&str; 5] = ["호우", "태풍", "강풍", "풍랑", "대설"];

pub fn list_or_csv(v: &Value) -> HashSet<String> {
    match v {
        Value::Array(a) => a.iter().map(s).collect(),
        x => s(x)
            .split(',')
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
    }
}

pub fn merged(raw: Map<String, Value>) -> Map<String, Value> {
    let mut p: Map<String, Value> = SCHEMA["defaults"].as_object().cloned().unwrap_or_default();
    p.extend(raw);
    for f in SCHEMA["features"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
    {
        for (k, v) in f["defaults"].as_object().into_iter().flatten() {
            p.entry(k.clone()).or_insert(v.clone());
        }
    }
    p
}

pub fn pick(p: &Map<String, Value>, keys: &[&str]) -> Value {
    Value::Object(
        keys.iter()
            .map(|k| (k.to_string(), p.get(*k).cloned().unwrap_or(Value::Null)))
            .collect(),
    )
}

pub fn part_on(p: &Map<String, Value>, feat: &str, part: &str) -> bool {
    let k = format!("{feat}.{part}");
    !p.get("parts_off")
        .and_then(|v| v.as_array())
        .is_some_and(|a| a.iter().any(|x| s(x) == k))
}

/// 적은 그날에만 쓰는 값 — 함께 저장한 날(`day_key`, YYYYMMDD)이 보고일(`tm` 앞 8자리)일 때만.
/// 날짜가 박힌 강수 시작 · 그날의 훈련 시군이 다음 날 보고에 그대로 나가지 않게(2026-12-27). 날이 없는 옛 저장값도 버린다
pub fn day_value(p: &Map<String, Value>, key: &str, day_key: &str, tm: &str) -> Option<String> {
    let day = p.get(day_key).and_then(|v| v.as_str())?;
    if day.len() != 8 || tm.get(..8) != Some(day) {
        return None;
    }
    p.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// 일일상황보고 강수 기간 시작 — 그날 판에서 정한 것, 없으면 '빠른 설정' 날수를 보고일에서 다시 센다
/// (1 = 오늘 00시 · 3 = 그제 00시. 2 와 직접 입력은 None — 기본인 전일 00시)
pub fn daily_start(p: &Map<String, Value>, tm: &str) -> Option<String> {
    day_value(p, "precip_start", "precip_day", tm).or_else(|| {
        let n: u32 = p.get("precip_days").map(s)?.trim().parse().ok()?;
        (n == 1 || n > 2)
            .then(|| jaenan_core::rain::days_start(tm, n - 1))
            .flatten()
    })
}

/// 판 값 → 저장할 키들. **판이 보내지 않은 키는 넣지 않는다** — 스방에 못 닿아 판이 스방 칸을 숨기면(window.BJ false)
/// 그 키가 오지 않으니 파일 값이 그대로 남는다
pub fn opt_collect(feat: &str, v: &Value, keys: &[&str]) -> Map<String, Value> {
    let f = &SCHEMA["features"][feat];
    let ints: HashSet<String> = f["ints"].as_array().into_iter().flatten().map(s).collect();
    let mut out = Map::new();
    for k in keys {
        let Some(x) = v.get(*k) else { continue };
        let x = if ints.contains(*k) {
            match s(x).trim().parse::<i64>() {
                Ok(n) => json!(n),
                Err(_) => f["defaults"]
                    .get(*k)
                    .or_else(|| SCHEMA["defaults"].get(*k))
                    .cloned()
                    .unwrap_or(Value::Null),
            }
        } else {
            x.clone()
        };
        out.insert(k.to_string(), x);
    }
    out
}

/// 판 읽기 답 — `p` 는 기본값을 얹은 설정([`merged`]). 스방 칸은 웹 · PC 모두 이 답의 `bangjae` 가 아니라 화면의 window.BJ 로 가린다
pub fn read(ns: &str, p: &Map<String, Value>) -> Option<Value> {
    Some(match ns {
        "opt_weather" => {
            json!({"v": pick(p, KEYS_WEATHER), "wait1700": part_on(p, "weather", "wait1700")})
        }
        "opt_daily" => {
            json!({"v": pick(p, KEYS_DAILY)})
        }
        "opt_kakao" => {
            json!({"v": pick(p, KEYS_KAKAO), "wait0500": part_on(p, "kakao", "wait0500"), "bangjae": false})
        }
        "opt_alertimg" => json!({"v": pick(p, KEYS_ALERT), "codes": SCHEMA["alert_codes"],
              "valid_only": p.get("alert_valid_only").and_then(|v| v.as_bool()).unwrap_or(true),
              "soon": p.get("alert_soon_hours").and_then(|v| v.as_i64()).unwrap_or(0),
              "quick": part_on(p, "alertimg", "quick")}),
        "opt_nature" => {
            let mut v = pick(p, KEYS_NATURE);
            if s(&v["nature_wind_src"]).is_empty() {
                let old = p
                    .get("nature_wind")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false);
                v["nature_wind_src"] = json!(if old { "bangjae" } else { "aws" });
            }
            for (k, d) in [
                ("nature_acc_view", "127.8,35.9,2"),
                ("nature_radar_view", "2,43,32"),
            ] {
                if s(&v[k]).is_empty() {
                    v[k] = json!(d);
                }
            }
            json!({"v": v, "특보": NATURE_WRN, "데모": SCHEMA["nature_demos"], "demo_on": part_on(p, "nature", "demo")})
        }
        _ => return None,
    })
}

/// 판 [저장] 값 → 설정 파일에 얹을 키들(허락된 키만 · 숫자칸은 정수 · 고르기 칸은 정의 차례로)
pub fn form(ns: &str, v: &Value) -> Option<Map<String, Value>> {
    let mut v = v.clone();
    Some(match ns {
        "opt_weather" => opt_collect("weather", &v, KEYS_WEATHER),
        "opt_daily" => opt_collect("daily", &v, KEYS_DAILY),
        "opt_kakao" => opt_collect("kakao", &v, KEYS_KAKAO),
        "opt_alertimg" => {
            if let Some(w) = v.get("alert_image_wrn").cloned() {
                // 고른 코드를 'W,R,…' 로(정의 차례, 모르는 코드는 버린다) — 파이썬 opt_alertimg.저장 과 같다
                let got = list_or_csv(&w);
                let codes: Vec<String> = SCHEMA["alert_codes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|c| s(&c[0]))
                    .filter(|c| got.contains(c))
                    .collect();
                v["alert_image_wrn"] = json!(codes.join(","));
            }
            opt_collect("alertimg", &v, KEYS_ALERT)
        }
        "opt_nature" => {
            if let Some(w) = v.get("nature_wrn").cloned() {
                let got = list_or_csv(&w);
                let j: Vec<&str> = NATURE_WRN
                    .iter()
                    .copied()
                    .filter(|x| got.contains(*x))
                    .collect();
                v["nature_wrn"] = json!(if j.is_empty() {
                    "호우".to_string()
                } else {
                    j.join(",")
                });
            }
            if let Some(d) = v.get("nature_demo").cloned() {
                let names: Vec<String> = SCHEMA["nature_demos"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(s)
                    .collect();
                let n = s(&d);
                let i = names
                    .iter()
                    .position(|x| *x == n)
                    .or_else(|| n.parse::<usize>().ok().filter(|i| *i < names.len()))
                    .unwrap_or(0);
                v["nature_demo"] = json!(i);
            }
            opt_collect("nature", &v, KEYS_NATURE)
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 그날_적은_값은_그날에만() {
        let m = |v: Value| v.as_object().unwrap().clone();
        let p = m(
            json!({"precip_start": "2026-12-25 00", "precip_day": "20261226", "precip_days": 0,
            "p2_ndms_sigun": "창원, 진주", "p2_ndms_day": "20261226"}),
        );
        let sigun = |tm| day_value(&p, "p2_ndms_sigun", "p2_ndms_day", tm);
        assert_eq!(sigun("202612260600").as_deref(), Some("창원, 진주"));
        assert_eq!(sigun("202612270600"), None, "어제 적은 훈련 시군");
        // 강수 시작 — 그날은 적은 그대로, 다음 날은 기본(전일 00시)
        assert_eq!(
            daily_start(&p, "202612260600").as_deref(),
            Some("2026-12-25 00")
        );
        assert_eq!(daily_start(&p, "202612270600"), None);
        // '빠른 설정' 은 보고일에서 다시 센다
        let days = |n: Value| {
            daily_start(
                &m(
                    json!({"precip_start": "2026-12-20 00", "precip_day": "20261221", "precip_days": n}),
                ),
                "202612270600",
            )
        };
        assert_eq!(days(json!(1)).as_deref(), Some("2026122700"));
        assert_eq!(days(json!("3")).as_deref(), Some("2026122500"));
        assert_eq!(days(json!(2)), None);
        // 날이 적히지 않은 옛 저장값은 쓰지 않는다
        assert_eq!(
            daily_start(&m(json!({"precip_start": "2026-12-20 00"})), "202612270600"),
            None
        );
        // 판이 보낸 것이 저장된다 — 카톡 시작은 일일상황보고 것과 다른 칸
        let v = json!({"precip_start": "2026-12-25 00", "precip_day": "20261226", "p2_ndms_day": "20261226",
            "kk_start": "2026-12-26 00", "kk_start_day": "20261226"});
        let d = form("opt_daily", &v).unwrap();
        assert!(
            d.contains_key("precip_day")
                && d.contains_key("p2_ndms_day")
                && !d.contains_key("kk_start")
        );
        let k = form("opt_kakao", &v).unwrap();
        assert!(
            k.contains_key("kk_start")
                && k.contains_key("kk_start_day")
                && !k.contains_key("precip_start")
        );
    }

    #[test]
    fn 판_읽기와_저장_꼴() {
        let p = merged(Map::new());
        assert!(
            read("opt_weather", &p).unwrap()["v"]
                .get("wicon_mm")
                .is_some()
        );
        assert!(read("set_keys", &p).is_none());
        let f = form(
            "opt_alertimg",
            &json!({"alert_image_wrn": ["R", "W", "모름"], "temp_extra_n": "x", "남의키": 1}),
        )
        .unwrap();
        assert!(!f.contains_key("남의키"));
        assert!(
            f["alert_image_wrn"]
                .as_str()
                .unwrap()
                .split(',')
                .all(|c| c == "W" || c == "R")
        );
        let n = form("opt_nature", &json!({"nature_wrn": "모름"})).unwrap();
        assert_eq!(n["nature_wrn"], json!("호우"));
    }
}
