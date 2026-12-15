//! 설정 · 게시판 파일 — 파이썬 `server/settings.py` · `server/requests_store.py` 그대로(같은 파일 · 같은 꼴).
//!
//! - 설정: PC 가 보낸 `{emergency, launcher, bot}` → `emergency_prefs.json` · `launcher_prefs.json`(특보 키만) · `bot_prefs.json`(다듬어서)
//!   + `settings_meta.json`. 형식이 틀리면 아무것도 쓰지 않고 Err.
//! - 게시판: `/config/requests.json` 한 파일, 최근 500개.

use crate::conf::Conf;
use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::Mutex;

/// 런처(main_prefs.json)에서 서버로 보내는 키 — 특보 지도 · 특보 표기
pub const LAUNCHER_KEYS: [&str; 11] = [
    "alert_image_wrn",
    "alert_show_pending",
    "alert_compact",
    "alert_compact_threshold",
    "alert_only_active",
    "alert_image_prelim",
    "alert_valid_only",
    "alert_soon_hours",
    "alert_show_places",
    "fit_min_ratio", // 조판 — 넘어간 글을 끌어올릴 장평 · 자간 한도(전역)
    "fit_min_spacing",
];
/// launcher_prefs.json 안에서 서버가 제 것으로 두는 열쇠(자료 받는 곳 — `jaenan_core::source`)
const SERVER_KEYS: [&str; 3] = [
    jaenan_core::source::PREF_KEY,
    "kma_first",
    jaenan_core::parallel::PREF_KEY,
];
pub const MAX_SETTINGS: usize = 512 * 1024;
const DROP_KEYS: [&str; 3] = ["preset", "preset_dt", "_run"];

pub fn read_json(p: &Path) -> Map<String, Value> {
    std::fs::read(p)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// 통째로 바꿔 쓴다(임시 파일 → 이름 바꾸기 — 쓰다 끊겨도 옛 파일이 남게)
pub fn write_json(p: &Path, v: &Value) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut b = vec![0u8; 6];
    getrandom::getrandom(&mut b).map_err(|e| std::io::Error::other(e.to_string()))?;
    let tmp = p.with_file_name(format!(
        ".set_{}",
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    ));
    std::fs::write(
        &tmp,
        serde_json::to_vec_pretty(v).map_err(std::io::Error::other)?,
    )?;
    std::fs::rename(&tmp, p)
}

pub fn launcher(c: &Conf) -> Map<String, Value> {
    let d = read_json(&c.launcher_prefs);
    LAUNCHER_KEYS
        .iter()
        .filter_map(|k| d.get(*k).map(|v| (k.to_string(), v.clone())))
        .collect()
}

pub fn read_settings(c: &Conf) -> Value {
    json!({"emergency": read_json(&c.emergency_prefs), "launcher": launcher(c), "bot": read_json(&c.bot_prefs), "meta": read_json(&c.meta)})
}

fn simple(v: &Value) -> bool {
    match v {
        Value::Array(a) => a.iter().all(simple),
        Value::Object(o) => o.values().all(simple),
        _ => true,
    }
}

/// 봇 설정 — 아는 칸만, 형식을 맞춰서(settings._봇다듬기)
fn tidy_bot(b: &Map<String, Value>) -> Result<Value, String> {
    let chats = b.get("allowed_chats").cloned().unwrap_or(json!([]));
    let chats = match chats {
        Value::Null => vec![],
        Value::Array(a) => a,
        _ => return Err("allowed_chats 는 숫자 chat_id 목록이어야 합니다".into()),
    };
    let mut ids = vec![];
    for x in &chats {
        let s = match x {
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        let n: i64 = s
            .trim()
            .parse()
            .map_err(|_| "allowed_chats 는 숫자 chat_id 목록이어야 합니다".to_string())?;
        ids.push(n);
    }
    ids.truncate(50);
    let cmds = crate::botcmd::check_names(
        b.get("commands")
            .filter(|v| !v.is_null())
            .unwrap_or(&json!({})),
    )?;
    let sv = |k: &str| {
        b.get(k)
            .map(|v| {
                v.as_str()
                    .map(String::from)
                    .unwrap_or_else(|| v.to_string())
            })
            .unwrap_or_default()
    };
    let names: Map<String, Value> = b
        .get("names")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter(|(k, _)| k.trim_start_matches('-').parse::<u64>().is_ok())
                .map(|(k, v)| {
                    (
                        k.clone(),
                        Value::String(
                            v.as_str()
                                .map(String::from)
                                .unwrap_or_else(|| v.to_string())
                                .chars()
                                .take(40)
                                .collect(),
                        ),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({
        "allowed_chats": ids,
        "commands": cmds,
        "forecast_hours": if sv("forecast_hours") == "6" { 6 } else { 3 },
        "combo_pages": if sv("combo_pages") == "2" { 2 } else { 1 },
        "combo_theme": match sv("combo_theme").as_str() { t @ ("light" | "dark") => t.to_string(), _ => String::new() },
        "alert_wrn": sv("alert_wrn").chars().filter(|c| c.is_alphabetic() || *c == ',').take(60).collect::<String>(),
        "send_as": match sv("send_as").as_str() { t @ ("file" | "preview" | "both") => t.to_string(), _ => "file".into() },
        "names": names,
    }))
}

/// PC 가 보낸 설정 저장 → {emergency: 키 수, launcher: 키 수, bot: 대화방 수}. 틀리면 Err(아무것도 안 썼다)
pub fn write_settings(c: &Conf, got: &Value, from: &str) -> Result<Value, String> {
    let Some(o) = got.as_object() else {
        return Err("설정은 JSON 객체여야 합니다".into());
    };
    let (em, la, bo) = (
        o.get("emergency").filter(|v| !v.is_null()),
        o.get("launcher").filter(|v| !v.is_null()),
        o.get("bot").filter(|v| !v.is_null()),
    );
    if em.is_none() && la.is_none() && bo.is_none() {
        return Err("emergency · launcher · bot 중 하나는 있어야 합니다".into());
    }
    for (v, name) in [(em, "emergency"), (la, "launcher"), (bo, "bot")] {
        if let Some(v) = v
            && !(v.is_object() && simple(v))
        {
            return Err(format!("{name} 형식이 틀렸습니다"));
        }
    }
    if serde_json::to_vec(got)
        .map(|b| b.len())
        .unwrap_or(usize::MAX)
        > MAX_SETTINGS
    {
        return Err("설정이 너무 큽니다".into());
    }
    let bo = bo.and_then(Value::as_object).map(tidy_bot).transpose()?;
    let mut n = Map::new();
    let io = |e: std::io::Error| format!("저장 못 함: {e}");
    if let Some(b) = bo {
        write_json(&c.bot_prefs, &b).map_err(io)?;
        n.insert(
            "bot".into(),
            json!(b["allowed_chats"].as_array().map(Vec::len).unwrap_or(0)),
        );
    }
    if let Some(em) = em.and_then(Value::as_object) {
        let em: Map<String, Value> = em
            .iter()
            .filter(|(k, _)| !DROP_KEYS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        n.insert("emergency".into(), json!(em.len()));
        write_json(&c.emergency_prefs, &Value::Object(em)).map_err(io)?;
    }
    if let Some(la) = la.and_then(Value::as_object) {
        let mut la: Map<String, Value> = LAUNCHER_KEYS
            .iter()
            .filter_map(|k| la.get(*k).map(|v| (k.to_string(), v.clone())))
            .collect();
        n.insert("launcher".into(), json!(la.len()));
        // 자료 받는 곳은 서버 것(PUT /api/data-source) — PC 가 보낸 설정으로 지우지 않는다
        let old = read_json(&c.launcher_prefs);
        for k in SERVER_KEYS {
            if let Some(v) = old.get(k) {
                la.insert(k.to_string(), v.clone());
            }
        }
        write_json(&c.launcher_prefs, &Value::Object(la)).map_err(io)?;
    }
    let from: String = from.chars().take(80).collect();
    write_json(&c.meta, &json!({"updated": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), "from": from})).map_err(io)?;
    Ok(Value::Object(n))
}

// ── 기능개선요청 게시판 ──────────────────────────────────────────────

static REQ_LOCK: Mutex<()> = Mutex::new(());

pub fn requests(c: &Conf) -> Vec<Value> {
    let mut v: Vec<Value> = std::fs::read(&c.requests)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    v.sort_by(|a, b| {
        b["at"]
            .as_str()
            .unwrap_or("")
            .cmp(a["at"].as_str().unwrap_or(""))
    });
    v
}

/// 글 하나 올리기 → 그 글
pub fn post_request(c: &Conf, got: &Value, from: &str) -> Result<Value, String> {
    let Some(o) = got.as_object() else {
        return Err("본문은 JSON 객체여야 합니다".into());
    };
    let s = |k: &str, n: usize| {
        o.get(k)
            .map(|v| {
                v.as_str().map(String::from).unwrap_or_else(|| {
                    if v.is_null() {
                        String::new()
                    } else {
                        v.to_string()
                    }
                })
            })
            .unwrap_or_default()
            .trim()
            .chars()
            .take(n)
            .collect::<String>()
    };
    let (title, body, who) = (s("title", 80), s("body", 2000), s("who", 20));
    if title.is_empty() && body.is_empty() {
        return Err("제목이나 내용을 적어 주세요".into());
    }
    let _g = REQ_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all: Vec<Value> = std::fs::read(&c.requests)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let now = chrono::Local::now();
    let item = json!({
        "id": format!("{}-{:03}", now.format("%Y%m%d%H%M%S"), all.len() % 1000),
        "at": now.format("%Y-%m-%d %H:%M").to_string(),
        "title": if title.is_empty() { body.lines().next().unwrap_or("").chars().take(80).collect() } else { title },
        "body": body, "who": who, "from": from.chars().take(40).collect::<String>(),
        "state": "접수", "reply": "",
    });
    all.push(item.clone());
    let skip = all.len().saturating_sub(500);
    let all: Vec<Value> = all.into_iter().skip(skip).collect();
    if let Some(d) = c.requests.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = c.requests.with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &c.requests).map_err(|e| e.to_string())?;
    Ok(item)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// 시험용 설정 — 임시 폴더 하나에 모두
    pub fn conf(tag: &str) -> Conf {
        let d = std::env::temp_dir().join(format!("gnrs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut c = Conf::with(d.clone(), d.clone());
        c.token_file = d.join("server_token.txt");
        c.output = d.join("output");
        c
    }

    #[test]
    fn settings_roundtrip() {
        let c = conf("set");
        assert!(write_settings(&c, &json!({}), "x").is_err());
        assert!(write_settings(&c, &json!({"emergency": [1]}), "x").is_err());
        let n = write_settings(&c, &json!({"emergency": {"a": 1, "preset": 2}, "launcher": {"alert_compact": true, "other": 1}, "bot": {"allowed_chats": ["-100", 5], "send_as": "zz"}}), "pc").unwrap();
        assert_eq!(n, json!({"emergency": 1, "launcher": 1, "bot": 2}));
        let s = read_settings(&c);
        assert_eq!(s["emergency"], json!({"a": 1}));
        assert_eq!(s["launcher"], json!({"alert_compact": true}));
        assert_eq!(s["bot"]["allowed_chats"], json!([-100, 5]));
        assert_eq!(s["bot"]["send_as"], "file");
        assert_eq!(s["meta"]["from"], "pc");
        // 봇 이름이 틀리면 아무것도 안 바뀐다
        assert!(
            write_settings(
                &c,
                &json!({"emergency": {"b": 1}, "bot": {"allowed_chats": ["x"]}}),
                "pc"
            )
            .is_err()
        );
        assert_eq!(read_settings(&c)["emergency"], json!({"a": 1}));
    }

    #[test]
    fn requests_board() {
        let c = conf("req");
        assert!(post_request(&c, &json!({"title": " "}), "h").is_err());
        let a = post_request(&c, &json!({"body": "첫 줄\n둘째"}), "h").unwrap();
        assert_eq!(a["title"], "첫 줄");
        assert_eq!(a["state"], "접수");
        assert_eq!(requests(&c).len(), 1);
    }
}
