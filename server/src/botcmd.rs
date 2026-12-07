//! 텔레그램 봇 명령표 · 이름 검사 — 파이썬 `server/telegram_bot.py` `명령들` · `이름검사` · `명령표` · `별칭표`.
//! 설정 저장(`PUT /api/settings` 의 bot)과 봇이 같이 쓴다.

use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// (키, 한글, 영문, 작업, 설명, 쓰는 법)
pub type CmdRow = (
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    &'static str,
    &'static str,
);
pub const COMMANDS: [CmdRow; 9] = [
    (
        "gif",
        "움짤",
        "gif",
        Some("gif"),
        "앞으로 강수 예측 움짤(분포도 + 예측 표)",
        "움짤",
    ),
    (
        "combo",
        "종합",
        "combo",
        Some("combo"),
        "강수현황 종합 — 지금까지·최근 1시간·앞으로·특보",
        "종합 · 종합 2 · 종합 어둡게",
    ),
    (
        "rain",
        "실측",
        "rain",
        Some("rain"),
        "지금까지 내린 비(시군 + 다우지점 표)",
        "실측",
    ),
    (
        "forecast",
        "예측",
        "forecast",
        Some("forecast"),
        "앞으로 3·6시간 읍면동 누적 순위",
        "예측 · 예측 6",
    ),
    (
        "alert",
        "특보",
        "alert",
        Some("alert"),
        "특보 지도",
        "특보 · 특보 호우,폭염",
    ),
    (
        "report",
        "보고서",
        "report",
        None,
        "보고서 목록 — 번호나 이름을 붙이면 그 한글 파일(긴급 · 기상 · 일일 · 풍수해)",
        "보고서 · 보고서 2 · 보고서 풍수해",
    ),
    (
        "weather",
        "기상보고",
        "weather",
        Some("weather"),
        "기상상황보고 한글 파일(단기 · 중기 예보, 기온, 통보문, 특보)",
        "기상보고",
    ),
    ("status", "상태", "status", None, "서버 판·시각", "상태"),
    ("help", "도움말", "help", None, "명령 목록", "도움말"),
];

/// 텔레그램 첫 말(/start) — 늘 도움말
pub const RESERVED: [(&str, &str); 3] = [("start", "help"), ("시작", "help"), ("?", "help")];

/// '보고서' 목록 — (작업, 이름, 찾는 말들). 차례가 곧 번호
pub const REPORTS: [(&str, &str, &[&str]); 4] = [
    ("report", "긴급상황보고", &["긴급"]),
    ("weather", "기상상황보고", &["기상"]),
    ("daily", "일일상황보고", &["일일"]),
    (
        "nature",
        "호우 대처상황 보고",
        &["풍수해보고", "풍수해", "호우", "대처"],
    ),
];

fn en_ok(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn ko_of(key: &str) -> &'static str {
    COMMANDS
        .iter()
        .find(|c| c.0 == key)
        .map(|c| c.1)
        .unwrap_or("?")
}

/// PC 가 보낸 commands {키: {on, ko, en, more}} → 다듬은 것. 틀리거나 겹치면 Err(까닭)
pub fn check_names(cmds: &Value) -> Result<Value, String> {
    let Some(cmds) = cmds.as_object() else {
        return Err("commands 형식이 틀렸습니다".into());
    };
    let mut out = Map::new();
    let mut used: HashMap<String, &str> =
        RESERVED.iter().map(|(w, k)| (w.to_string(), *k)).collect();
    for (key, ko0, en0, ..) in COMMANDS {
        let empty = Map::new();
        let c = cmds.get(key).and_then(Value::as_object).unwrap_or(&empty);
        let s = |k: &str| match c.get(k) {
            Some(Value::String(v)) => v.trim().to_string(),
            Some(Value::Null) | None => String::new(),
            Some(v) => v.to_string().trim().to_string(),
        };
        let ko = s("ko").trim_start_matches('/').to_string();
        let ko = if ko.is_empty() { ko0.to_string() } else { ko };
        let en = s("en").trim_start_matches('/').to_lowercase();
        let en = if en.is_empty() { en0.to_string() } else { en };
        let more: Vec<String> = match c.get("more") {
            Some(Value::String(t)) => t
                .split(|ch: char| ch == ',' || ch == '·' || ch.is_whitespace())
                .map(String::from)
                .collect(),
            Some(Value::Array(a)) => a
                .iter()
                .map(|x| {
                    x.as_str()
                        .map(String::from)
                        .unwrap_or_else(|| x.to_string())
                })
                .collect(),
            _ => vec![],
        }
        .into_iter()
        .map(|x| x.trim().trim_start_matches('/').to_string())
        .filter(|x| !x.is_empty())
        .collect();
        if more.len() > 5 {
            return Err(format!("'{ko0}' 더 받을 말은 5개까지입니다"));
        }
        if !en_ok(&en) {
            return Err(format!(
                "'{ko0}' 영문 명령 '{en}' — 소문자·숫자·밑줄만(32자까지)"
            ));
        }
        for w in std::iter::once(&ko).chain(more.iter()) {
            if w.chars().count() > 12 || w.chars().any(char::is_whitespace) || w.contains('@') {
                return Err(format!("'{w}' — 띄어쓰기·@ 없이 12자까지"));
            }
        }
        for w in [&ko, &en].into_iter().chain(more.iter()) {
            let lw = w.to_lowercase();
            if let Some(other) = used.get(&lw)
                && *other != key
            {
                return Err(format!(
                    "'{w}' — '{}' 과 '{ko0}' 두 명령이 같은 말을 씁니다(하나를 바꾸세요)",
                    ko_of(other)
                ));
            }
            used.insert(lw, key);
        }
        let on = key == "help"
            || c.get("on")
                .map(|v| {
                    !matches!(v, Value::Bool(false) | Value::Null)
                        && v != &json!(0)
                        && v != &json!("")
                })
                .unwrap_or(true);
        let mut d = Map::new();
        d.insert("on".into(), Value::Bool(on));
        if ko != ko0 {
            d.insert("ko".into(), Value::String(ko));
        }
        if en != en0 {
            d.insert("en".into(), Value::String(en));
        }
        if !more.is_empty() {
            d.insert("more".into(), json!(more));
        }
        out.insert(key.into(), Value::Object(d));
    }
    Ok(Value::Object(out))
}

/// 한 명령 — 바꾼 이름을 씌운 것
#[derive(Clone, Debug)]
pub struct Cmd {
    pub key: &'static str,
    pub ko: String,
    pub en: String,
    pub job: Option<&'static str>,
    pub desc: &'static str,
    pub usage: String,
    pub more: Vec<String>,
    pub on: bool,
}

/// 기본 명령에 설정(bot_prefs.json commands)을 씌운다
pub fn table(prefs: &Value) -> Vec<Cmd> {
    let cmds = &prefs["commands"];
    COMMANDS
        .iter()
        .map(|&(key, ko0, en0, job, desc, usage)| {
            let c = &cmds[key];
            let ko = c["ko"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(ko0)
                .to_string();
            let en = c["en"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(en0)
                .to_string();
            let more = c["more"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let on = key == "help" || c["on"].as_bool().unwrap_or(true);
            Cmd {
                key,
                usage: usage.replace(ko0, &ko),
                ko,
                en,
                job,
                desc,
                more,
                on,
            }
        })
        .collect()
}

/// 받을 말 → 키. 원래 이름도 받고, 바꾼 이름이 겹치면 바꾼 쪽이 이긴다
pub fn aliases(prefs: &Value) -> HashMap<String, &'static str> {
    let mut m: HashMap<String, &'static str> = HashMap::new();
    for (key, ko, en, ..) in COMMANDS {
        m.insert(ko.to_lowercase(), key);
        m.insert(en.to_lowercase(), key);
    }
    for (w, k) in RESERVED {
        m.insert(w.into(), k);
    }
    for c in table(prefs) {
        for w in [c.ko.clone(), c.en.clone()]
            .into_iter()
            .chain(c.more.iter().cloned())
        {
            m.insert(w.to_lowercase(), c.key);
        }
    }
    m
}

/// '2' · '풍수해' · '일일상황보고' → (작업, 이름)
pub fn pick_report(word: Option<&str>) -> Option<(&'static str, &'static str)> {
    let w = word?.trim();
    if let Ok(n) = w.parse::<usize>() {
        return (1..=REPORTS.len())
            .contains(&n)
            .then(|| (REPORTS[n - 1].0, REPORTS[n - 1].1));
    }
    REPORTS
        .iter()
        .find(|(_, n, words)| n.contains(w) || words.iter().any(|m| w.contains(m)))
        .map(|(k, n, _)| (*k, *n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_ok_and_trimmed() {
        let v = check_names(
            &json!({"gif": {"ko": "/짤", "en": "Ani", "more": "움,짤짤"}, "help": {"on": false}}),
        )
        .unwrap();
        assert_eq!(
            v["gif"],
            json!({"on": true, "ko": "짤", "en": "ani", "more": ["움", "짤짤"]})
        );
        assert_eq!(v["help"], json!({"on": true}));
        assert_eq!(v["rain"], json!({"on": true}));
    }

    #[test]
    fn names_clash() {
        let e = check_names(&json!({"gif": {"ko": "실측"}})).unwrap_err();
        assert!(e.contains("두 명령"), "{e}");
        assert!(check_names(&json!({"gif": {"en": "Bad-Name"}})).is_err());
        assert!(check_names(&json!({"gif": {"ko": "띄어 쓰기"}})).is_err());
        assert!(check_names(&json!({"rain": {"ko": "start"}})).is_err());
        assert!(check_names(&json!([])).is_err());
    }

    #[test]
    fn report_pick() {
        assert_eq!(pick_report(Some("2")), Some(("weather", "기상상황보고")));
        assert_eq!(
            pick_report(Some("풍수해")),
            Some(("nature", "호우 대처상황 보고"))
        );
        assert_eq!(pick_report(Some("9")), None);
        assert_eq!(pick_report(None), None);
    }

    #[test]
    fn alias_table() {
        let a = aliases(&json!({"commands": {"gif": {"ko": "짤"}}}));
        assert_eq!(a["짤"], "gif");
        assert_eq!(a["움짤"], "gif");
        assert_eq!(a["start"], "help");
    }
}
