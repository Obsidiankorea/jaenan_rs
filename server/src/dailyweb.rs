//! 일일상황보고 — 웹 보고서 창(서버판)의 소방 · 행안부 원자료 고르기(사용자 2026-12-13).
//!
//! - [만들기] → 「올라왔는지 확인하고 만들까요?」 → 1분마다 `원자료`(그날 받아 둔 것, 없으면 홈페이지에서 받아 봄)
//!   → 하나라도 나오면 고르기 창(PC 와 같은 `dailyDlg`). 손으로 파일을 올릴 수도 있다(`원자료올리기`).
//! - 받아 둔 곳은 아침 자동과 같은 `config/daily_src/<yyyymmdd>/<fire|mois>__<원래 이름>` — 올린 파일은 그날 것을 바꾼다.
//! - 고른 것은 옵션(ui_prefs — p1_fire · p1_pick · p2_mois · p2_pick_b · p2_pick_a), 만들 때 [`args`] 가 작업 인자로 옮긴다.
//!   그날 고른 것이 없으면 받아 둔 파일(+ 아침 자동 AI 줄)로.
use crate::App;
use crate::autodaily;
use jaenan_reports::web::{Src, for_day};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.trim().to_string(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

fn arg(a: &[Value], i: usize) -> &Value {
    a.get(i).unwrap_or(&Value::Null)
}

fn day_of(v: &Value) -> Result<chrono::NaiveDate, String> {
    chrono::NaiveDate::parse_from_str(&s(v), "%Y%m%d").map_err(|_| "날짜는 yyyymmdd".into())
}

fn src_of(k: &str) -> Src {
    if k.starts_with("소방") || k == "fire" {
        Src::Fire
    } else {
        Src::Mois
    }
}

/// 받아 둔 곳 안의 파일인가(밖이나 `..` 은 안 읽는다)
fn inside(config: &Path, p: &Path) -> bool {
    p.starts_with(config.join("daily_src"))
        && !p
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        && p.is_file()
}

fn path_s(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

/// 그날 한 곳 — 받아 둔 것, 없고 `fetch` 면 홈페이지에서 받아 봄
async fn one(config: &Path, src: Src, day: chrono::NaiveDate, fetch: bool) -> Value {
    let got = match autodaily::cached(config, src, day) {
        Some(p) => Ok(p),
        None if fetch => autodaily::get(config, src, day).await,
        None => Err("아직 받아 둔 것이 없습니다".into()),
    };
    match got {
        Ok(p) => json!({"ok": true, "path": path_s(&p), "name": autodaily::orig_name(&p)}),
        Err(e) => json!({"ok": false, "wait": e}),
    }
}

/// `opt_daily` 판의 웹 차례 — PC 앱(app/src/panels.rs)과 같은 이름 · 같은 답 꼴. 모르는 이름이면 None(→ 읽기 · 저장)
pub async fn verb(app: &Arc<App>, f: &str, a: &[Value]) -> Option<Result<Value, String>> {
    let config = app.conf.config.clone();
    Some(match f {
        // 그날 받아 둔 파일 자리(없으면 "")
        "소방찾기" | "행안부찾기" => day_of(arg(a, 0)).map(|d| {
            json!(
                autodaily::cached(&config, src_of(f), d)
                    .map(|p| path_s(&p))
                    .unwrap_or_default()
            )
        }),
        // 홈페이지에서 받기(받아 둔 것이 있으면 그것)
        "소방받기" | "행안부받기" => match day_of(arg(a, 0)) {
            Ok(d) => autodaily::get(&config, src_of(f), d)
                .await
                .map(|p| json!(path_s(&p))),
            Err(e) => Err(e),
        },
        // 올라왔나 — [만들기] 앞 기다리기 창이 1분마다. 인자: yyyymmdd, 행안부도 보나(2쪽 켬)
        "원자료" => match day_of(arg(a, 0)) {
            Ok(d) => {
                let fire = one(&config, Src::Fire, d, true).await;
                let mois = if arg(a, 1).as_bool() == Some(false) {
                    Value::Null
                } else {
                    one(&config, Src::Mois, d, true).await
                };
                Ok(
                    json!({"fire": fire, "mois": mois, "at": chrono::Local::now().format("%H:%M").to_string()}),
                )
            }
            Err(e) => Err(e),
        },
        // 손으로 올리기 — 인자: fire|mois, yyyymmdd, 조각 번호, 조각 수, base64, 원래 이름. 다 오면 {done, path}
        "원자료올리기" => upload(&config, a),
        // 🤖 AI 고르기 · 다듬기 — 고른 소방 파일(받아 둔 곳 안)
        "AI고르기" => {
            let p = PathBuf::from(s(arg(a, 0)));
            if !inside(&config, &p) {
                Err("받아 둔 곳 밖의 파일은 읽지 않습니다".into())
            } else {
                crate::daily_ai::pick_file(app, &p).await
            }
        }
        // 🤖 2쪽 AI 다듬기 — 고른 행안부 파일
        "AI다듬기" => {
            let p = PathBuf::from(s(arg(a, 0)));
            if !inside(&config, &p) {
                Err("받아 둔 곳 밖의 파일은 읽지 않습니다".into())
            } else {
                crate::daily_ai::polish_mois_file(app, &p).await
            }
        }
        // 고르기 목록
        "소방" | "행안부" => {
            let p = PathBuf::from(s(arg(a, 0)));
            if !inside(&config, &p) {
                Err(
                    "받아 둔 곳 밖의 파일은 읽지 않습니다 — [홈페이지에서 받기] 또는 [파일 올리기]"
                        .into(),
                )
            } else {
                let fire = f == "소방";
                tokio::task::spawn_blocking(move || {
                    if fire {
                        jaenan_reports::daily_fire_json(&p)
                    } else {
                        jaenan_reports::daily_mois_json(&p)
                    }
                })
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r)
            }
        }
        // 고르기 창 오른쪽 — 고른 대로 서식 1쪽 표 · 2쪽(날씨 칸은 견본)
        "미리보기" => {
            let mut p = crate::ui::prefs_pub(app);
            if let Some(o) = arg(a, 0).as_object() {
                p.extend(o.clone());
            }
            let tm = s(arg(a, 1));
            let conf = app.conf.clone();
            tokio::task::spawn_blocking(move || preview(&conf, &p, &tm))
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r)
        }
        _ => return None,
    })
}

fn preview(conf: &crate::conf::Conf, p: &Map<String, Value>, tm: &str) -> Result<Value, String> {
    let mut o = crate::jobs::Outcome::default();
    let st = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let f1 = st("p1_fire");
    let p1 = if f1.is_empty() {
        None
    } else {
        crate::jobs::daily_page1(&f1, p.get("p1_ai"), p.get("p1_pick"), &mut o)
    };
    let f2 = st("p2_mois");
    let p2 = if f2.is_empty() {
        None
    } else {
        let mut lp = crate::store::launcher(conf);
        for (k, v) in train(p, tm) {
            lp.insert(k.into(), v);
        }
        if let Some(x) = p.get("p2_ai").filter(|x| x.is_object()) {
            lp.insert("p2_ai".into(), x.clone());
        }
        crate::jobs::daily_page2(
            &f2,
            tm,
            &lp,
            (p.get("p2_pick_b"), p.get("p2_pick_a"), p.get("p2_pick_x")),
            &mut o,
        )
    };
    let tpl = jaenan_reports::tpl(
        &conf.root,
        jaenan_reports::template_of("daily").ok_or("일일상황보고 서식이 없습니다")?,
    );
    let rows = jaenan_core::rain::rows_opt(
        p.get("rain1").and_then(Value::as_str),
        p.get("rain2").and_then(Value::as_str),
    );
    jaenan_reports::daily_preview(&tpl, p1.as_ref(), p2.as_ref(), rows.as_deref())
        .map(|pages| json!({"pages": pages, "log": o.log}))
}

fn upload(config: &Path, a: &[Value]) -> Result<Value, String> {
    use base64::Engine;
    let k = s(arg(a, 0));
    if k != "fire" && k != "mois" {
        return Err("fire 나 mois".into());
    }
    let day = day_of(arg(a, 1))?;
    let i = arg(a, 2).as_u64().unwrap_or(0) as usize;
    let n = arg(a, 3).as_u64().unwrap_or(0) as usize;
    if n == 0 || i >= n || n > 40 {
        return Err("조각 번호가 맞지 않습니다".into());
    }
    let part = base64::engine::general_purpose::STANDARD
        .decode(s(arg(a, 4)))
        .map_err(|_| "조각이 base64 가 아닙니다".to_string())?;
    let d = autodaily::dir(config, day);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let up = d.join(format!(".up_{k}"));
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(i > 0)
            .write(true)
            .truncate(i == 0)
            .open(&up)
            .map_err(|e| e.to_string())?;
        f.write_all(&part).map_err(|e| e.to_string())?;
    }
    if i + 1 < n {
        return Ok(json!({"done": false}));
    }
    let b = std::fs::read(&up).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&up);
    let name = s(arg(a, 5));
    let p = autodaily::put(config, src_of(&k), day, &name, &b)?;
    tracing::info!(
        "[일일상황보고] 손으로 올림 {k} {} — {}",
        day,
        autodaily::orig_name(&p)
    );
    Ok(json!({"done": true, "path": path_s(&p), "name": autodaily::orig_name(&p)}))
}

/// 2쪽 훈련 줄 · 기타(옵션 판) — 빈 칸은 빼고. 훈련 시군은 적은 그날 보고에만(다음 날은 요일 차례로)
fn train(p: &Map<String, Value>, tm: &str) -> Vec<(&'static str, Value)> {
    let t6 = jaenan_core::dates::daily_tm(tm);
    let mut out: Vec<(&str, Value)> = ["p2_ndms_kind", "p2_ndms_time", "p2_etc"]
        .into_iter()
        .filter_map(|k| p.get(k).map(|v| (k, v.clone())))
        .filter(|(_, v)| v.as_str().is_some_and(|x| !x.trim().is_empty()))
        .collect();
    if let Some(v) = jaenan_ui::opts::day_value(p, "p2_ndms_sigun", "p2_ndms_day", &t6) {
        out.push(("p2_ndms_sigun", v.into()));
    }
    out
}

/// [만들기] 작업 인자 — 그날 고른 것(옵션)이 있으면 그것, 없으면 받아 둔 파일(+ 아침 자동 AI 줄). 무엇을 썼나 한 줄
pub fn args(config: &Path, p: &Map<String, Value>, dt: &str, a: &mut Map<String, Value>) -> String {
    let t6 = jaenan_core::dates::daily_tm(dt);
    let Ok(day) = chrono::NaiveDate::parse_from_str(t6.get(..8).unwrap_or(""), "%Y%m%d") else {
        return String::new();
    };
    let st = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    // 고르기 창에서 이 보고일로 고른 것 — 다른 날 파일을 일부러 골랐어도 그대로(PC local::picked_for 와 같다)
    let fresh = p
        .get("pick_at")
        .and_then(Value::as_i64)
        .is_some_and(|t| (chrono::Utc::now().timestamp_millis() - t).abs() < 12 * 3600 * 1000);
    let picked = st("pick_day") == day.format("%Y%m%d").to_string() || fresh; // 고른 지 12시간 안이면 날짜가 어긋나도
    let mut said = vec![];
    // 1쪽 소방
    let f1 = st("p1_fire");
    if f1 == format!("skip:{}", day.format("%Y%m%d")) {
        a.insert("fire_file".into(), json!(f1));
        said.push("소방 없이".to_string());
    } else if (for_day(Src::Fire, &f1, day) || picked) && inside(config, Path::new(&f1)) {
        a.insert("fire_file".into(), json!(f1));
        for k in ["p1_pick", "p1_ai"] {
            if let Some(x) = p
                .get(k)
                .filter(|x| x.as_array().is_some_and(|a| !a.is_empty()))
            {
                a.insert(k.into(), x.clone());
            }
        }
        said.push("소방 고른 것".into());
    } else if let Some(f) = autodaily::cached(config, Src::Fire, day) {
        a.insert("fire_file".into(), json!(path_s(&f)));
        let ai = std::fs::read(autodaily::dir(config, day).join("ai.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        if let Some(x) = ai
            .as_ref()
            .map(|v| v["p1_ai"].clone())
            .filter(|x| x.is_array())
        {
            a.insert("p1_ai".into(), x);
            said.push("소방 받아 둔 것(AI 고르기)".into());
        } else {
            said.push("소방 받아 둔 것(점수 고르기)".into());
        }
    } else {
        said.push("소방 없음(1쪽은 서식 예시 — 빨간 글씨)".into());
    }
    // 2쪽 행안부
    {
        let f2 = st("p2_mois");
        if (for_day(Src::Mois, &f2, day) || picked) && inside(config, Path::new(&f2)) {
            a.insert("mois_file".into(), json!(f2));
            for k in ["p2_pick_b", "p2_pick_a", "p2_pick_x"] {
                if let Some(x) = p.get(k).filter(|x| x.is_array()) {
                    a.insert(k.into(), x.clone());
                }
            }
            if let Some(x) = p.get("p2_ai").filter(|x| x.is_object()) {
                a.insert("p2_ai".into(), x.clone());
            }
            said.push("행안부 고른 것".into());
        } else if let Some(f) = autodaily::cached(config, Src::Mois, day) {
            a.insert("mois_file".into(), json!(path_s(&f)));
            said.push("행안부 받아 둔 것(전부)".into());
        } else {
            said.push("행안부 없음(2쪽 지움)".into());
        }
        for (k, v) in train(p, dt) {
            a.insert(k.into(), v);
        }
    }
    format!(
        "[일일상황보고] {} — {}",
        day.format("%m.%d"),
        said.join(" · ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    #[test]
    fn 훈련_시군은_적은_그날에만_넘긴다() {
        let p: Map<String, Value> = serde_json::from_value(json!({
            "p2_ndms_kind": "대설", "p2_ndms_time": "14:00", "p2_etc": " ",
            "p2_ndms_sigun": "창원, 진주", "p2_ndms_day": "20261226"
        }))
        .unwrap();
        let a = |tm| {
            train(&p, tm)
                .into_iter()
                .collect::<std::collections::HashMap<_, _>>()
        };
        assert_eq!(a("202612260650")["p2_ndms_sigun"], "창원, 진주");
        let next = a("202612270650");
        assert!(!next.contains_key("p2_ndms_sigun") && !next.contains_key("p2_etc"));
        assert_eq!(next["p2_ndms_kind"], "대설", "종류 · 시각은 계속 기억한다");
    }

    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dailyweb_{n}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn 올리기는_조각을_모아_그날_것을_바꾼다() {
        let c = tmp("up");
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        let old = autodaily::put(&c, Src::Fire, day, "옛.hwpx", &[1u8; 100]).unwrap();
        let body = vec![7u8; 300];
        let b64 = |x: &[u8]| json!(base64::engine::general_purpose::STANDARD.encode(x));
        let name = json!("소방활동 일일상황보고(12. 13. 일. 06시 기준).hwpx");
        let r = upload(
            &c,
            &[
                json!("fire"),
                json!("20261213"),
                json!(0),
                json!(2),
                b64(&body[..150]),
                name.clone(),
            ],
        )
        .unwrap();
        assert_eq!(r["done"], json!(false));
        let r = upload(
            &c,
            &[
                json!("fire"),
                json!("20261213"),
                json!(1),
                json!(2),
                b64(&body[150..]),
                name,
            ],
        )
        .unwrap();
        assert_eq!(r["done"], json!(true));
        let p = PathBuf::from(r["path"].as_str().unwrap());
        assert_eq!(std::fs::read(&p).unwrap(), body);
        assert!(!old.exists() || old == p); // 옛것은 지움
        assert_eq!(autodaily::cached(&c, Src::Fire, day).unwrap(), p);
        // 한글 파일만
        assert!(
            upload(
                &c,
                &[
                    json!("fire"),
                    json!("20261213"),
                    json!(0),
                    json!(1),
                    b64(&body),
                    json!("a.pdf")
                ]
            )
            .is_err()
        );
        let _ = std::fs::remove_dir_all(&c);
    }

    #[test]
    fn 만들기_인자는_고른_것_먼저_없으면_받아_둔_것() {
        let c = tmp("args");
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        let f = autodaily::put(
            &c,
            Src::Fire,
            day,
            "소방활동 일일상황보고(12. 13. 일. 06시 기준).hwpx",
            &[1u8; 100],
        )
        .unwrap();
        let m = autodaily::put(
            &c,
            Src::Mois,
            day,
            "261213 국민 안전관리 일일상황.hwp",
            &[1u8; 100],
        )
        .unwrap();
        // 고른 것 없음 → 받아 둔 것
        let mut a = Map::new();
        let said = args(&c, &Map::new(), "202612130700", &mut a);
        assert_eq!(a["fire_file"], json!(path_s(&f)));
        assert_eq!(a["mois_file"], json!(path_s(&m)));
        assert!(!a.contains_key("p1_pick") && said.contains("받아 둔 것"));
        // 그날 고른 것 → 그 파일 + 고른 항목
        let p: Map<String, Value> = serde_json::from_value(json!({
            "p1_fire": path_s(&f), "p1_pick": ["a"], "p2_mois": path_s(&m), "p2_pick_b": ["○ x"], "p2_pick_a": [],
        }))
        .unwrap();
        let mut a = Map::new();
        args(&c, &p, "202612130700", &mut a);
        assert_eq!(a["p1_pick"], json!(["a"]));
        assert_eq!(a["p2_pick_b"], json!(["○ x"]));
        // 어제 고른 것은 안 쓴다 · 소방 없이
        let mut a = Map::new();
        args(&c, &p, "202612140700", &mut a);
        assert!(!a.contains_key("fire_file") && !a.contains_key("p1_pick"));
        // 다른 날 파일이라도 이 보고일로 고른 것이면 그대로(예전에는 버리고 그날 것 → 같은 문서)
        let mut q = p.clone();
        q.insert("pick_day".into(), json!("20261214"));
        q.insert("p1_ai".into(), json!([{"key": "a", "body": ["다듬은 글"]}]));
        let mut a = Map::new();
        args(&c, &q, "202612140700", &mut a);
        assert_eq!(a["fire_file"], json!(path_s(&f)));
        assert_eq!(a["mois_file"], json!(path_s(&m)));
        assert_eq!(a["p1_ai"][0]["key"], json!("a"));
        let mut a = Map::new();
        let skip: Map<String, Value> =
            serde_json::from_value(json!({"p1_fire": "skip:20261213"})).unwrap();
        args(&c, &skip, "202612130700", &mut a);
        assert_eq!(a["fire_file"], json!("skip:20261213"));
        // 2쪽은 늘(옵션 없앰 2026-12-14) — 소방을 건너뛰어도 행안부는 받아 둔 것으로
        assert_eq!(a["mois_file"], json!(path_s(&m)));
        let _ = std::fs::remove_dir_all(&c);
    }
}
