//! 실시간 미리보기 — 서랍 오른쪽에 지금 자료로 채운 보고서를 그린다.
//! 자료(기상청 · 스방 · 날씨누리)는 한 번 받아 두고([`crate::local::gather`]), 왼쪽 옵션을 바꿀 때마다 그 자료로 서식만 다시 채운다.
//! 기상 옵션(스방 쓰기 · 다우지점 수 · 강수 기간 · 특보)이 바뀌면 자료를 다시 모으되, 받은 주소 · 스방 기간은 기억한 것을 쓴다(새 기간만 묻는다)
//! ([`crate::local::fill`] → [`jaenan_reports::live_pages`]). 쪽은 A4 에 안 맞으면 길어진다(조판은 한글에서).

use crate::{home, local};
use chrono::NaiveDateTime;
use jaenan_core::Kind;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

// 화면마다 마지막으로 그린 결과만 보관한다. 새 자료를 받거나 다시 조판하지 않는다.
struct Snapshot {
    id: u64,
    tm: String,
    files: Vec<(String, Vec<u8>)>,
    log: Vec<String>,
}
static SNAPSHOTS: LazyLock<Mutex<HashMap<&'static str, Snapshot>>> = LazyLock::new(Mutex::default);

pub fn remember(job: &'static str, tm: &str, files: Vec<(String, Vec<u8>)>, log: &[String]) -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    SNAPSHOTS.lock().unwrap_or_else(|e| e.into_inner()).insert(
        job,
        Snapshot {
            id,
            tm: tm.into(),
            files,
            log: log.to_vec(),
        },
    );
    id
}

fn take(job: &str, tm: &str, id: u64) -> Result<Snapshot, String> {
    let mut all = SNAPSHOTS.lock().unwrap_or_else(|e| e.into_inner());
    if !all.get(job).is_some_and(|s| s.id == id && s.tm == tm) {
        return Err("미리보기가 바뀌었습니다. 다시 확인하고 만들어 주세요.".into());
    }
    Ok(all.remove(job).expect("확인한 미리보기"))
}

pub fn save(
    job: &str,
    tm: &str,
    id: u64,
) -> Result<(Vec<std::path::PathBuf>, Vec<String>), String> {
    use std::{fs, io::Write};
    let snapshot = take(job, tm, id)?;
    let dir = home::out_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut paths = vec![];
    for (name, data) in snapshot.files {
        let path = crate::api::unique(&dir, &name);
        let result = fs::File::create_new(&path).and_then(|mut file| {
            paths.push(path);
            file.write_all(&data).and_then(|_| file.flush())
        });
        if let Err(e) = result {
            for p in paths {
                let _ = fs::remove_file(p);
            }
            return Err(e.to_string());
        }
    }
    Ok((paths, snapshot.log))
}

#[test]
fn reviewed_output_is_bound_to_job_and_time_and_consumed_once() {
    let keep = || {
        remember(
            "test",
            "202612171700",
            vec![("preview".into(), vec![1, 2])],
            &[],
        )
    };
    let old = keep();
    let id = keep();
    assert!(take("test", "202612171700", old).is_err());
    assert!(take("test", "202612171800", id).is_err());
    assert!(take("other", "202612171700", id).is_err());
    assert_eq!(take("test", "202612171700", id).unwrap().files[0].1, [1, 2]);
    assert!(take("test", "202612171700", id).is_err());
}

/// 기상 자료를 정하는 옵션 — 이것이 바뀌면 자료를 다시 모은다(받은 주소 · 스방 기간은 기억해 두어 다시 묻지 않는다).
/// 나머지 옵션(날씨 칸 · 1 · 2쪽 고르기 · 문구)은 채우기만 다시
const WEATHER_KEYS: &[&str] = &[
    "precip_start",
    "precip_days",
    "do_precip",
    "rain_report_basis",
    "daily_rain_src",
    "rain1", // 강수량 표 줄(N일간 · 없음) — 기간 · 줄이 바뀐다
    "rain2",
    "precip_src",
    "daw_src",
    "daw_per_sigun",
    "daw_total",
    "alert_pre_daily",
    "alert_pre_weather",
    "alert_valid_only",
    "alert_soon_hours",
    "alert_show_places",
    "fit_min_ratio",
    "fit_min_spacing",
    "hwp_alert_compact",
    "hwp_alert_compact_threshold",
];

fn weather_key(p: &serde_json::Map<String, Value>) -> String {
    WEATHER_KEYS
        .iter()
        .map(|k| p.get(*k).map(|v| v.to_string()).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("|")
}

/// 스방 [강우/강풍] · 시군 평균 — 같은 기간은 한 번만(성공만 기억)
#[derive(Default)]
struct Bang {
    report: HashMap<(NaiveDateTime, NaiveDateTime), crate::bangjae::RainReport>,
    avg: HashMap<(NaiveDateTime, NaiveDateTime), HashMap<String, f64>>,
    points: HashMap<(NaiveDateTime, NaiveDateTime), Vec<crate::rain265::Point>>,
}

impl crate::daily::Source for Bang {
    fn report(
        &mut self,
        st: NaiveDateTime,
        en: NaiveDateTime,
    ) -> Result<crate::bangjae::RainReport, String> {
        if let Some(r) = self.report.get(&(st, en)) {
            return Ok(r.clone());
        }
        let r = crate::daily::Live.report(st, en)?;
        self.report.insert((st, en), r.clone());
        Ok(r)
    }
    fn avg(
        &mut self,
        st: NaiveDateTime,
        en: NaiveDateTime,
    ) -> Result<HashMap<String, f64>, String> {
        if let Some(r) = self.avg.get(&(st, en)) {
            return Ok(r.clone());
        }
        let r = crate::daily::Live.avg(st, en)?;
        self.avg.insert((st, en), r.clone());
        Ok(r)
    }
    fn points(
        &mut self,
        st: NaiveDateTime,
        en: NaiveDateTime,
    ) -> Result<Vec<crate::rain265::Point>, String> {
        if let Some(r) = self.points.get(&(st, en)) {
            return Ok(r.clone());
        }
        let r = crate::daily::Live.points(st, en)?;
        self.points.insert((st, en), r.clone());
        Ok(r)
    }
}

struct Cache {
    kind: Kind,
    tm12: String,
    at: Instant,
    when: String,
    /// 받은 기상청 주소 · 스방 기간(기상 옵션을 바꿔도 이것으로)
    f: crate::kma::JobFetch,
    bang: Bang,
    wkey: String,
    g: local::Gathered,
    gather_log: Vec<String>,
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
    let mut tm12: String = tm.chars().take(12).collect();
    if tm12.len() != 12 || !tm12.bytes().all(|b| b.is_ascii_digit()) {
        return Err("기준 일시는 YYYYMMDDHHMM".into());
    }
    if kind == Kind::Daily {
        tm12 = jaenan_core::dates::daily_tm(&tm12); // 만들기와 같이 그날 06시 자료
    }
    let mut p = home::prefs();
    if let Some(o) = over.as_object() {
        for (k, v) in o {
            p.insert(k.clone(), v.clone());
        }
    }
    let (tpl, wicon_key, pre_key) = names(kind);
    let mut log = vec![];
    // 미리보기 도중 멈춰도(panic) 다음 미리보기는 되게 — 엉킨 자료는 버리고 새로
    let mut c = CACHE.lock().unwrap_or_else(|e| {
        let mut g = e.into_inner();
        *g = None;
        g
    });
    let wkey = weather_key(&p);
    // 새로 받기: [↻] · 처음 · 기준 일시나 종류가 바뀜. 다시 모으기: 기상 옵션만 바뀜(받은 것은 그대로 씀)
    let fresh = match &*c {
        Some(x) => fresh || x.kind != kind || x.tm12 != tm12,
        None => true,
    };
    let regather = fresh || c.as_ref().is_some_and(|x| x.wkey != wkey);
    let t0 = Instant::now();
    if regather {
        jaenan_core::temps::take_notes();
        let (mut f, mut bang, maps, at, when) = match c.take() {
            Some(x) if !fresh => (x.f, x.bang, Some(x.g.maps), x.at, x.when),
            _ => (
                crate::kma::JobFetch::default(),
                Bang::default(),
                None,
                Instant::now(),
                chrono::Local::now().format("%H:%M").to_string(),
            ),
        };
        let g = local::gather(kind, &tm12, &p, pre_key, &mut log, &mut f, &mut bang, maps);
        *c = Some(Cache {
            kind,
            tm12: tm12.clone(),
            at,
            when,
            f,
            bang,
            wkey,
            gather_log: std::mem::take(&mut log),
            g,
        });
    }
    let cache = c.as_ref().expect("방금 채움");
    log.clone_from(&cache.gather_log);
    let t_data = t0.elapsed().as_millis();
    let dir = std::env::temp_dir().join("jaenan_live");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join(format!("live_{}.hwpx", std::process::id()));
    let made = local::fill(&cache.g, &p, tpl, wicon_key, &out, &mut log, true)?;
    let pages = jaenan_reports::live_pages(&out)?;
    let data = std::fs::read(&out);
    let _ = std::fs::remove_file(&out);
    log.extend(cache.g.tail.iter().cloned());
    log.extend(
        jaenan_core::temps::take_notes()
            .into_iter()
            .map(|n| format!("📢 {n}")),
    );
    let (job, name) = match kind {
        Kind::Daily => ("daily", "일일상황보고"),
        Kind::Weather => ("weather", "기상상황보고"),
    };
    let id = remember(
        job,
        &tm12,
        vec![(
            format!("{name}_{}00.hwpx", &tm12[..10]),
            data.map_err(|e| e.to_string())?,
        )],
        &log,
    );
    Ok(json!({
        "snapshot": id, "tm": tm12,
        "changes": log.iter().filter_map(|l| crate::api::change_of(l)).collect::<Vec<_>>(),
        "pages": pages,
        "log": log,
        "fresh": fresh,
        "regather": regather,
        "when": cache.when,
        "age": cache.at.elapsed().as_secs(),
        "data_ms": t_data,
        "ms": t0.elapsed().as_millis(),
        "skipped": made.skipped,
        // 쓴 자료의 기준 시각 — 고르기 창 왼쪽 [기상 자료]
        "basis": basis_rows(&cache.g),
        // 고르기 창 왼쪽 [현재기온 및 강수량] 표 — 보고서에 들어간 값 그대로(사용자 2026-12-14)
        "wx": wx_table(&cache.g, &p),
        // [기상상황] — 원문 · 규칙 글(다듬기 칸의 원문 · 비교)
        "wxtext": wx_texts(&cache.g),
        // 미리보기 로고 누르기 — 고를 수 있는 로고 · 지금 로고
        "logos": crate::panels::logos(),
        "logo": p.get("logo").and_then(|v| v.as_str()).unwrap_or(""),
    }))
}

/// [기상상황] 글 — 보고서에 들어가는 현황(now) · 오늘(d1) · 내일(d2)의 원문과 규칙 글, 기상전망(ref)은 참고로만
fn wx_texts(g: &crate::local::Gathered) -> Value {
    let ok = |s: &&String| !s.trim().is_empty() && s.as_str() != "none";
    let now = g.full.v.get("종합").filter(ok).cloned();
    let d = |i: usize| g.full.notice.days.get(i).filter(ok).cloned();
    let rule = |x: &Option<String>| x.as_deref().map(jaenan_core::notice::gn_rules);
    // 기상상황보고는 사흘(오늘 · 내일 · 모레), 이틀 묶음 비우기 없음 · 기상전망 참고 글 없음
    let weather = g.kind == Kind::Weather;
    let same = !weather && crate::local::same_days(&g.full.notice.days);
    let (d1, d2) = (d(0), if same { None } else { d(1) });
    let d3 = if weather { d(2) } else { None };
    // 예상 강수량([강수량] 칸) — 부산 · 울산 항목은 규칙으로 빼 둔다(사용자 2026-12-15)
    let prc = g.full.v.get("강수량").filter(ok).cloned();
    let prc_rule = prc.as_deref().map(jaenan_core::notice::gn_precip);
    json!({
        "prc": prc, "prc_rule": prc_rule,
        "d3": d3, "d3_rule": rule(&d3),
        "now": now, "now_rule": rule(&now),
        "d1": d1, "d1_rule": rule(&d1),
        "d2": d2, "d2_rule": rule(&d2),
        "ref": g.full.v.get("동네예보 통보문").filter(ok),
        "same": same,
    })
}

/// [현재기온 및 강수량] 표 — 시군 · 기온 · 강수량 줄(N일간) · 다우지점. 값은 채운 칸(`full.v`) 그대로, 없으면 null
fn wx_table(g: &crate::local::Gathered, p: &serde_json::Map<String, Value>) -> Value {
    let v = &g.full.v;
    let num = |k: &str| {
        v.get(k)
            .and_then(|s| s.trim().parse::<f64>().ok())
            .map(Value::from)
            .unwrap_or(Value::Null)
    };
    let sg = jaenan_core::SIGUN;
    let rows = jaenan_core::rain::rows_opt(
        p.get("rain1").and_then(|v| v.as_str()),
        p.get("rain2").and_then(|v| v.as_str()),
    )
    .unwrap_or_else(|| vec![1]);
    let rows: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(k, &d)| {
            let key = |i: usize| {
                if k == 0 {
                    format!("{}강", i + 1)
                } else {
                    format!("{}강@{k}", i + 1)
                }
            };
            json!({
                "days": d,
                "label": jaenan_core::rain::row_label(d).replace("(mm)", ""),
                "start": jaenan_core::rain::days_start(&g.tm12, d),
                // 끝 — 기준(06시)이 아직이면 받을 수 있는 마지막 정시
                "end": jaenan_core::rain::days_start(&g.tm12, d)
                    .and_then(|s| jaenan_core::rain::period(&g.tm12, Some(&s)))
                    .map(|p| jaenan_core::rain::clamp_now(p, crate::sample::now()).1.format("%H").to_string()),
                "vals": (0..sg.len()).map(|i| num(&key(i))).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "regions": sg,
        "temp": sg.iter().map(|s| num(s)).collect::<Vec<_>>(),
        "rows": rows,
        "daw": g.daw.iter().map(|(mm, sigun, name)| json!({"mm": mm, "sigun": sigun, "name": name})).collect::<Vec<_>>(),
        "src": g.src.iter().map(|(n, at)| json!({"name": n, "at": at})).collect::<Vec<_>>(),
    })
}

/// [기상 자료] 줄 — 쓴 자료 기준 시각에, 강수량 줄 아래로 스방 강우/강풍 · 평균강수량 · 다우지점 출처
fn basis_rows(g: &crate::local::Gathered) -> Vec<Value> {
    let row = |n: &str, at: &str, src: bool| json!({"name": n, "at": at, "src": src});
    let mut out = vec![];
    let mut put = false;
    for (n, at) in &g.full.basis {
        out.push(row(n, at, false));
        if n == "강수량" {
            out.extend(g.src.iter().map(|(n, at)| row(n, at, true)));
            put = true;
        }
    }
    if !put {
        out.extend(g.src.iter().map(|(n, at)| row(n, at, true)));
    }
    out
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
            let c = super::render(
                jaenan_core::Kind::Daily,
                tm,
                &serde_json::json!({"daw_total": 3}),
                false,
            )
            .unwrap();
            let tm = c["tm"].as_str().unwrap();
            let id = c["snapshot"].as_u64().unwrap();
            assert!(super::take("daily", tm, b["snapshot"].as_u64().unwrap()).is_err());
            let (paths, _) = super::save("daily", tm, id).unwrap();
            let pages = jaenan_reports::live_pages(&paths[0]).unwrap();
            std::fs::remove_file(&paths[0]).unwrap();
            assert_eq!(pages.len(), c["pages"].as_array().unwrap().len());
            for (i, page) in pages.iter().enumerate() {
                assert!(
                    c["pages"][i] == *page,
                    "저장한 파일의 {}쪽이 검토본과 달라짐",
                    i + 1
                );
            }
            assert_eq!(c["fresh"], false, "기상 옵션만 바뀜 — 새로 받지 않는다");
            assert_eq!(c["regather"], true, "기상 옵션이 바뀌면 다시 모은다");
            assert_eq!(b["regather"], false, "문구만 바뀜 — 채우기만");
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
