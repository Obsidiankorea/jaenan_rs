//! 일일상황보고 아침 자동 — 사람이 [만들기]를 누르지 않아도(사용자 2026-12-12 "06시15분에 게시판 훑어서 자동으로 만들자").
//!
//! - 06:15 부터 5분마다 경남소방 · 행안부 게시판을 본다(그날 06시 기준 글 — 보통 06시 조금 넘어 올라온다).
//!   받은 파일은 `config/daily_src/<yyyymmdd>/` 에 둔다 — PC 앱의 `/api/daily-src` 도 여기서 먼저 준다(같은 파일을 거듭 긁지 않게).
//! - 둘 다 받으면(또는 07:40 이 지나면 있는 것만으로) **06:20 이후** 보고서를 만든다 — 기준 일시 06:00
//!   (머리는 07시 보고, 기온 · 강수량 · 다우지점은 06시 자료). 기상청 06시 현재기온이 아직 없으면 보내지 않고 5분 뒤 다시 만든다.
//! - 만든 파일과 요약(넣은 사건 · 빠진 것 · 📢 알림)을 텔레그램 `daily_chats`(없으면 `allowed_chats`)로 보낸다.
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

async fn tell(app: &Arc<App>, text: &str, files: &[PathBuf]) {
    for cid in chats(app) {
        if files.is_empty() {
            app.bot.say(cid, text).await;
        } else {
            app.bot.preview(cid, files, text).await;
        }
    }
}

/// 다시 만들 일 — [`build`] 의 Err 앞머리
pub const RETRY: &str = "다시:";

/// 06시 자료가 아직 안 올라온 알림인가(temps::merge_notes 의 '모든 시군' 줄)
pub fn not_yet(n: &str) -> bool {
    n.contains("현재기온") && n.contains("모든 시군")
}

/// 한 번 만들기 — 받은 원자료로 일일상황보고(기준 07:00). 보낸 요약을 돌려준다
pub async fn build(app: &Arc<App>, day: NaiveDate) -> Result<String, String> {
    let conf = &app.conf.config;
    let mut a = Map::new();
    a.insert("tm".into(), json!(format!("{}0600", day.format("%Y%m%d"))));
    let mut miss = vec![];
    for (src, k) in [(Src::Fire, "fire_file"), (Src::Mois, "mois_file")] {
        match cached(conf, src, day) {
            Some(p) => {
                a.insert(k.into(), json!(p.to_string_lossy()));
            }
            None => miss.push(src.name()),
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
    let log: Vec<String> = r["log"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let mut cap = format!(
        "📄 일일상황보고 {} 07시 — 자동으로 만들었습니다",
        day.format("%m.%d")
    );
    for l in log
        .iter()
        .filter(|l| l.starts_with("[소방]") || l.starts_with("[행안부]"))
    {
        cap.push_str(&format!("\n· {l}"));
    }
    for l in &ai_note {
        cap.push_str(&format!("\n{l}"));
    }
    if !miss.is_empty() {
        cap.push_str(&format!(
            "\n⚠️ {} 글이 없어 그 칸은 서식 견본 그대로입니다",
            miss.join(" · ")
        ));
    }
    let notes: Vec<&String> = log
        .iter()
        .filter(|l| l.starts_with("📢") || l.starts_with("⚠"))
        .collect();
    for l in notes.iter().take(6) {
        cap.push_str(&format!("\n{l}"));
    }
    cap.push_str("\n조판(쪽 맞춤)은 한글에서 확인해 주세요.");
    let cap: String = cap.chars().take(1000).collect(); // 텔레그램 설명 글 한도(1024)
    tell(app, &cap, &names).await;
    Ok(cap)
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
                // 표지를 먼저 — 만들다 실패해도 같은 날 거듭 보내지 않는다(실패는 알린다)
                let _ = tokio::fs::create_dir_all(dir(&conf, day)).await;
                let _ = tokio::fs::write(done_mark(&conf, day), now.to_string()).await;
                match build(&app, day).await {
                    Ok(_) => tracing::info!("[아침 자동] 일일상황보고 보냄"),
                    Err(e) if e.starts_with(RETRY) => {
                        tracing::info!("[아침 자동] {} — 5분 뒤 다시", &e[RETRY.len()..]);
                        let _ = tokio::fs::remove_file(done_mark(&conf, day)).await;
                        tokio::time::sleep(Duration::from_secs(300)).await;
                    }
                    Err(e) => {
                        tracing::warn!("[아침 자동] 만들지 못함: {e}");
                        tell(
                            &app,
                            &format!("⚠️ 일일상황보고 아침 자동 만들기 실패 — {e}\nPC 앱에서 [만들기]로 만들어 주세요."),
                            &[],
                        )
                        .await;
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
