//! 일일상황보고 아침 자동 — 사람이 [만들기]를 누르지 않아도(사용자 2026-12-12 "06시15분에 게시판 훑어서 자동으로 만들자").
//!
//! - 06:15 부터 5분마다 경남소방 · 행안부 게시판을 본다(그날 06시 기준 글 — 보통 06시 조금 넘어 올라온다).
//!   받은 파일은 `config/daily_src/<yyyymmdd>/` 에 둔다 — PC 앱의 `/api/daily-src` 도 여기서 먼저 준다(같은 파일을 거듭 긁지 않게).
//! - 둘 다 받으면(또는 07:40 이 지나면 있는 것만으로) **06:20 이후** 보고서를 만든다 — 기준 일시 06:00
//!   (머리는 07시 보고, 기온 · 강수량 · 다우지점은 06시 자료). 기상청 06시 현재기온이 아직 없으면 보내지 않고 5분 뒤 다시 만든다.
//! - 만든 한글 파일을 **문서**로, 요약(못 받은 자료 · 📢 알림 먼저, 넣은 사건 · AI 까닭)을 그 설명 글로 텔레그램 `daily_chats`(없으면 `allowed_chats`)에 보낸다.
//!   텔레그램이 ok 라고 해야 '보냄' 이다 — 아니면 다시(가지 않은 것이 분명할 때만), 그래도 안 되면 글만 보내고 기록에 '보내지 못함 — 까닭' 을 남긴다.
//! - 한 날 한 번 — `done` 표지로 다시 켜져도(배포) 거듭 보내지 않는다. 끄기: `AUTO_DAILY=0`.
//! - 시각 바꾸기: `AUTO_DAILY_FROM`(기본 06:15) · `AUTO_DAILY_BUILD`(06:20) · `AUTO_DAILY_UNTIL`(07:40).
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime};
use jaenan_reports::web::{self, Src};
use serde_json::{Map, Value, json};

use crate::App;

pub fn dir(config: &Path, day: NaiveDate) -> PathBuf {
    config
        .join("daily_src")
        .join(day.format("%Y%m%d").to_string())
}

/// 받아 둔 그날 파일 — `<key>__<원래 이름>`
pub fn cached(config: &Path, src: Src, day: NaiveDate) -> Option<PathBuf> {
    let pre = format!("{}__", src.key());
    std::fs::read_dir(dir(config, day))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(&pre))
        })
}

/// 원래 이름(`<key>__` 뗀 것)
pub fn orig_name(p: &Path) -> String {
    let n = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    n.split_once("__").map(|x| x.1.to_string()).unwrap_or(n)
}

/// 홈페이지에서 받기(받아 둔 것이 있으면 그것) → 파일 자리
pub async fn get(config: &Path, src: Src, day: NaiveDate) -> Result<PathBuf, String> {
    if let Some(p) = cached(config, src, day) {
        return Ok(p);
    }
    // 행안부 첨부는 Content-Disposition 이름이 깨진 글자(0x04 등)라 hyper 가 답을 버린다 — 틀린 머리는 건너뛰게
    let c = reqwest::Client::builder()
        .http1_ignore_invalid_headers_in_responses(true)
        .build()
        .map_err(|_| "연결을 못 만듦".to_string())?;
    let (name, b) = web::fetch(src, day, |u: String| {
        let c = c.clone();
        async move {
            let r = c
                .get(&u)
                .header(reqwest::header::USER_AGENT, "Mozilla/5.0")
                .timeout(Duration::from_secs(30))
                .send()
                .await
                .map_err(|e| format!("홈페이지 응답 없음 — {e}"))?;
            if !r.status().is_success() {
                return Err(format!("홈페이지 답 {}", r.status().as_u16()));
            }
            r.bytes()
                .await
                .map(|b| b.to_vec())
                .map_err(|_| "홈페이지 답을 못 읽음".to_string())
        }
    })
    .await?;
    let d = dir(config, day);
    tokio::fs::create_dir_all(&d)
        .await
        .map_err(|e| e.to_string())?;
    let p = d.join(format!("{}__{}", src.key(), web::safe_name(&name)));
    let tmp = p.with_extension("part");
    tokio::fs::write(&tmp, &b)
        .await
        .map_err(|e| e.to_string())?;
    tokio::fs::rename(&tmp, &p)
        .await
        .map_err(|e| e.to_string())?;
    Ok(p)
}

/// 손으로 올린 파일 — 그날 받아 둔 것(`<key>__*`)을 바꿔 둔다 → 파일 자리. 한글 파일(.hwp · .hwpx)만
pub fn put(
    config: &Path,
    src: Src,
    day: NaiveDate,
    name: &str,
    b: &[u8],
) -> Result<PathBuf, String> {
    let low = name.to_lowercase();
    if !(low.ends_with(".hwp") || low.ends_with(".hwpx")) {
        return Err("한글 파일(.hwp · .hwpx)만 올릴 수 있습니다".into());
    }
    if b.len() < 64 {
        return Err("빈 파일입니다".into());
    }
    let d = dir(config, day);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let p = d.join(format!("{}__{}", src.key(), web::safe_name(name)));
    let tmp = d.join(format!(".{}.part", src.key()));
    std::fs::write(&tmp, b).map_err(|e| e.to_string())?;
    while let Some(old) = cached(config, src, day) {
        std::fs::remove_file(&old).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
    Ok(p)
}

fn at(day: NaiveDate, key: &str, d: &str) -> NaiveDateTime {
    let t = std::env::var(key)
        .ok()
        .and_then(|v| NaiveTime::parse_from_str(v.trim(), "%H:%M").ok())
        .unwrap_or_else(|| NaiveTime::parse_from_str(d, "%H:%M").expect("기본 시각"));
    day.and_time(t)
}

/// 하루 일정 — (보기 시작, 만들기, 끝)
pub fn plan(day: NaiveDate) -> (NaiveDateTime, NaiveDateTime, NaiveDateTime) {
    (
        at(day, "AUTO_DAILY_FROM", "06:15"),
        at(day, "AUTO_DAILY_BUILD", "06:20"),
        at(day, "AUTO_DAILY_UNTIL", "07:40"),
    )
}

/// 지금 할 일
#[derive(Debug, PartialEq)]
pub enum Step {
    /// 이만큼 기다렸다 다시
    Sleep(Duration),
    /// 원자료를 (더) 받아 본다
    Fetch,
    /// 만들어 보낸다(있는 것만으로)
    Build,
}

/// 지금 시각 · 받은 것 · 오늘 이미 했나 → 할 일. 시험하기 쉽게 따로
pub fn step(now: NaiveDateTime, have: usize, done: bool) -> Step {
    let day = now.date();
    let (from, build, until) = plan(day);
    let tomorrow = plan(day.succ_opt().unwrap_or(day)).0;
    let till = |t: NaiveDateTime| Duration::from_secs((t - now).num_seconds().max(30) as u64);
    if done || now >= until + chrono::Duration::minutes(30) {
        return Step::Sleep(till(tomorrow));
    }
    if now < from {
        return Step::Sleep(till(from));
    }
    if have < 2 && now < until {
        return Step::Fetch;
    }
    if now < build {
        return Step::Sleep(till(build));
    }
    Step::Build
}

fn done_mark(config: &Path, day: NaiveDate) -> PathBuf {
    dir(config, day).join("done")
}

/// 보낼 곳 — 봇 설정 `daily_chats`, 없으면 `allowed_chats`
fn chats(app: &App) -> Vec<i64> {
    let p = crate::telegram::prefs(app);
    let v: Vec<i64> = p["daily_chats"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default();
    if v.is_empty() {
        crate::telegram::allowed_chats(app)
    } else {
        v
    }
}

/// 다시 보내 보기 전에 쉬는 시간 — 거절이면 첫째만, 텔레그램에 아예 닿지 않으면(나스의 바깥 연결이 잠깐 끊긴 아침) 셋 다
const AGAIN: [Duration; 3] = if cfg!(test) {
    [Duration::from_millis(10); 3]
} else {
    [
        Duration::from_secs(15),
        Duration::from_secs(120),
        Duration::from_secs(600),
    ]
};

/// 못 보낸 까닭(토큰 · 키는 가린 것)
enum Miss {
    /// 가지 않았다 — 텔레그램이 거절했거나 닿지 않았다
    No(String),
    /// 보냈는데 답이 끊겼다 — 갔을 수도 있으니 다시 보내지 않는다(같은 보고서가 두 번 간다)
    Unsure(String),
}

/// 보내기 — 가지 않은 것이 분명할 때만 다시 보낸다
async fn send<F: Future<Output = Value>>(app: &App, go: impl Fn() -> F) -> Result<(), Miss> {
    let mut i = 0;
    loop {
        let r = go().await;
        if r["ok"] == true {
            return Ok(());
        }
        let why = app.mask(
            r["description"]
                .as_str()
                .unwrap_or("텔레그램이 까닭을 적지 않음"),
        );
        let off = why.ends_with("ConnectionError");
        // 거절은 error_code 가 있는 답이거나 문 앞(HTTP 4xx · 5xx)에서 돌아온 것. 504 는 안에서 늦은 것이라 갔을 수도 있다
        let refused = !r["error_code"].is_null() || (why.starts_with("HTTP ") && why != "HTTP 504");
        if !off && !refused {
            return Err(Miss::Unsure(why));
        }
        if i >= if off { AGAIN.len() } else { 1 } {
            return Err(Miss::No(why));
        }
        tokio::time::sleep(AGAIN[i]).await;
        i += 1;
    }
}

/// 보낸 결과 — 파일까지 닿은 곳 · 글만 닿은 곳 · 갔는지 모르는 곳 · 까닭
#[derive(Debug, Default, PartialEq)]
pub struct Sent {
    file: usize,
    text: usize,
    unsure: usize,
    why: Vec<String>,
}

impl Sent {
    fn failed(&mut self, e: String) {
        if !self.why.contains(&e) {
            self.why.push(e);
        }
    }

    /// 기록 한 줄 — 한 곳에도 닿지 않았으면 '보냄' 이라고 적지 않는다
    fn line(&self) -> String {
        let why = self.why.join(" · ");
        match (self.file, self.text) {
            (f, t) if self.unsure > 0 => format!(
                "일일상황보고 {f}곳 보냄 · {}곳은 답이 끊겨 갔는지 모름(글 {t}곳) — {why}",
                self.unsure
            ),
            (0, 0) => format!("일일상황보고 보내지 못함 — {why}"),
            (0, t) => format!("일일상황보고 파일은 보내지 못함(글만 {t}곳) — {why}"),
            (f, _) if why.is_empty() => format!("일일상황보고 보냄 — {f}곳"),
            (f, t) => format!("일일상황보고 {f}곳 보냄 · 나머지는 보내지 못함(글만 {t}곳) — {why}"),
        }
    }
}

/// 보낼 곳마다 — 파일이 있으면 문서로(한글 파일은 사진 보내기가 받지 않는다), 안 되면 글만이라도
async fn tell(app: &Arc<App>, text: &str, files: &[PathBuf]) -> Sent {
    let mut s = Sent::default();
    let to = chats(app);
    if to.is_empty() {
        s.failed("보낼 대화방이 없음(봇 설정의 허용 대화방)".into());
    }
    for cid in to {
        let mut body = text.to_string();
        if !files.is_empty() {
            let head = match send(app, || app.bot.original(cid, files, text)).await {
                Ok(()) => {
                    s.file += 1;
                    continue;
                }
                Err(Miss::No(e)) => {
                    s.failed(e);
                    "⚠️ 보고서 파일을 보내지 못해 글만 보냅니다 — PC 앱에서 [만들기]로 만들어 주세요"
                }
                Err(Miss::Unsure(e)) => {
                    s.unsure += 1;
                    s.failed(e);
                    "⚠️ 보고서 파일이 갔는지 확인하지 못했습니다 — 바로 위에 파일이 없으면 PC 앱에서 [만들기]로 만들어 주세요"
                }
            };
            body = format!("{head}\n{text}");
        }
        match send(app, || app.bot.say(cid, &body)).await {
            Ok(()) => s.text += 1,
            Err(Miss::No(e) | Miss::Unsure(e)) => s.failed(e),
        }
    }
    s
}

/// 글에 이름을 적는 못 받은 자료 수 — 나머지는 개수만(기상청이 통째로 안 되는 날은 열 가지가 넘는다)
const WARN_NAMES: usize = 5;

/// 텔레그램 설명 글 — 사람이 먼저 봐야 할 것(못 받은 자료 · 없는 원자료 · 알림)을 맨 앞에 둔다.
/// 설명 글은 1000자에서 자르므로(한도 1024) 길면 뒤의 AI 까닭부터 잘린다
fn caption(day: NaiveDate, r: &Value, miss: &[Src], ai_note: &[String]) -> String {
    let lines = |k: &str| -> Vec<&str> {
        r[k].as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect()
    };
    let (facts, mut notes): (Vec<&str>, Vec<&str>) =
        lines("marks").into_iter().partition(|l| l.starts_with('['));
    let gone = |l: &str| l.starts_with("받지 못한 자료");
    let all = lines("notice");
    for l in all
        .iter()
        .filter(|l| gone(l))
        .chain(all.iter().filter(|l| !gone(l)))
    {
        // '… 칸이 비었다 — 기상청 fct_afs_wc 열: …' — 뒤의 열 이름은 고치는 사람 몫이라 글에는 앞말만. 통째로 못 받은 날은 '받지 못한 자료' 에 있다
        let l = match l.split_once(" — 기상청 fct_") {
            Some(_) if all.iter().any(|x| gone(x) && x.contains("중기예보")) => continue,
            Some((a, _)) => a,
            None => l,
        };
        if !notes.contains(&l) {
            notes.push(l);
        }
    }
    let mut v: Vec<String> = vec![];
    if let Some(w) = r["warn"].as_array().filter(|w| !w.is_empty()) {
        let more = match w.len().saturating_sub(WARN_NAMES) {
            0 => String::new(),
            n => format!(" 외 {n}가지"),
        };
        v.push(format!(
            "⚠️ 기상청 조회 실패: {}{more} — 확인 필요",
            crate::fetch::warn_line(&w[..w.len().min(WARN_NAMES)])
        ));
    }
    if miss.contains(&Src::Fire) || notes.iter().any(|l| l.starts_with("⚠️ [소방]")) {
        v.push("⚠️ 소방 자료가 없어 1쪽 사건 표는 예시 그대로입니다(빨간 글씨)".into());
    }
    if miss.contains(&Src::Mois) {
        v.push("⚠️ 행안부 자료가 없어 2쪽 예방활동은 뺐습니다".into());
    }
    for l in notes.iter().take(6) {
        // 한 줄이 길면(시군 이름이 늘어선 알림) 줄인다 — 여섯 줄이 1000자를 다 차지하지 않게. 못 받은 자료 줄은 끝의 '직접 확인하세요' 까지
        let mut s: String = l.chars().take(if gone(l) { 240 } else { 110 }).collect();
        if s.len() < l.len() {
            s.push('…');
        }
        let mark = if l.starts_with("📢") || l.starts_with('⚠') {
            ""
        } else {
            "📢 "
        };
        v.push(format!("{mark}{s}"));
    }
    v.push(format!(
        "📄 일일상황보고 {} 07시 — 자동으로 만들었습니다",
        day.format("%m.%d")
    ));
    v.extend(facts.iter().map(|l| format!("· {l}")));
    v.extend(ai_note.iter().cloned());
    v.push("조판(쪽 맞춤)은 한글에서 확인해 주세요.".into());
    v.join("\n").chars().take(1000).collect()
}

/// 다시 만들 일 — [`build`] 의 Err 앞머리
pub const RETRY: &str = "다시:";

/// 06시 자료가 아직 안 올라온 알림인가(temps::merge_notes 의 '모든 시군' 줄)
pub fn not_yet(n: &str) -> bool {
    n.contains("현재기온") && n.contains("모든 시군")
}

/// 한 번 만들기 — 받은 원자료로 일일상황보고(기준 07:00). 보낸 결과를 돌려준다
pub async fn build(app: &Arc<App>, day: NaiveDate) -> Result<Sent, String> {
    let conf = &app.conf.config;
    let mut a = Map::new();
    a.insert("tm".into(), json!(format!("{}0600", day.format("%Y%m%d"))));
    let mut miss = vec![];
    for (src, k) in [(Src::Fire, "fire_file"), (Src::Mois, "mois_file")] {
        match cached(conf, src, day) {
            Some(p) => {
                a.insert(k.into(), json!(p.to_string_lossy()));
            }
            None => miss.push(src),
        }
    }
    // AI 고르기 · 다듬기(열쇠가 있을 때) — 실패하면 점수 고르기로 만든다
    let mut ai_note: Vec<String> = vec![];
    // 앞서(06시 현재기온 기다리느라 다시 만들 때) 받은 AI 답이 있으면 그것 — 같은 날 AI 를 거듭 부르지 않는다
    let ai_file = dir(conf, day).join("ai.json");
    let saved: Option<Value> = std::fs::read(&ai_file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(v) = &saved {
        a.insert("p1_ai".into(), v["p1_ai"].clone());
        ai_note.extend(
            v["notes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str().map(String::from)),
        );
    } else if let (true, Some(fp)) = (crate::daily_ai::on(), cached(conf, Src::Fire, day)) {
        match jaenan_reports::fire::read(&fp) {
            Ok(m) => match crate::daily_ai::pick(app, day, &m.items, 0).await {
                Ok((picks, usage)) if !picks.is_empty() => {
                    tracing::info!("[아침 자동] AI 고르기 {}줄 · {usage}", picks.len());
                    a.insert(
                        "p1_ai".into(),
                        Value::Array(
                            picks
                                .iter()
                                .map(|p| json!({"key": p.key, "body": p.body}))
                                .collect(),
                        ),
                    );
                    for p in &picks {
                        let it = m.items.iter().find(|i| i.id == p.key);
                        let head = it
                            .map(|i| format!("{} {}", i.time, i.place))
                            .unwrap_or_default();
                        let mut l = format!("🤖 {head} — {}", p.reason);
                        if !p.flags.is_empty() {
                            l.push_str(&format!(" [{}]", p.flags.join(", ")));
                        }
                        if let Some(f) = &p.fixed {
                            l.push_str(&format!(" (AI 글 버림: {f})"));
                        }
                        ai_note.push(l);
                    }
                }
                Ok(_) => {}
                Err(e) => ai_note.push(format!("⚠️ AI 고르기 실패 — 점수 고르기로 만듦: {e}")),
            },
            Err(e) => ai_note.push(format!("⚠️ 소방 파일을 읽지 못함: {e}")),
        }
        if let Some(v) = a.get("p1_ai") {
            let _ = std::fs::write(&ai_file, json!({"p1_ai": v, "notes": ai_note}).to_string());
        }
    }
    let r = app
        .queue
        .make("daily", a)
        .await
        .map_err(|e| format!("{e:?}").chars().take(200).collect::<String>())?;
    // 기상청 06시 현재기온이 아직 안 올라왔으면(18개 시군 모두 대신 채움) 보내지 않고 다시 — 끝 시각까지
    let notice: Vec<String> = r["notice"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(String::from))
        .collect();
    if notice.iter().any(|n| not_yet(n)) && Local::now().naive_local() < plan(day).2 {
        return Err(format!("{RETRY}기상청 06시 현재기온이 아직 없음"));
    }
    let names: Vec<PathBuf> = r["names"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|n| app.conf.output.join(n)))
                .collect()
        })
        .unwrap_or_default();
    if names.is_empty() {
        return Err("보고서 파일이 만들어지지 않음".into());
    }
    Ok(tell(app, &caption(day, &r, &miss, &ai_note), &names).await)
}

/// 매일 아침 — main 이 띄운다
pub async fn run(app: Arc<App>) {
    if std::env::var("AUTO_DAILY").is_ok_and(|v| v.trim() == "0") {
        return;
    }
    let conf = app.conf.config.clone();
    let mut told_src: Option<NaiveDate> = None;
    loop {
        let now = Local::now().naive_local();
        let day = now.date();
        let have = [Src::Fire, Src::Mois]
            .iter()
            .filter(|s| cached(&conf, **s, day).is_some())
            .count();
        let done = done_mark(&conf, day).exists();
        match step(now, have, done) {
            Step::Sleep(d) => tokio::time::sleep(d.min(Duration::from_secs(3600))).await,
            Step::Fetch => {
                let mut got = vec![];
                for src in [Src::Fire, Src::Mois] {
                    match get(&conf, src, day).await {
                        Ok(p) => got.push(format!("{} {}", src.name(), orig_name(&p))),
                        Err(e) => tracing::info!("[아침 자동] {} — {e}", src.name()),
                    }
                }
                if got.len() == 2 && told_src != Some(day) {
                    told_src = Some(day);
                    tracing::info!("[아침 자동] 원자료 둘 다 받음 — {}", got.join(" · "));
                }
                tokio::time::sleep(Duration::from_secs(300)).await;
            }
            Step::Build => {
                // 만들기부터 보내기까지 /health 의 busy 에 센다 — 보내는(다시 보내기를 기다리는) 사이에 배포가 서버를 갈아 끼우지 않게
                let held = app.queue.hold();
                // 표지를 먼저 — 만들다 실패해도 같은 날 거듭 보내지 않는다(실패는 알린다)
                let _ = tokio::fs::create_dir_all(dir(&conf, day)).await;
                let _ = tokio::fs::write(done_mark(&conf, day), now.to_string()).await;
                match build(&app, day).await {
                    Ok(s) if s.why.is_empty() => tracing::info!("[아침 자동] {}", s.line()),
                    Ok(s) => tracing::warn!("[아침 자동] {}", s.line()),
                    Err(e) if e.starts_with(RETRY) => {
                        tracing::info!("[아침 자동] {} — 5분 뒤 다시", &e[RETRY.len()..]);
                        let _ = tokio::fs::remove_file(done_mark(&conf, day)).await;
                        drop(held);
                        tokio::time::sleep(Duration::from_secs(300)).await;
                    }
                    Err(e) => {
                        tracing::warn!("[아침 자동] 만들지 못함: {e}");
                        let s = tell(
                            &app,
                            &format!("⚠️ 일일상황보고 아침 자동 만들기 실패 — {e}\nPC 앱에서 [만들기]로 만들어 주세요."),
                            &[],
                        )
                        .await;
                        if !s.why.is_empty() {
                            tracing::warn!(
                                "[아침 자동] 만들기 실패 알림도 보내지 못함 — {}",
                                s.why.join(" · ")
                            );
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 14)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    #[test]
    fn 하루_차례() {
        assert!(matches!(step(t(5, 0), 0, false), Step::Sleep(d) if d.as_secs() == 75 * 60));
        assert_eq!(step(t(6, 15), 0, false), Step::Fetch);
        assert_eq!(
            step(t(6, 30), 1, false),
            Step::Fetch,
            "하나만 받음 — 더 본다"
        );
        assert!(
            matches!(step(t(6, 16), 2, false), Step::Sleep(d) if d.as_secs() == 4 * 60),
            "둘 다 받음 — 06:20 까지 기다림"
        );
        assert_eq!(step(t(6, 20), 2, false), Step::Build);
        assert_eq!(
            step(t(7, 20), 1, false),
            Step::Fetch,
            "07:40 까지는 더 본다"
        );
        assert_eq!(step(t(7, 41), 1, false), Step::Build, "있는 것만으로");
        assert!(
            matches!(step(t(6, 30), 2, true), Step::Sleep(_)),
            "오늘은 했다"
        );
        assert!(
            matches!(step(t(9, 0), 0, false), Step::Sleep(_)),
            "늦게 켜지면 내일"
        );
        assert!(not_yet(
            "현재기온 18개 시군 대표지점 자료 없음 — 모든 시군이라 기상청 현재 자료가 아직 안 올라왔을 수 있습니다"
        ));
    }
}

#[cfg(test)]
mod telegram {
    //! 보내기 — 가짜 텔레그램 서버(loopback)로만. 진짜 텔레그램 · 기상청은 부르지 않는다
    use super::*;
    use axum::{Router, body::Bytes, extract::Path as P, extract::State, routing::post};
    use std::sync::Mutex;

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 14).unwrap()
    }

    /// 가짜 서버 — 받은 것(메서드, 본문)을 적고, `bad` 에 든 메서드는 거절한다('!메서드' 는 받고 나서 답 없이 끊는다)
    struct Fake {
        got: Mutex<Vec<(String, String)>>,
        bad: Vec<&'static str>,
    }
    impl Fake {
        fn methods(&self) -> Vec<String> {
            self.got
                .lock()
                .unwrap()
                .iter()
                .map(|x| x.0.clone())
                .collect()
        }
        fn body(&self, i: usize) -> String {
            self.got.lock().unwrap()[i].1.clone()
        }
    }

    async fn answer(
        State(f): State<Arc<Fake>>,
        P((_, method)): P<(String, String)>,
        b: Bytes,
    ) -> String {
        let bad = f.bad.contains(&method.as_str());
        f.got
            .lock()
            .unwrap()
            .push((method.clone(), String::from_utf8_lossy(&b).to_string()));
        assert!(
            !f.bad
                .iter()
                .any(|m| m.strip_prefix('!') == Some(method.as_str())),
            "(시험) 받고 나서 답 없이 끊는다"
        );
        if bad {
            // 실제 꼴 + 주소가 섞여 오더라도 토큰이 기록에 남지 않는지 보려고
            let tok = format!("123456789:{}", "A".repeat(35));
            return json!({"ok": false, "error_code": 400, "description": format!("Bad Request: 거절 /bot{tok}/{method}")}).to_string();
        }
        json!({"ok": true, "result": {"message_id": 1}}).to_string()
    }

    async fn app(tag: &str, chats: Value, bad: &[&'static str]) -> (Arc<App>, Arc<Fake>) {
        let f = Arc::new(Fake {
            got: Mutex::default(),
            bad: bad.to_vec(),
        });
        let r = Router::new()
            .route("/{bot}/{method}", post(answer))
            .with_state(f.clone());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
        let c = crate::store::tests::conf(tag);
        std::fs::write(&c.bot_prefs, json!({"allowed_chats": chats}).to_string()).unwrap();
        let mut a = App::new(
            c,
            crate::keys::Keys::default(),
            tokio::runtime::Handle::current(),
        );
        Arc::get_mut(&mut a).unwrap().bot = Arc::new(crate::telegram::Bot::with_api(&api));
        (a, f)
    }

    fn hwpx(a: &App) -> Vec<PathBuf> {
        std::fs::create_dir_all(&a.conf.output).unwrap();
        let p = a.conf.output.join("일일상황보고.hwpx");
        std::fs::write(&p, b"PK-hwpx").unwrap();
        vec![p]
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn 한글은_사진이_아니라_문서로_보낸다() {
        let (a, f) = app("tg-ok", json!([5, -7]), &[]).await;
        let s = tell(&a, "요약 글", &hwpx(&a)).await;
        assert_eq!(f.methods(), ["sendDocument", "sendDocument"]);
        let b = f.body(0);
        assert!(b.contains("name=\"document\"; filename=\"일일상황보고.hwpx\""));
        assert!(b.contains("요약 글") && b.contains("PK-hwpx"));
        assert_eq!(s.line(), "일일상황보고 보냄 — 2곳");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn 파일이_거절되면_글만이라도_보낸다() {
        let (a, f) = app("tg-text", json!([5]), &["sendDocument"]).await;
        let s = tell(&a, "요약 글", &hwpx(&a)).await;
        assert_eq!(f.methods(), ["sendDocument", "sendDocument", "sendMessage"]);
        let b = f.body(2);
        assert!(b.contains("글만 보냅니다") && b.contains("요약 글"), "{b}");
        let l = s.line();
        assert!(
            l.starts_with("일일상황보고 파일은 보내지 못함(글만 1곳) — Bad Request: 거절"),
            "{l}"
        );
        assert!(!l.contains("AAAA"), "토큰이 남았다: {l}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn 한_곳에도_못_보내면_보냄이라고_적지_않는다() {
        let (a, f) = app("tg-none", json!([5]), &["sendDocument", "sendMessage"]).await;
        let s = tell(&a, "요약 글", &hwpx(&a)).await;
        assert_eq!(f.methods().len(), 4, "두 번씩만 해 본다");
        assert!(s.line().starts_with("일일상황보고 보내지 못함 — "));
        assert!(!s.why.is_empty());
        // 보낼 곳이 없어도
        let (a, f) = app("tg-nochat", json!([]), &[]).await;
        let s = tell(&a, "요약 글", &hwpx(&a)).await;
        assert!(f.methods().is_empty());
        assert!(
            s.line().contains("보내지 못함 — 보낼 대화방이 없음"),
            "{}",
            s.line()
        );
    }

    /// 텔레그램이 받았는데 답만 끊긴 것 — 다시 보내면 같은 보고서가 두 번 간다
    #[tokio::test(flavor = "multi_thread")]
    async fn 답만_끊기면_다시_보내지_않는다() {
        let (a, f) = app("tg-cut", json!([5]), &["!sendDocument"]).await;
        let s = tell(&a, "요약 글", &hwpx(&a)).await;
        assert_eq!(
            f.methods(),
            ["sendDocument", "sendMessage"],
            "파일은 한 번만"
        );
        let b = f.body(1);
        assert!(
            b.contains("갔는지 확인하지 못했습니다") && !b.contains("글만 보냅니다"),
            "{b}"
        );
        assert!(
            s.line()
                .starts_with("일일상황보고 0곳 보냄 · 1곳은 답이 끊겨 갔는지 모름(글 1곳) — "),
            "{}",
            s.line()
        );
    }

    /// 아예 닿지 않으면 가지 않은 것이 분명하다 — 늦게라도 몇 번 더
    #[tokio::test(flavor = "multi_thread")]
    async fn 닿지_않으면_여러_번_다시_보낸다() {
        let (a, _) = app("tg-off", json!([5]), &[]).await;
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = format!("http://{}", l.local_addr().unwrap());
        drop(l); // 듣는 것이 없는 자리
        let bot = crate::telegram::Bot::with_api(&api);
        let n = std::sync::atomic::AtomicUsize::new(0);
        let r = send(&a, || {
            n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            bot.say(5, "글")
        })
        .await;
        assert!(matches!(r, Err(Miss::No(w)) if w.ends_with("ConnectionError")));
        assert_eq!(n.into_inner(), 1 + AGAIN.len());
    }

    #[test]
    fn 보내는_동안은_바쁘다고_센다() {
        let q = |a: &App| a.queue.busy.load(std::sync::atomic::Ordering::SeqCst);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let a = App::new(
            crate::store::tests::conf("tg-busy"),
            crate::keys::Keys::default(),
            rt.handle().clone(),
        );
        let held = a.queue.hold();
        assert_eq!(q(&a), 1);
        drop(held);
        assert_eq!(q(&a), 0);
    }

    /// 기상청이 통째로 안 되는 날 — 못 받은 자료 줄은 끝까지, 기상청 열 이름은 싣지 않는다
    #[test]
    fn 못_받은_자료_줄은_알림_맨_앞에_끝까지() {
        let gone = "받지 못한 자료 — 기상특보 · 통보문 · 예상 강수량 · 현재기온 · 오늘 기온 · 내일 기온 · 오늘 파고 · 내일 파고 · 단기예보 날씨 · 중기예보 날씨 · 4일째 날씨 · 행안부 일일상황 · 강수량. 보고서의 빨간 글씨 칸을 직접 확인하세요";
        let col = "중기예보 기온 칸이 비었다 — 기상청 fct_afs_wc 열: 11H20301 응답 없음";
        let r = json!({"warn": [], "notice": [col, gone], "marks": []});
        let c = caption(day(), &r, &[], &[]);
        assert_eq!(c.lines().next().unwrap(), format!("📢 {gone}"));
        assert!(!c.contains("fct_afs") && !c.contains("칸이 비었다"), "{c}");
        // 그 칸만 빈 날(기상청이 열을 바꾼 날)은 앞말만
        let r = json!({"warn": [], "notice": [col], "marks": []});
        let c = caption(day(), &r, &[], &[]);
        assert_eq!(c.lines().next().unwrap(), "📢 중기예보 기온 칸이 비었다");
    }

    #[test]
    fn 자료가_다_있는_날의_글은_그대로() {
        let r = json!({"warn": [], "notice": [], "marks": ["[소방] a.hwpx — 상황처리 9건 · 사건 · 사고 4건 넣음", "[행안부] b.hwpx — 대처상황 2개 · 주요 사고 1건"]});
        assert_eq!(
            caption(day(), &r, &[], &["🤖 05:10 창원 — 인명피해".into()]),
            "📄 일일상황보고 12.14 07시 — 자동으로 만들었습니다\n\
             · [소방] a.hwpx — 상황처리 9건 · 사건 · 사고 4건 넣음\n\
             · [행안부] b.hwpx — 대처상황 2개 · 주요 사고 1건\n\
             🤖 05:10 창원 — 인명피해\n\
             조판(쪽 맞춤)은 한글에서 확인해 주세요."
        );
    }

    #[test]
    fn 못_받은_자료와_알림은_맨_앞에_있고_잘려도_남는다() {
        let names = [
            "기상특보",
            "통보문",
            "단기예보",
            "중기예보",
            "현재기온",
            "파고",
            "강수량",
        ];
        let warn: Vec<Value> = names
            .iter()
            .map(|n| json!({"label": n, "fail": 2, "total": 2}))
            .collect();
        let r = json!({
            "warn": warn,
            "notice": [format!("현재기온 18개 시군 자료 없음: {}", "창원(155) · ".repeat(40))],
            "marks": ["⚠️ [행안부] b.hwpx 을 읽지 못했습니다: x"],
        });
        let ai: Vec<String> = (0..30)
            .map(|i| format!("🤖 {i} — {}", "까닭 ".repeat(20)))
            .collect();
        let c = caption(day(), &r, &[Src::Fire, Src::Mois], &ai);
        assert_eq!(c.chars().count(), 1000);
        let l: Vec<&str> = c.lines().collect();
        assert_eq!(
            l[0],
            "⚠️ 기상청 조회 실패: 기상특보 2/2번(못 받음) · 통보문 2/2번(못 받음) · 단기예보 2/2번(못 받음) · 중기예보 2/2번(못 받음) · 현재기온 2/2번(못 받음) 외 2가지 — 확인 필요"
        );
        assert_eq!(
            l[1],
            "⚠️ 소방 자료가 없어 1쪽 사건 표는 예시 그대로입니다(빨간 글씨)"
        );
        assert_eq!(l[2], "⚠️ 행안부 자료가 없어 2쪽 예방활동은 뺐습니다");
        assert_eq!(l[3], "⚠️ [행안부] b.hwpx 을 읽지 못했습니다: x");
        assert!(
            l[4].starts_with("📢 현재기온 18개 시군 자료 없음") && l[4].ends_with('…'),
            "{}",
            l[4]
        );
        assert!(l[5].starts_with("📄 일일상황보고 12.14 07시"), "{}", l[5]);
    }

    /// 끝까지 — 기상청이 모두 실패하고 원자료도 없는 날. 만든 한글이 문서로 가고, 글 첫머리에 못 받은 자료가 있다
    #[tokio::test(flavor = "multi_thread")]
    async fn 기상청이_안_되는_날도_문서로_가고_첫_줄에_알린다() {
        let fake = Router::new().fallback(|| async {
            (
                axum::http::StatusCode::BAD_GATEWAY,
                [("X-GN-Kma-Fail", "1")],
                "fail",
            )
        });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gn = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
        let (a0, f) = app("tg-build", json!([5]), &[]).await;
        let mut c = (*a0.conf).clone();
        c.root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."); // 저장소 뿌리(template/)
        let mut a = App::new(
            c,
            crate::keys::Keys::from_pairs(&[("GN_URL", &gn), ("GN_API_KEY", "gk")]),
            tokio::runtime::Handle::current(),
        );
        Arc::get_mut(&mut a).unwrap().bot = a0.bot.clone();
        let t = std::time::Instant::now();
        let s = build(&a, day()).await.unwrap();
        println!("{:?} · {}", t.elapsed(), s.line());
        assert_eq!(f.methods(), ["sendDocument"], "{}", s.line());
        let b = f.body(0);
        let cap = b.split("📄 일일상황보고 12.14 07시").next().unwrap();
        println!("{cap}");
        assert!(cap.contains("⚠️ 기상청 조회 실패: "), "{cap}");
        assert!(cap.contains("소방 자료가 없어 1쪽 사건 표는 예시 그대로입니다"));
        assert!(b.contains(".hwpx\""));
    }
}

/// 손으로만 — 받아 둔 진짜 파일로 1 · 2쪽 꾸리기(FIRE_FILE · MOIS_FILE 를 daily_src 아래로 복사해서)
#[cfg(test)]
mod real {
    #[test]
    #[ignore]
    fn 진짜_파일로_1_2쪽() {
        let d = std::env::temp_dir().join("daily_src/20261211");
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("fire__f.hwpx");
        let m = d.join("mois__m.hwpx");
        std::fs::copy(std::env::var("FIRE_FILE").unwrap(), &f).unwrap();
        std::fs::copy(std::env::var("MOIS_FILE").unwrap(), &m).unwrap();
        let mut o = crate::jobs::Outcome::default();
        let p1 = crate::jobs::daily_page1(f.to_str().unwrap(), None, None, &mut o).unwrap();
        let p2 = crate::jobs::daily_page2(
            m.to_str().unwrap(),
            "202612110700",
            &Default::default(),
            (None, None, None),
            &mut o,
        )
        .unwrap();
        println!("{:#?}", o.log);
        assert!(!p1.rows.is_empty() && !p2.blocks.is_empty());
    }
}
