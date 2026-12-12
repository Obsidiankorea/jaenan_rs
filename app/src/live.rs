//! 실시간 미리보기 — 서랍 오른쪽에 지금 자료로 채운 보고서를 그린다.
//! 자료(기상청 · 스방 · 날씨누리)는 한 번 받아 두고([`crate::local::gather`]), 왼쪽 옵션을 바꿀 때마다 그 자료로 서식만 다시 채운다
//! ([`crate::local::fill`] → [`jaenan_reports::live_pages`]). 쪽은 A4 에 안 맞으면 길어진다(조판은 한글에서).

use crate::{home, local};
use jaenan_core::Kind;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::Instant;

struct Cache {
    kind: Kind,
    tm12: String,
    at: Instant,
    when: String,
    g: local::Gathered,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn names(kind: Kind) -> (&'static str, &'static str, &'static str) {
    match kind {
        Kind::Weather => (
            "template/서버/재난상황과/01_기상상황보고.template",
            "wicon_weather",
            "alert_pre_weather",
        ),
        Kind::Daily => (
            "template/서버/재난상황과/02_일일상황보고.template",
            "wicon_daily",
            "alert_pre_daily",
        ),
    }
}

/// 미리보기 쪽들 — `over` 는 저장 전 옵션 값(판에 입력 중인 것). `fresh` 면 자료를 새로 받는다.
/// 기준 일시나 종류가 바뀌어도 새로 받는다. 막히는 일이라 일꾼 스레드에서
pub fn render(kind: Kind, tm: &str, over: &Value, fresh: bool) -> Result<Value, String> {
    let tm12: String = tm.chars().take(12).collect();
    if tm12.len() != 12 {
        return Err("기준 일시는 YYYYMMDDHHMM".into());
    }
    let mut p = home::prefs();
    if let Some(o) = over.as_object() {
        for (k, v) in o {
            p.insert(k.clone(), v.clone());
        }
    }
    let (tpl, wicon_key, pre_key) = names(kind);
    let mut log = vec![];
    let mut c = CACHE
        .lock()
        .map_err(|_| "미리보기 자료가 엉켰습니다".to_string())?;
    let stale = match &*c {
        Some(x) => fresh || x.kind != kind || x.tm12 != tm12,
        None => true,
    };
    let t0 = Instant::now();
    if stale {
        jaenan_core::temps::take_notes();
        let g = local::gather(kind, &tm12, &p, pre_key, &mut log);
        *c = Some(Cache {
            kind,
            tm12: tm12.clone(),
            at: Instant::now(),
            when: chrono::Local::now().format("%H:%M").to_string(),
            g,
        });
    }
    let cache = c.as_ref().expect("방금 채움");
    let t_data = t0.elapsed().as_millis();
    let dir = std::env::temp_dir().join("jaenan_live");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join(format!("live_{}.hwpx", std::process::id()));
    let made = local::fill(&cache.g, &p, tpl, wicon_key, &out, &mut log, true)?;
    let pages = jaenan_reports::live_pages(&out)?;
    let _ = std::fs::remove_file(&out);
    if stale {
        log.extend(cache.g.tail.iter().cloned());
    }
    log.extend(
        jaenan_core::temps::take_notes()
            .into_iter()
            .map(|n| format!("📢 {n}")),
    );
    Ok(json!({
        "pages": pages,
        "log": log,
        "fresh": stale,
        "when": cache.when,
        "age": cache.at.elapsed().as_secs(),
        "data_ms": t_data,
        "ms": t0.elapsed().as_millis(),
        "skipped": made.skipped,
    }))
}

/// 판 이름 → 보고서 종류
pub fn kind_of(ns: &str) -> Option<Kind> {
    match ns {
        "opt_daily" => Some(Kind::Daily),
        "opt_weather" => Some(Kind::Weather),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    /// 녹화된 일일상황보고 샘플로 — 처음은 자료를 받고, 옵션을 바꾼 두 번째는 받아 둔 자료로 채우기만
    #[test]
    fn 자료는_한_번_채우기는_매번() {
        let idx: Vec<serde_json::Value> = serde_json::from_slice(
            &std::fs::read(crate::sample::dir().join("index.json")).unwrap(),
        )
        .unwrap();
        let file = idx
            .iter()
            .find(|x| x["job"] == "daily")
            .and_then(|x| x["file"].as_str())
            .expect("일일상황보고 샘플")
            .to_string();
        let (r, _) = crate::sample::run(&file, |tm| {
            let a =
                super::render(jaenan_core::Kind::Daily, tm, &serde_json::json!({}), false).unwrap();
            let b = super::render(
                jaenan_core::Kind::Daily,
                tm,
                &serde_json::json!({"p2_etc": "실시간 미리보기 시험 문구"}),
                false,
            )
            .unwrap();
            Some(Ok::<_, String>((a, b)))
        })
        .unwrap();
        let (a, b) = r.unwrap().unwrap();
        assert_eq!(a["fresh"], true);
        assert_eq!(b["fresh"], false, "두 번째는 받아 둔 자료");
        let pages = b["pages"].as_array().unwrap();
        assert!(pages.len() >= 2, "1 · 2쪽");
        // 글은 글자마다 따로 그려진다 — 바꾼 문구의 글자가 새로 보이고 2쪽이 달라졌는지로
        let last = |v: &serde_json::Value| {
            v["pages"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        };
        assert_ne!(last(&a), last(&b), "바꾼 옵션으로 2쪽이 다시 그려진다");
        assert!(
            last(&b).contains('험') && !last(&a).contains('험'),
            "바꾼 문구가 2쪽에 보인다"
        );
        println!("처음 {}ms · 다시 {}ms", a["ms"], b["ms"]);
    }
}
