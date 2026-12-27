//! 텔레그램 명령 봇 — 파이썬 `server/telegram_bot.py` 그대로. AI 없이 정해진 명령만, 허용한 대화방에만.
//!
//! - 토큰: `TELEGRAM_BOT_TOKEN` 또는 `TELEGRAM_TOKEN_FILE`(기본 `/config/telegram_bot_token.txt`). 보이지 않는 글자는 걸러 내고
//!   `숫자:영숫자` 꼴일 때만 쓴다. ⚠️ 토큰은 주소에 들어가므로 오류 글에 주소를 싣지 않는다(종류만)
//! - 받는 길: `telegram_receiver.json` {mode: polling|relay} — 없으면 polling(롱 폴링), 틀리면 닫힘.
//!   relay 는 Hermes 가 `POST /api/bot/update` 로 넘겨준 Update 중 '.' 으로 시작하는 것만(같은 Update 는 한 번만 — sqlite)
//! - 그림은 `/api/run` 과 같은 줄(`Queue::make` — 캐시 · 합치기)로 만든다

use crate::App;
use crate::botcmd;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const OLD_SEC: i64 = 300;
const RELAY_MAX: i64 = 2048;

#[derive(Debug, Default, Clone)]
struct State {
    on: bool,
    username: String,
    error: String,
    since: String,
}

pub struct Bot {
    state: Mutex<State>,
    told: Mutex<HashMap<i64, Instant>>,
    menu: Mutex<Option<String>>,
    relay_lock: Mutex<()>,
    api: String,
    client: reqwest::Client,
}

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.trim().is_empty())
}

/// 토큰 파일 · 환경변수 그대로(걸러 내기 전)
fn raw_token() -> String {
    env("TELEGRAM_BOT_TOKEN").unwrap_or_else(|| {
        std::fs::read(
            env("TELEGRAM_TOKEN_FILE").unwrap_or_else(|| "/config/telegram_bot_token.txt".into()),
        )
        .map(|b| String::from_utf8_lossy(&b).to_string())
        .unwrap_or_default()
    })
}

/// `\d{6,12}:[A-Za-z0-9_-]{30,}` 인가
pub fn token_shape(t: &str) -> bool {
    let Some((a, b)) = t.split_once(':') else {
        return false;
    };
    (6..=12).contains(&a.len())
        && a.bytes().all(|c| c.is_ascii_digit())
        && b.len() >= 30
        && b.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

/// 봇 토큰 — 보이지 않는 글자를 걸러 내고 꼴이 맞을 때만
pub fn token() -> String {
    let t: String = raw_token()
        .chars()
        .filter(|c| c.is_ascii() && (c.is_ascii_alphanumeric() || ":_-".contains(*c)))
        .collect();
    if token_shape(&t) { t } else { String::new() }
}

fn token_problem() -> String {
    if !token().is_empty() || raw_token().trim().is_empty() {
        String::new()
    } else {
        "토큰 형식이 틀렸습니다(숫자:영숫자) — 다시 넣으세요".into()
    }
}

fn dir_of(app: &App) -> PathBuf {
    app.conf
        .bot_prefs
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| app.conf.config.clone())
}

fn seen_path(app: &App) -> PathBuf {
    env("BOT_SEEN_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| dir_of(app).join("bot_seen.json"))
}

fn receiver_path(app: &App) -> PathBuf {
    env("TELEGRAM_RECEIVER_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| dir_of(app).join("telegram_receiver.json"))
}

/// 봇 설정 — 기본값 위에 bot_prefs.json(메시지마다 다시 읽는다)
pub fn prefs(app: &App) -> Value {
    let mut d = json!({"allowed_chats": [], "commands": {}, "forecast_hours": 3, "combo_pages": 1, "combo_theme": "", "alert_wrn": "", "send_as": "file"});
    for (k, v) in crate::store::read_json(&app.conf.bot_prefs) {
        d[k] = v;
    }
    d
}

pub fn allowed_chats(app: &App) -> Vec<i64> {
    prefs(app)["allowed_chats"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

fn is_allowed(p: &Value, cid: i64) -> bool {
    p["allowed_chats"]
        .as_array()
        .is_some_and(|a| a.iter().any(|x| crate::jobs::as_text(x) == cid.to_string()))
}

fn cmd_on(p: &Value, key: &str) -> bool {
    key == "help" || p["commands"][key]["on"].as_bool().unwrap_or(true)
}

/// polling | relay | invalid
pub fn receiver_mode(app: &App) -> String {
    match std::fs::read(receiver_path(app)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "polling".into(),
        Err(_) => "invalid".into(),
        Ok(b) => match serde_json::from_slice::<Value>(&b) {
            Ok(v) => match v["mode"].as_str() {
                Some(m @ ("polling" | "relay")) => m.into(),
                _ => "invalid".into(),
            },
            Err(_) => "invalid".into(),
        },
    }
}

pub fn seen(app: &App) -> Value {
    std::fs::read(seen_path(app))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(json!([]))
}

fn remember_chat(app: &App, chat: &Value, text: &str) {
    let mut all: Vec<Value> = seen(app).as_array().cloned().unwrap_or_default();
    let id = chat["id"].clone();
    let name = chat["title"]
        .as_str()
        .map(String::from)
        .or_else(|| {
            let n: Vec<&str> = [chat["first_name"].as_str(), chat["last_name"].as_str()]
                .into_iter()
                .flatten()
                .filter(|s| !s.is_empty())
                .collect();
            (!n.is_empty()).then(|| n.join(" "))
        })
        .or_else(|| chat["username"].as_str().map(String::from))
        .unwrap_or_default();
    all.retain(|x| x["id"] != id);
    all.insert(0, json!({"id": id, "name": name, "type": chat["type"], "text": text.chars().take(40).collect::<String>(), "at": chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()}));
    all.truncate(20);
    let _ = std::fs::write(
        seen_path(app),
        serde_json::to_vec_pretty(&all).unwrap_or_default(),
    );
}

/// 도움말 — relay 면 '.' 명령으로
pub fn help_text(p: &Value, relay: bool) -> String {
    let mut lines = vec!["🌧️ 경남 기상 봇 — 명령".to_string(), String::new()];
    let table = botcmd::table(p);
    for c in table.iter().filter(|c| c.on) {
        let names: Vec<String> = std::iter::once(c.ko.clone())
            .chain(c.more.iter().cloned())
            .collect();
        if relay {
            let ex: Vec<String> = c
                .usage
                .split('·')
                .map(|x| format!(".{}", x.trim()))
                .collect();
            lines.push(format!(
                ".{} · {} — {}\n   예) {}",
                c.en,
                names
                    .iter()
                    .map(|x| format!(".{x}"))
                    .collect::<Vec<_>>()
                    .join(" · "),
                c.desc,
                ex.join(" · ")
            ));
        } else {
            lines.push(format!(
                "/{} · {} — {}\n   예) {}",
                c.en,
                names.join(" · "),
                c.desc,
                c.usage
            ));
        }
    }
    let first = table
        .iter()
        .find(|c| c.key == "gif")
        .map(|c| c.ko.clone())
        .unwrap_or_else(|| "움짤".into());
    let guide = if relay {
        format!("'.{first}' 처럼 점으로 시작하세요. / 명령과 일반 대화는 Hermes가 받습니다.")
    } else {
        format!("슬래시 없이 '{first}' 처럼 보내도 됩니다.")
    };
    lines.push(String::new());
    lines.push(format!(
        "{guide} 같은 그림은 2분 동안 다시 만들지 않고 그대로 보냅니다."
    ));
    lines.join("\n")
}

/// '/예측@gn_bot 6' · '예측 6' → (키, 인자들)
pub fn parse(text: &str, bot_name: &str, p: &Value) -> Option<(&'static str, Vec<String>)> {
    let t = text.trim();
    let t = t.strip_prefix('/').unwrap_or(t);
    let mut parts = t.split_whitespace();
    let mut first = parts.next()?.to_string();
    if let Some((a, to)) = first.clone().split_once('@') {
        if !bot_name.is_empty() && to.to_lowercase() != bot_name.to_lowercase() {
            return None; // 다른 봇에게 한 명령
        }
        first = a.to_string();
    }
    let key = botcmd::aliases(p).get(&first.to_lowercase()).copied()?;
    Some((key, parts.map(String::from).collect()))
}

const CODE_NAMES: [(&str, &str); 13] = [
    ("W", "강풍"),
    ("R", "호우"),
    ("C", "한파"),
    ("D", "건조"),
    ("O", "해일"),
    ("N", "지진해일"),
    ("V", "풍랑"),
    ("T", "태풍"),
    ("S", "대설"),
    ("Y", "황사"),
    ("H", "폭염"),
    ("F", "안개"),
    ("K", "열대야"),
];

/// '호우,폭염' · 'R,H' → 'R,H'
pub fn alert_codes(t: &str) -> String {
    let mut out: Vec<String> = vec![];
    for x in t
        .replace(['·', ' '], ",")
        .split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
    {
        let c = if x.chars().count() == 1 {
            Some(x.to_uppercase())
        } else {
            CODE_NAMES
                .iter()
                .find(|(_, n)| *n == x.replace("특보", ""))
                .map(|(c, _)| c.to_string())
        };
        if let Some(c) = c
            && !out.contains(&c)
        {
            out.push(c);
        }
    }
    out.join(",")
}

/// 명령 인자 → 작업 인자
pub fn job_args(key: &str, args: &[String], p: &Value) -> Map<String, Value> {
    let mut a = Map::new();
    let strip = |x: &str, cs: &[char]| x.trim_matches(|c| cs.contains(&c)).to_string();
    match key {
        "forecast" => {
            let h = args
                .iter()
                .map(|x| strip(x, &['시', '간', 'h']))
                .find(|x| x == "3" || x == "6")
                .unwrap_or_else(|| crate::jobs::as_text(&p["forecast_hours"]));
            a.insert(
                "hours".into(),
                Value::String(if h.is_empty() { "3".into() } else { h }),
            );
        }
        "combo" => {
            let pg = args
                .iter()
                .map(|x| strip(x, &['장']))
                .find(|x| x == "1" || x == "2")
                .unwrap_or_else(|| crate::jobs::as_text(&p["combo_pages"]));
            a.insert(
                "pages".into(),
                Value::String(if pg.is_empty() { "1".into() } else { pg }),
            );
            let theme = args
                .iter()
                .find_map(|x| match x.as_str() {
                    "어둡게" | "dark" => Some("dark".to_string()),
                    "밝게" | "light" => Some("light".to_string()),
                    _ => None,
                })
                .or_else(|| p["combo_theme"].as_str().map(String::from));
            if let Some(t) = theme.filter(|t| t == "light" || t == "dark") {
                a.insert("theme".into(), t.into());
            }
        }
        "alert" => {
            let w = if args.is_empty() {
                p["alert_wrn"].as_str().unwrap_or("").to_string()
            } else {
                args.join(",")
            };
            if !w.is_empty() {
                a.insert("wrn".into(), alert_codes(&w).into());
            }
            a.insert("include_empty".into(), true.into());
        }
        _ => {}
    }
    if let Some(s) = env("BOT_SAMPLE") {
        a.insert("sample".into(), s.into());
    }
    a
}

/// 정상 message 만 — 꼴이 틀리면 Err
pub fn check_update(u: &Value) -> Result<(), String> {
    let id = u.get("update_id").ok_or("update_id 형식")?;
    if !id.is_i64() || id.as_i64().is_some_and(|n| n < 0) {
        return Err("update_id 형식".into());
    }
    let Some(m) = u.get("message") else {
        return Ok(());
    };
    if !m.is_object() || !m["chat"].is_object() {
        return Err("message/chat 형식".into());
    }
    if !m["chat"]["id"].is_i64() {
        return Err("chat id 형식".into());
    }
    if m.get("text").is_some_and(|t| !t.is_string()) {
        return Err("text 형식".into());
    }
    Ok(())
}

fn mime(path: &Path) -> &'static str {
    crate::routes::mime(&path.to_string_lossy())
}

impl Bot {
    pub fn new() -> Self {
        Bot {
            state: Mutex::default(),
            told: Mutex::default(),
            menu: Mutex::new(None),
            relay_lock: Mutex::new(()),
            api: env("TELEGRAM_API")
                .unwrap_or_else(|| "https://api.telegram.org".into())
                .trim_end_matches('/')
                .to_string(),
            client: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .build()
                .unwrap_or_default(),
        }
    }

    /// 시험용 — 가짜 텔레그램 서버(loopback)로 보내는 봇
    #[cfg(test)]
    pub fn with_api(api: &str) -> Self {
        Bot {
            api: api.into(),
            ..Self::new()
        }
    }

    /// /api/bot · /health 의 봇 상태
    pub fn status(&self, app: &App) -> Value {
        let s = self.state.lock().map(|s| s.clone()).unwrap_or_default();
        let mode = receiver_mode(app);
        let tok = !token().is_empty();
        json!({"on": s.on && mode == "polling", "username": s.username, "error": s.error, "since": s.since, "token_set": tok, "token_problem": token_problem(), "receiver_mode": mode, "relay_ready": mode == "relay" && tok})
    }

    fn set(&self, f: impl FnOnce(&mut State)) {
        if let Ok(mut s) = self.state.lock() {
            f(&mut s);
        }
    }

    /// 텔레그램 API 하나 — 파일이 있으면 multipart. 오류 글에 주소(토큰)를 싣지 않는다
    pub async fn call(
        &self,
        method: &str,
        v: Value,
        files: &[(String, PathBuf)],
        secs: u64,
    ) -> Result<Value, String> {
        let tok = token();
        let url = format!("{}/bot{tok}/{method}", self.api);
        let fail = |e: reqwest::Error| {
            format!(
                "텔레그램 {method} 호출 실패: {}",
                if e.is_connect() {
                    "ConnectionError" // 닿지도 못했다(연결 시간 초과도) — 가지 않은 것이 분명하다
                } else if e.is_timeout() {
                    "Timeout"
                } else {
                    "RequestError"
                }
            )
        };
        let rb = if files.is_empty() {
            self.client
                .post(&url)
                .header("Content-Type", "application/json; charset=utf-8")
                .body(serde_json::to_vec(&v).unwrap_or_default())
        } else {
            let mut rnd = [0u8; 16];
            let _ = getrandom::getrandom(&mut rnd);
            let bd: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
            let mut body: Vec<u8> = vec![];
            for (k, x) in v.as_object().into_iter().flatten() {
                body.extend(
                    format!("--{bd}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n")
                        .as_bytes(),
                );
                body.extend(
                    x.as_str()
                        .map(String::from)
                        .unwrap_or_else(|| x.to_string())
                        .as_bytes(),
                );
                body.extend(b"\r\n");
            }
            for (field, path) in files {
                let data = tokio::fs::read(path)
                    .await
                    .map_err(|e| format!("파일을 못 읽음: {}", e.kind()))?;
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().replace('"', ""))
                    .unwrap_or_default();
                body.extend(format!("--{bd}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\nContent-Type: {}\r\n\r\n", mime(path)).as_bytes());
                body.extend(data);
                body.extend(b"\r\n");
            }
            body.extend(format!("--{bd}--\r\n").as_bytes());
            self.client
                .post(&url)
                .header(
                    "Content-Type",
                    format!("multipart/form-data; boundary={bd}"),
                )
                .body(body)
        };
        let r = rb
            .timeout(Duration::from_secs(secs))
            .send()
            .await
            .map_err(fail)?;
        let st = r.status().as_u16();
        let b = r.bytes().await.map_err(fail)?;
        match serde_json::from_slice::<Value>(&b) {
            Ok(v) => Ok(v),
            Err(_) if st >= 400 => Ok(json!({"ok": false, "description": format!("HTTP {st}")})),
            Err(_) => Err(format!("텔레그램 {method} 답이 JSON 이 아님")),
        }
    }

    pub async fn say(&self, cid: i64, text: &str) -> Value {
        let t: String = text.chars().take(4000).collect();
        self.call("sendMessage", json!({"chat_id": cid, "text": t}), &[], 30)
            .await
            .unwrap_or_else(|e| json!({"ok": false, "description": e}))
    }

    /// 미리보기(사진 · 움짤 — 텔레그램이 다시 압축한다)
    pub async fn preview(&self, cid: i64, files: &[PathBuf], caption: &str) -> Value {
        let r = if files[0]
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gif"))
        {
            self.call(
                "sendAnimation",
                json!({"chat_id": cid.to_string(), "caption": caption}),
                &[("animation".into(), files[0].clone())],
                120,
            )
            .await
        } else if files.len() == 1 {
            self.call(
                "sendPhoto",
                json!({"chat_id": cid.to_string(), "caption": caption}),
                &[("photo".into(), files[0].clone())],
                120,
            )
            .await
        } else {
            let media: Vec<Value> = (0..files.len()).map(|i| if i == 0 { json!({"type": "photo", "media": format!("attach://p{i}"), "caption": caption}) } else { json!({"type": "photo", "media": format!("attach://p{i}")}) }).collect();
            let fs: Vec<(String, PathBuf)> = files
                .iter()
                .enumerate()
                .map(|(i, f)| (format!("p{i}"), f.clone()))
                .collect();
            self.call(
                "sendMediaGroup",
                json!({"chat_id": cid.to_string(), "media": media}),
                &fs,
                120,
            )
            .await
        };
        r.unwrap_or_else(|e| json!({"ok": false, "description": e}))
    }

    /// 원본 파일(문서) — 형식 알아보기를 끈다
    pub(crate) async fn original(&self, cid: i64, files: &[PathBuf], caption: &str) -> Value {
        let r = if files.len() == 1 {
            self.call("sendDocument", json!({"chat_id": cid.to_string(), "caption": caption, "disable_content_type_detection": true}), &[("document".into(), files[0].clone())], 120).await
        } else {
            let n = files.len();
            let media: Vec<Value> = (0..n).map(|i| if i == n - 1 { json!({"type": "document", "media": format!("attach://p{i}"), "disable_content_type_detection": true, "caption": caption}) } else { json!({"type": "document", "media": format!("attach://p{i}"), "disable_content_type_detection": true}) }).collect();
            let fs: Vec<(String, PathBuf)> = files
                .iter()
                .enumerate()
                .map(|(i, f)| (format!("p{i}"), f.clone()))
                .collect();
            self.call(
                "sendMediaGroup",
                json!({"chat_id": cid.to_string(), "media": media}),
                &fs,
                120,
            )
            .await
        };
        r.unwrap_or_else(|e| json!({"ok": false, "description": e}))
    }

    /// 메시지 하나 → 처리했나
    pub async fn received(&self, app: &Arc<App>, u: &Value, relay: bool, bot_name: &str) -> bool {
        let m = &u["message"];
        let chat = &m["chat"];
        let mut text = m["text"].as_str().unwrap_or("").to_string();
        if relay {
            let t = text.trim_start();
            let Some(t) = t.strip_prefix('.') else {
                return false;
            };
            text = t.to_string();
        }
        let Some(cid) = chat["id"].as_i64() else {
            return false;
        };
        let p = prefs(app);
        let parsed = parse(&text, bot_name, &p);
        if !is_allowed(&p, cid) {
            remember_chat(app, chat, &text);
            if parsed.is_some() || chat["type"] == "private" {
                let due = self.told.lock().map(|mut t| {
                    let ok = t
                        .get(&cid)
                        .is_none_or(|x| x.elapsed() > Duration::from_secs(600));
                    if ok {
                        t.insert(cid, Instant::now());
                    }
                    ok
                });
                if due.unwrap_or(false) {
                    self.say(cid, &format!("이 대화방은 아직 허용되지 않았습니다.\nchat_id: {cid}\n\nPC 런처 [⚙ 전체설정 → 연결 프로그램 → 기상 서버 → 서버 명령어 설정]에서 '최근 말 건 대화방'의 이 대화방을 [허용]하세요.")).await;
                }
            }
            return false;
        }
        let Some((key, args)) = parsed else {
            return false;
        };
        if !cmd_on(&p, key) {
            self.say(
                cid,
                "꺼 둔 명령입니다. (PC 런처 [서버 명령어 설정]에서 켭니다)",
            )
            .await;
            return true;
        }
        match key {
            "help" => {
                self.say(cid, &help_text(&p, relay)).await;
                return true;
            }
            "status" => {
                let n = p["allowed_chats"].as_array().map(Vec::len).unwrap_or(0);
                self.say(
                    cid,
                    &format!(
                        "서버 판 {} · {} KST\n허용한 대화방 {n}곳",
                        app.conf.version,
                        chrono::Local::now().format("%Y-%m-%d %H:%M")
                    ),
                )
                .await;
                return true;
            }
            _ => {}
        }
        let (job, name) = if key == "report" {
            match botcmd::pick_report(args.first().map(String::as_str)) {
                Some((j, n)) => (j.to_string(), n.to_string()),
                None => {
                    self.say(cid, &report_list(relay, &args.join(" "))).await;
                    return true;
                }
            }
        } else {
            let c = botcmd::table(&p).into_iter().find(|c| c.key == key);
            (
                c.as_ref().and_then(|c| c.job).unwrap_or(key).to_string(),
                c.map(|c| c.ko).unwrap_or_default(),
            )
        };
        let a = job_args(key, &args, &p);
        let _ = self
            .call(
                "sendChatAction",
                json!({"chat_id": cid, "action": "upload_photo"}),
                &[],
                30,
            )
            .await;
        let wait = self.say(cid, &format!("⏳ {name} 만드는 중…")).await;
        let r = app.queue.make(&job, a).await;
        if let Some(mid) = wait["result"]["message_id"].as_i64() {
            let _ = self
                .call(
                    "deleteMessage",
                    json!({"chat_id": cid, "message_id": mid}),
                    &[],
                    30,
                )
                .await;
        }
        let r = match r {
            Ok(r) => r,
            Err(e) => {
                let why = match e {
                    crate::queue::RunError::Waiting(_) => "WaitingForPublication".to_string(),
                    crate::queue::RunError::NotPorted(w) => format!("NotPorted({w})"),
                    crate::queue::RunError::Failed(_) => "RuntimeError".to_string(),
                };
                self.say(cid, &format!("⚠ {name}을(를) 만들지 못했습니다: {why}"))
                    .await;
                return true;
            }
        };
        let names: Vec<String> = r["names"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        if names.is_empty() {
            self.say(
                cid,
                &format!("{name}: 만들 자료가 없습니다(비가 없거나 기상청 응답 없음)."),
            )
            .await;
            return true;
        }
        let when = r["base"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| chrono::Local::now().format("%Y%m%d%H%M").to_string());
        let mut cap = format!(
            "{name} · {}.{}. {}:{}{}",
            &when[4..6],
            &when[6..8],
            &when[8..10],
            &when[10..12],
            if r["cached"].as_bool() == Some(true) {
                " · 2분 안에 만든 것".to_string()
            } else {
                format!(" · {}초", r["took"])
            }
        );
        if let Some(w) = r["warn"].as_array().filter(|w| !w.is_empty()) {
            cap.push_str(&format!(
                "\n⚠️ 기상청 조회 실패: {} — 확인 필요",
                crate::fetch::warn_line(w)
            ));
        }
        let files: Vec<PathBuf> = names.iter().map(|n| app.conf.output.join(n)).collect();
        let mut how = p["send_as"]
            .as_str()
            .filter(|s| ["file", "preview", "both"].contains(s))
            .unwrap_or("file")
            .to_string();
        if key == "alert" {
            how = "preview".into(); // 특보 지도는 대화창에 사진으로 바로
        }
        if !files.iter().all(|f| {
            f.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("gif"))
        }) {
            how = "file".into(); // 한글 파일은 미리보기가 없다
        }
        let mut res = vec![];
        if how == "preview" || how == "both" {
            res.push(self.preview(cid, &files, &cap).await);
        }
        if how == "file" || how == "both" {
            res.push(
                self.original(
                    cid,
                    &files,
                    &if how == "file" {
                        cap.clone()
                    } else {
                        format!("원본 파일 · {cap}")
                    },
                )
                .await,
            );
        }
        if let Some(bad) = res.iter().find(|s| s["ok"] != true) {
            let d = app.mask(bad["description"].as_str().unwrap_or(""));
            tracing::warn!("[봇] 보내기 실패: {d}");
            self.say(cid, &format!("⚠ 파일을 보내지 못했습니다: {d}"))
                .await;
        }
        true
    }

    /// 명령 메뉴 — 켜 둔 명령만, 바뀌었을 때만 다시 등록
    async fn menu(&self, app: &App) {
        let p = prefs(app);
        let list: Vec<Value> = botcmd::table(&p).iter().filter(|c| c.on).map(|c| json!({"command": c.en, "description": format!("{} — {}", c.ko, c.desc).chars().take(256).collect::<String>()})).collect();
        let print = serde_json::to_string(&list).unwrap_or_default();
        if self.menu.lock().ok().and_then(|m| m.clone()).as_deref() == Some(print.as_str()) {
            return;
        }
        match self
            .call("setMyCommands", json!({"commands": list}), &[], 30)
            .await
        {
            Ok(r) if r["ok"] == true => {
                if let Ok(mut m) = self.menu.lock() {
                    *m = Some(print);
                }
            }
            Ok(r) => tracing::warn!("[봇] 명령 메뉴 등록 실패: {}", r["description"]),
            Err(e) => tracing::warn!("[봇] 명령 메뉴 등록 실패: {e}"),
        }
    }

    /// 롱 폴링 한 판 — 토큰이 안 먹거나 받는 길이 바뀌면 돌아온다
    async fn poll(self: &Arc<Self>, app: &Arc<App>) {
        self.set(|s| {
            s.on = false;
            s.error.clear();
        });
        let me = self
            .call("getMe", json!({}), &[], 15)
            .await
            .unwrap_or_else(|e| json!({"ok": false, "description": e}));
        if me["ok"] != true {
            let e = format!(
                "토큰을 텔레그램이 받지 않았습니다: {}",
                me["description"].as_str().unwrap_or("")
            );
            tracing::warn!("[봇] {e}");
            self.set(|s| s.error = e);
            return;
        }
        let name = me["result"]["username"].as_str().unwrap_or("").to_string();
        if let Ok(mut m) = self.menu.lock() {
            *m = None;
        }
        self.menu(app).await;
        let since = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
        self.set(|s| {
            s.on = true;
            s.username = name.clone();
            s.since = since;
        });
        tracing::info!(
            "[봇] @{name} 켜짐 — 허용한 대화방 {}곳",
            allowed_chats(app).len()
        );
        let tok0 = token();
        let start = chrono::Utc::now().timestamp();
        let mut next: i64 = 0;
        let mut rest = 1u64;
        while receiver_mode(app) == "polling" {
            let r = self
                .call(
                    "getUpdates",
                    json!({"offset": next, "timeout": 50, "allowed_updates": ["message"]}),
                    &[],
                    70,
                )
                .await;
            if receiver_mode(app) != "polling" {
                break; // 롱 폴링 중 받는 길이 바뀌었으면 그 결과도 버린다
            }
            match r {
                Ok(v) if v["ok"] == true => {
                    for u in v["result"].as_array().into_iter().flatten() {
                        let id = u["update_id"].as_i64().unwrap_or(0);
                        next = next.max(id + 1);
                        if u["message"]["date"].as_i64().unwrap_or(0) < start - OLD_SEC
                            || check_update(u).is_err()
                        {
                            continue; // 켜기 전 묵은 명령은 버린다
                        }
                        let (b, a, u, n) = (self.clone(), app.clone(), u.clone(), name.clone());
                        tokio::spawn(async move {
                            b.received(&a, &u, false, &n).await;
                        });
                    }
                    rest = 1;
                    self.set(|s| s.error.clear());
                    self.menu(app).await;
                }
                other => {
                    let e = match other {
                        Ok(v) => v["description"]
                            .as_str()
                            .unwrap_or("getUpdates 실패")
                            .to_string(),
                        Err(e) => e,
                    };
                    let e = app.mask(&e);
                    self.set(|s| s.error = e.clone());
                    if token() != tok0 {
                        tracing::info!("[봇] 토큰이 바뀌어 새 토큰으로 다시 켭니다");
                        break;
                    }
                    tracing::warn!("[봇] 연결 문제 — {rest}초 뒤 다시: {e}");
                    tokio::time::sleep(Duration::from_secs(rest)).await;
                    rest = (rest * 2).min(60);
                }
            }
        }
        self.set(|s| s.on = false);
    }

    /// 켤 때 한 번 — 토큰이 생기면 켜고, 받는 길이 polling 이 아니면 쉰다(서버를 다시 켜지 않아도 된다)
    pub fn start(self: &Arc<Self>, app: Arc<App>) {
        let me = self.clone();
        tokio::spawn(async move {
            let mut said = String::new();
            loop {
                let mode = receiver_mode(&app);
                if mode != "polling" {
                    me.set(|s| {
                        s.on = false;
                        s.error = if mode == "relay" {
                            String::new()
                        } else {
                            "수신 설정 오류(닫힘)".into()
                        };
                    });
                    tokio::time::sleep(Duration::from_secs(20)).await;
                    continue;
                }
                if token().is_empty() {
                    let p = Some(token_problem())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "토큰 없음(config/telegram_bot_token.txt)".into());
                    if said != p {
                        tracing::info!("[봇] {p} — 고쳐지면 켭니다");
                        me.set(|s| {
                            s.on = false;
                            s.error = p.clone();
                        });
                        said = p;
                    }
                    tokio::time::sleep(Duration::from_secs(20)).await;
                    continue;
                }
                said.clear();
                me.poll(&app).await;
                tokio::time::sleep(Duration::from_secs(60)).await;
            }
        });
    }

    /// relay — 같은 Update 는 한 번만(보내기 전에 기록 — at-most-once, 최근 2048건)
    pub async fn relay(self: &Arc<Self>, app: &Arc<App>, u: &Value) -> Result<Value, String> {
        check_update(u)?;
        let text = u["message"]["text"]
            .as_str()
            .unwrap_or("")
            .trim_start()
            .to_string();
        if receiver_mode(app) != "relay" || token().is_empty() || !text.starts_with('.') {
            return Ok(json!({"handled": false, "duplicate": false}));
        }
        let id = u["update_id"].as_i64().unwrap_or(0);
        let db = receiver_path(app)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
            .join("telegram_relay.sqlite3");
        let first = {
            let _g = self
                .relay_lock
                .lock()
                .map_err(|_| "잠금 실패".to_string())?;
            relay_mark(&db, id).map_err(|e| format!("relay 기록 실패: {e}"))?
        };
        if let Some(old) = first {
            return Ok(json!({"handled": old, "duplicate": true}));
        }
        let handled = self.received(app, u, true, "").await;
        {
            let _g = self
                .relay_lock
                .lock()
                .map_err(|_| "잠금 실패".to_string())?;
            let c = rusqlite::Connection::open(&db).map_err(|e| e.to_string())?;
            c.execute(
                "UPDATE updates SET handled = ?1 WHERE update_id = ?2",
                rusqlite::params![handled as i64, id],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(json!({"handled": handled, "duplicate": false}))
    }
}

/// 처음 받은 Update 면 기록하고 None, 받은 적 있으면 Some(처리했나)
fn relay_mark(db: &Path, id: i64) -> rusqlite::Result<Option<bool>> {
    let mut c = rusqlite::Connection::open(db)?;
    c.busy_timeout(Duration::from_secs(30))?;
    c.execute("CREATE TABLE IF NOT EXISTS updates (seq INTEGER PRIMARY KEY AUTOINCREMENT, update_id INTEGER UNIQUE NOT NULL, handled INTEGER NOT NULL)", [])?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let old: Option<i64> = tx
        .query_row(
            "SELECT handled FROM updates WHERE update_id = ?1",
            [id],
            |r| r.get(0),
        )
        .ok();
    if let Some(h) = old {
        return Ok(Some(h != 0));
    }
    tx.execute(
        "INSERT INTO updates (update_id, handled) VALUES (?1, 1)",
        [id],
    )?;
    tx.execute(
        "DELETE FROM updates WHERE seq NOT IN (SELECT seq FROM updates ORDER BY seq DESC LIMIT ?1)",
        [RELAY_MAX],
    )?;
    tx.commit()?;
    Ok(None)
}

fn report_list(relay: bool, unknown: &str) -> String {
    let p = if relay { "." } else { "/" };
    let mut v = vec![];
    if !unknown.is_empty() {
        v.push(format!("'{unknown}' 은(는) 목록에 없습니다."));
    }
    v.push("어떤 보고서를 만들까요? 번호를 붙여 다시 보내세요.".into());
    for (i, (_, n, _)) in botcmd::REPORTS.iter().enumerate() {
        v.push(format!("{}. {n}  —  {p}보고서 {}", i + 1, i + 1));
    }
    v.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_shapes() {
        assert!(token_shape(&format!("123456789:{}", "a".repeat(35))));
        assert!(!token_shape("12345:abc"));
        assert!(!token_shape(&format!("12345a789:{}", "a".repeat(35))));
    }

    #[test]
    fn parsing() {
        let p = json!({"commands": {}});
        assert_eq!(
            parse("/예측@gn_bot 6", "gn_bot", &p),
            Some(("forecast", vec!["6".to_string()]))
        );
        assert_eq!(parse("/예측@other 6", "gn_bot", &p), None);
        assert_eq!(
            parse("종합 2 어둡게", "", &p),
            Some(("combo", vec!["2".into(), "어둡게".into()]))
        );
        assert_eq!(parse("안녕", "", &p), None);
        assert_eq!(parse("/start", "", &p), Some(("help", vec![])));
    }

    #[test]
    fn args() {
        let p =
            json!({"forecast_hours": 6, "combo_pages": 1, "combo_theme": "dark", "alert_wrn": ""});
        assert_eq!(
            Value::Object(job_args("forecast", &[], &p)),
            json!({"hours": "6"})
        );
        assert_eq!(
            Value::Object(job_args("forecast", &["3시간".into()], &p)),
            json!({"hours": "3"})
        );
        assert_eq!(
            Value::Object(job_args("combo", &["2장".into()], &p)),
            json!({"pages": "2", "theme": "dark"})
        );
        assert_eq!(
            Value::Object(job_args("alert", &["호우,폭염특보".into(), "r".into()], &p)),
            json!({"wrn": "R,H", "include_empty": true})
        );
        assert_eq!(alert_codes("호우 · 대설, w"), "R,S,W");
    }

    #[test]
    fn updates() {
        assert!(
            check_update(&json!({"update_id": 1, "message": {"chat": {"id": 5}, "text": "x"}}))
                .is_ok()
        );
        assert!(check_update(&json!({"update_id": 1, "edited_message": {}})).is_ok());
        assert!(check_update(&json!({"update_id": -1})).is_err());
        assert!(check_update(&json!({"update_id": 1, "message": {"chat": {"id": "5"}}})).is_err());
        assert!(
            check_update(&json!({"update_id": 1, "message": {"chat": {"id": 5}, "text": 3}}))
                .is_err()
        );
    }

    #[test]
    fn help_lists_on_commands() {
        let h = help_text(&json!({"commands": {"gif": {"on": false}}}), false);
        assert!(!h.contains("/gif"));
        assert!(h.contains("/help"));
        let r = help_text(&json!({"commands": {}}), true);
        assert!(r.contains(".gif · .움짤"), "{r}");
    }

    #[test]
    fn relay_dedupe() {
        let d = std::env::temp_dir().join(format!("gnrs-relay-{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&d);
        assert_eq!(relay_mark(&d, 7).unwrap(), None);
        assert_eq!(relay_mark(&d, 7).unwrap(), Some(true));
        assert_eq!(relay_mark(&d, 8).unwrap(), None);
    }
}
