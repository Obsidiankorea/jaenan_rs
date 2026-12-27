//! NAS 기상 감시 — 파이썬 `server/watch_service.py` · `watch_web.py` 그대로.
//!
//! - 설정: `WATCH_CONFIG_PATH`(기본 `/config/watch_service.json`), 상태 · 보낼 줄: `WATCH_STATE_PATH`(기본 옆 `watch_state.sqlite3`)
//! - 자료: 지도 서버 캐시(`GN_MONITOR_URL` `/api/status` · `/api/forecast` · `/api/alerts`) 먼저, 실패 · 오래된 자료면 기상청 직접(`source_mode` auto).
//!   자료가 없거나 오래되면 '이상 없음'으로 읽지 않는다(오류로 남긴다)
//! - 강수: 초단기예측 읍면동 최댓값이 기준을 넘으면, 그 뒤로는 `repeat_step_mm` 더 오를 때만 다시. 30분 넘게 기준 밑이면 풀린다
//! - 특보: 목록이 바뀌면 [신규] · [해제] · [변경] 줄로. 모두 바뀌는 큰 변화는 30분 뒤에도 같을 때만(깜빡임 막기). 특보 지도도 붙인다
//! - 보내기: 상태와 보낼 줄(outbox)을 sqlite 에 먼저 적고 보낸다. 실패하면 대화방마다 늦춰 다시(최대 1시간)

use crate::App;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const KEYS: [&str; 12] = [
    "enabled",
    "rain_on",
    "warnings_on",
    "telegram_on",
    "image",
    "source_mode",
    "threshold_mm",
    "repeat_step_mm",
    "hours",
    "interval_sec",
    "stale_sec",
    "recipients",
];

pub fn defaults() -> Map<String, Value> {
    json!({"enabled": false, "rain_on": true, "warnings_on": true, "telegram_on": false, "image": true, "source_mode": "auto",
           "threshold_mm": 20, "repeat_step_mm": 10, "hours": 6, "interval_sec": 60, "stale_sec": 1800, "recipients": []})
    .as_object()
    .cloned()
    .unwrap_or_default()
}

/// 설정 조각 검사(watch_service.validate) — 모르는 키 · 꼴 · 범위가 틀리면 Err
pub fn validate(v: &Value) -> Result<(), String> {
    let Some(o) = v.as_object() else {
        return Err("알 수 없는 감시 설정입니다".into());
    };
    if o.keys().any(|k| !KEYS.contains(&k.as_str())) {
        return Err("알 수 없는 감시 설정입니다".into());
    }
    for (k, x) in o {
        let ok = match k.as_str() {
            "enabled" | "rain_on" | "warnings_on" | "telegram_on" | "image" => x.is_boolean(),
            "source_mode" => matches!(x.as_str(), Some("auto" | "monitor" | "direct")),
            "recipients" => x.as_array().is_some_and(|a| {
                a.len() <= 10
                    && a.iter().all(|c| {
                        c.as_i64()
                            .is_some_and(|n| n != 0 && n.unsigned_abs() < 10u64.pow(16))
                    })
            }),
            _ => {
                let (lo, hi, int) = match k.as_str() {
                    "threshold_mm" => (1.0, 200.0, false),
                    "repeat_step_mm" => (1.0, 200.0, false),
                    "hours" => (1.0, 6.0, true),
                    "interval_sec" => (60.0, 3600.0, true),
                    _ => (300.0, 7200.0, true), // stale_sec
                };
                x.is_number()
                    && x.as_f64()
                        .is_some_and(|n| n.is_finite() && (lo..=hi).contains(&n))
                    && (!int || x.is_i64() || x.is_u64())
            }
        };
        if !ok {
            return Err(format!("{k} 값의 형식 또는 범위를 확인하세요"));
        }
    }
    Ok(())
}

pub struct Store {
    pub path: PathBuf,
    lock: Mutex<()>,
}

impl Store {
    pub fn read(&self) -> Result<Map<String, Value>, String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.read_unlocked()
    }

    fn read_unlocked(&self) -> Result<Map<String, Value>, String> {
        let raw: Value = match std::fs::read(&self.path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
            Err(_) => return Err("감시 설정 파일을 읽을 수 없습니다".into()),
            Ok(b) => serde_json::from_slice(&b)
                .map_err(|_| "감시 설정 파일을 읽을 수 없습니다".to_string())?,
        };
        validate(&raw).map_err(|_| "감시 설정 파일을 읽을 수 없습니다".to_string())?;
        let mut d = defaults();
        d.extend(raw.as_object().cloned().unwrap_or_default());
        Ok(d)
    }

    pub fn update(&self, patch: &Value) -> Result<Map<String, Value>, String> {
        validate(patch)?;
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut r = self.read_unlocked()?;
        r.extend(patch.as_object().cloned().unwrap_or_default());
        let mut seen = vec![];
        let rec: Vec<Value> = r["recipients"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|c| {
                if seen.contains(c) {
                    false
                } else {
                    seen.push(c.clone());
                    true
                }
            })
            .collect();
        r.insert("recipients".into(), Value::Array(rec));
        crate::store::write_json(&self.path, &Value::Object(r.clone()))
            .map_err(|e| format!("감시 설정을 못 씀: {}", e.kind()))?;
        Ok(r)
    }
}

// ── 시각 ────────────────────────────────────────────────────────────

fn now_epoch() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn kst() -> chrono::FixedOffset {
    chrono::FixedOffset::east_opt(9 * 3600)
        .unwrap_or(chrono::FixedOffset::east_opt(0).unwrap_or_else(|| unreachable!()))
}

/// 'YYYYMMDDHHMM' · 'YYYY-MM-DD HH:MM'(KST) → 유닉스 초
pub fn kst_epoch(v: &str) -> Result<f64, String> {
    let fmt = if v.len() == 12 {
        "%Y%m%d%H%M"
    } else {
        "%Y-%m-%d %H:%M"
    };
    let t = chrono::NaiveDateTime::parse_from_str(v, fmt)
        .map_err(|_| "자료 기준시각이 없습니다".to_string())?;
    Ok(t.and_local_timezone(kst())
        .single()
        .map(|t| t.timestamp() as f64)
        .ok_or("자료 기준시각이 없습니다")?)
}

pub fn fresh(stamp: &str, max_age: f64, now: f64) -> Result<f64, String> {
    let e = kst_epoch(stamp)?;
    if !(-120.0..=max_age).contains(&(now - e)) {
        return Err("자료가 오래되었거나 미래시각입니다".into());
    }
    Ok(e)
}

fn kst_fmt(epoch: f64, f: &str) -> String {
    chrono::DateTime::from_timestamp(epoch as i64, 0)
        .map(|t| t.with_timezone(&kst()).format(f).to_string())
        .unwrap_or_default()
}

/// 파이썬 `{v:g}`(유효숫자 6)
pub fn fmt_g(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let digits = 6 - (v.abs().log10().floor() as i32 + 1);
    let s = format!("{:.*}", digits.max(0) as usize, v);
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

const BANDS: [(&str, &str); 13] = [
    ("0259", "새벽(00~03)"),
    ("0559", "새벽(03~06)"),
    ("0859", "아침(06~09)"),
    ("1159", "오전(09~12)"),
    ("1459", "낮(12~15)"),
    ("1759", "늦은 오후(15~18)"),
    ("2059", "저녁(18~21)"),
    ("2359", "밤(21~24)"),
    ("1158", "오전(06~12)"),
    ("1758", "오후(12~18)"),
    ("0558", "새벽(00~06)"),
    ("2358", "밤(18~24)"),
    ("1458", "오후(12~18)"),
];

fn txt(v: &Value) -> String {
    crate::jobs::as_text(v)
}

// ── 자료: 지도 서버 ─────────────────────────────────────────────────

async fn monitor_json(app: &App, path: &str) -> Result<Value, String> {
    let err = || "gn-monitor 자료를 읽을 수 없습니다".to_string();
    let r = app
        .net
        .client
        .get(format!(
            "{}{path}",
            app.conf.monitor_url.trim_end_matches('/')
        ))
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|_| err())?;
    let b = r.bytes().await.map_err(|_| err())?;
    if b.len() > 4 * 1024 * 1024 {
        return Err(err());
    }
    serde_json::from_slice(&b).map_err(|_| err())
}

async fn monitor_health(app: &App, kind: &str, max_age: f64, now: f64) -> Result<(), String> {
    let s = monitor_json(app, "/api/status").await?;
    let h = &s["collect"][kind];
    if !h.is_object() {
        return Err("수집 상태가 없습니다".into());
    }
    if h["ok"] != true {
        return Err(format!("수집 오류: {kind}"));
    }
    fresh(
        h["ok_at"].as_str().ok_or("수집 상태가 없습니다")?,
        max_age,
        now,
    )
    .map(|_| ())
}

fn nonneg(v: &Value) -> Option<f64> {
    v.as_f64()
        .filter(|x| x.is_finite() && *x >= 0.0 && v.is_number())
}

/// 지도 서버 `/api/forecast` 본문 → 강수 자료
pub fn monitor_rain_from(d: &Value, hours: usize, max_age: f64, now: f64) -> Result<Value, String> {
    let tmfc = d["tmfc"].as_str().ok_or("예측 자료 형식이 틀렸습니다")?;
    let stamp = fresh(tmfc, max_age, now)?;
    let (Some(rows), Some(labels)) = (d["emd_sigun"].as_array(), d["labels"].as_array()) else {
        return Err("예측 자료가 비어 있습니다".into());
    };
    if rows.is_empty() || labels.len() < hours {
        return Err("예측 자료가 비어 있습니다".into());
    }
    let mut best: Option<Value> = None;
    for row in rows {
        let vals = row["d"].as_array().ok_or("예측 자료 형식이 틀렸습니다")?;
        if vals.len() < hours {
            return Err("예측 시간구간이 누락되었습니다".into());
        }
        let v: Vec<f64> = vals[..hours]
            .iter()
            .map(nonneg)
            .collect::<Option<_>>()
            .ok_or("예측값이 결측입니다")?;
        let peak = v.iter().cloned().fold(f64::MIN, f64::max);
        let i = v.iter().position(|x| *x == peak).unwrap_or(0);
        if best
            .as_ref()
            .is_none_or(|b| peak > b["peak"].as_f64().unwrap_or(f64::MIN))
        {
            best = Some(
                json!({"peak": peak, "sigun": txt(&row["sigun"]), "emd": txt(&row["emd"]), "at": format!("{}시", txt(&labels[i]))}),
            );
        }
    }
    let mut b = best.ok_or("예측 자료가 비어 있습니다")?;
    b["stamp"] = stamp.into();
    b["tmfc"] = tmfc.into();
    b["rows"] = rows.len().into();
    b["source"] = "gn-monitor".into();
    Ok(b)
}

/// 지도 서버 `/api/alerts` 본문 → 특보 자료 {stamp, items: {'이름 | 구역': 설명}}
pub fn monitor_warnings_from(d: &Value, max_age: f64, now: f64) -> Result<Value, String> {
    let bad = || "특보 자료 형식이 틀렸습니다".to_string();
    let stamp = fresh(d["fetched_at"].as_str().ok_or_else(bad)?, max_age, now)?;
    let (Some(groups), Some(pending)) = (
        d["data"]["groups"].as_array(),
        d["data"]["pending"].as_array(),
    ) else {
        return Err("특보 목록이 없습니다".into());
    };
    let mut items = Map::new();
    for g in groups {
        let regions = g["regions"]
            .as_array()
            .filter(|r| !r.is_empty())
            .ok_or("특보 구역이 없습니다")?;
        for r in regions {
            items.insert(
                format!("{} | {}", txt(&g["name"]), txt(r)),
                format!("{} · 발표 {}", txt(&g["lv"]), txt(&g["tmfc"])).into(),
            );
        }
    }
    for p in pending {
        let ef = p["tmef"]
            .as_str()
            .filter(|e| e.len() == 12 && e.bytes().all(|b| b.is_ascii_digit()))
            .ok_or("예비특보 예상시각이 없습니다")?;
        let when = BANDS
            .iter()
            .find(|(k, _)| *k == &ef[8..])
            .map(|(_, v)| v.to_string())
            .unwrap_or_else(|| format!("{}:{}", &ef[8..10], &ef[10..12]));
        items.insert(
            format!("{} | {}", txt(&p["name"]), txt(&p["reg"])),
            format!(
                "{} · 예상 {}/{} {when}",
                txt(&p["kind"]),
                &ef[4..6],
                &ef[6..8]
            )
            .into(),
        );
    }
    Ok(json!({"stamp": stamp, "items": items, "source": "gn-monitor"}))
}

// ── 자료: 기상청 직접 ───────────────────────────────────────────────

const SEA: [&str; 5] = ["바다", "해상", "연안", "근해", "먼바다"];

/// 텍스트 보고용 세부구역 이름(wrg.세부구역명)
fn detail_region(up: &str, reg: &str) -> String {
    if SEA.iter().any(|k| reg.contains(k)) {
        return reg.to_string();
    }
    let parent = jaenan_core::alerts::sigun_of(up, reg);
    if parent == "고성" {
        return parent;
    }
    reg.replace(['시', '군'], "")
}

fn alert_time(raw: &str, hours_word: bool) -> String {
    let r = raw.trim();
    if r.len() < 12 || !r.is_char_boundary(12) {
        return String::new();
    }
    let (Ok(m), Ok(d)) = (r[4..6].parse::<u32>(), r[6..8].parse::<u32>()) else {
        return String::new();
    };
    if let Some((_, p)) = BANDS.iter().find(|(k, _)| *k == &r[8..12]) {
        let p = if hours_word {
            p.replace(')', "시)")
        } else {
            p.to_string()
        };
        return format!("{m}/{d} {p}");
    }
    let (Ok(h), Ok(mi)) = (r[8..10].parse::<u32>(), r[10..12].parse::<u32>()) else {
        return String::new();
    };
    if mi == 0 {
        format!("{m}/{d} {h}시")
    } else {
        format!("{m}/{d} {h}:{mi:02}")
    }
}

/// 특보 원문 행들 → items(DirectSource.warnings — 이름 = 특보+수준, 구역 = 세부구역)
pub fn direct_items(lines: &[String]) -> Map<String, Value> {
    let mut items = Map::new();
    for l in lines {
        let v: Vec<&str> = l.trim_end_matches('=').split(',').map(str::trim).collect();
        if v.len() < 10 || !jaenan_core::alerts::is_gn(v[1], v[3]) {
            continue;
        }
        let name = format!("{}{}", v[6], v[7]);
        let region = detail_region(v[1], v[3]);
        let value = if name.contains("예비") {
            let w = alert_time(v[5], true);
            if w.is_empty() {
                format!("{name} · 예상시각 확인 필요")
            } else {
                format!("{name} · 예상 {w}")
            }
        } else {
            let (i, e) = (alert_time(v[4], true), alert_time(v[5], true));
            format!("{name} · 발표 {i}")
                + &if e.is_empty() {
                    String::new()
                } else {
                    format!(" / 발효 {e}")
                }
        };
        items.insert(format!("{name} | {region}"), value.into());
    }
    items
}

fn direct_warnings(app: &Arc<App>, max_age: f64, now: f64) -> Result<Value, String> {
    use jaenan_core::Fetch;
    let mut f = crate::fetch::JobFetch::new(
        app.net.clone(),
        Arc::new(Mutex::new(crate::fetch::Progress::new("watch"))),
    );
    f.share = false; // 감시는 늘 새 자료(보고서 나눠 받기의 2분 기억을 쓰지 않는다)
    let url = |tm: &str| {
        format!(
            "{}/api/typ01/url/wrn_now_data.php?fe=f&tm={tm}&disp=0&help=0&authKey=",
            jaenan_core::kma::HOST
        )
    };
    let b = f
        .get(&url(""))
        .map_err(|_| "기상청 특보 직접 조회 실패".to_string())?;
    let text = jaenan_core::kma::text(&b);
    if !jaenan_core::kma::is_sheet(&text) {
        // 점검 안내 같은 글을 '특보 없음' 으로 읽지 않는다 — 감시가 '해제' 로 알리게 된다
        return Err("기상청 특보 직접 조회 실패(표가 아닌 답)".into());
    }
    let mut lines = jaenan_core::alerts::data_lines(&text);
    let base = kst_fmt(now, "%Y%m%d%H%M");
    for (before, keys) in jaenan_core::alerts::pending(&lines, &base) {
        if let Ok(b) = f.get(&url(&before)) {
            lines.extend(jaenan_core::alerts::restore(
                &jaenan_core::alerts::data_lines(&jaenan_core::kma::text(&b)),
                &keys,
                &base,
            )); // 상향 예고로 사라진 행
        }
    }
    let stamp = fresh(&kst_fmt(now, "%Y-%m-%d %H:%M"), max_age, now)?;
    Ok(json!({"stamp": stamp, "items": direct_items(&lines), "source": "기상청 직접조회"}))
}

fn direct_rain(app: &Arc<App>, hours: usize, max_age: f64, now: f64) -> Result<Value, String> {
    let mut f = crate::fetch::JobFetch::new(
        app.net.clone(),
        Arc::new(Mutex::new(crate::fetch::Progress::new("watch"))),
    );
    f.share = false; // 감시는 늘 새 자료(보고서 나눠 받기의 2분 기억을 쓰지 않는다)
    let base = chrono::DateTime::from_timestamp(now as i64, 0)
        .map(|t| t.with_timezone(&kst()).naive_local())
        .ok_or("시각 오류")?;
    let mut ctx = jaenan_core::Ctx {
        tm: base.format("%Y%m%d%H%M").to_string(),
        now: base,
        kind: jaenan_core::Kind::Weather,
        fetch: &mut f,
    };
    let t =
        jaenan_reports::emergency::forecast_table(&mut ctx, &app.conf.root, 60, hours as f64, base)
            .ok_or("기상청 초단기예측 직접 조회 실패")?;
    if t.points.is_empty() {
        return Err("초단기예측 자료가 없습니다".into());
    }
    let tmfc = t.tmfc.format("%Y%m%d%H%M").to_string();
    let stamp = fresh(&tmfc, max_age, now)?;
    if t.leads.is_empty()
        || t.leads.iter().any(|l| {
            t.grids
                .get(l)
                .and_then(|g| g.as_ref())
                .is_none_or(|g| g.len() < 1000)
        })
    {
        return Err("초단기예측 격자 일부가 비었습니다".into());
    }
    let mut best: Option<Value> = None;
    for (sg, emd, vals, _) in &t.points {
        if vals.is_empty() || vals.len() != t.times.len() {
            return Err("초단기예측 시간자료가 불완전합니다".into());
        }
        // 못 받은 값은 None 으로 온다(`Forecast::points`)
        let Some(vals) = vals.iter().copied().collect::<Option<Vec<f64>>>() else {
            return Err("초단기예측 값이 결측입니다".into());
        };
        let peak = vals.iter().cloned().fold(f64::MIN, f64::max);
        let i = vals.iter().position(|x| *x == peak).unwrap_or(0);
        if best
            .as_ref()
            .is_none_or(|b| peak > b["peak"].as_f64().unwrap_or(f64::MIN))
        {
            best = Some(
                json!({"peak": peak, "sigun": sg, "emd": emd, "at": t.times[i].format("%H시").to_string()}),
            );
        }
    }
    let mut b = best.ok_or("초단기예측 읍면동 자료가 비었습니다")?;
    b["stamp"] = stamp.into();
    b["tmfc"] = tmfc.into();
    b["rows"] = t.points.len().into();
    b["source"] = "기상청 직접조회".into();
    Ok(b)
}

// ── 판단 ────────────────────────────────────────────────────────────

/// 강수 — 보낼 글(없으면 None). state 를 고친다
pub fn apply_rain(
    state: &mut Map<String, Value>,
    data: &Value,
    cfg: &Map<String, Value>,
) -> Result<Option<String>, String> {
    let stamp = data["stamp"].as_f64().unwrap_or(0.0);
    if stamp
        < state
            .get("rain_stamp")
            .and_then(Value::as_f64)
            .unwrap_or(-1.0)
    {
        return Err("이전 발표 예측입니다".into());
    }
    state.insert("rain_stamp".into(), stamp.into());
    let peak = data["peak"].as_f64().unwrap_or(0.0);
    let th = cfg["threshold_mm"].as_f64().unwrap_or(20.0);
    let base = state.get("rain_base").and_then(Value::as_f64);
    if peak < th {
        match state.get("rain_low").and_then(Value::as_f64) {
            Some(c) if stamp >= c + 30.0 => {
                state.insert("rain_base".into(), Value::Null);
            }
            Some(_) => {}
            None => {
                state.insert("rain_low".into(), stamp.into());
            }
        }
        return Ok(None);
    }
    state.remove("rain_low");
    if let Some(b) = base
        && peak < b + cfg["repeat_step_mm"].as_f64().unwrap_or(10.0)
    {
        return Ok(None);
    }
    state.insert("rain_base".into(), peak.into());
    Ok(Some(format!(
        "강수 예측 기준 초과 · {}mm (기준 {}mm)\n{} {} · {}\n발표 {} (KST)\n출처: {} 초단기예측 / 1시간 강수량, 관측값 아님",
        fmt_g(peak),
        fmt_g(th),
        txt(&data["sigun"]),
        txt(&data["emd"]),
        txt(&data["at"]),
        txt(&data["tmfc"]),
        data["source"].as_str().unwrap_or("gn-monitor")
    )))
}

/// 특보 — 보낼 글(없으면 None)
pub fn apply_warnings(
    state: &mut Map<String, Value>,
    data: &Value,
) -> Result<Option<String>, String> {
    let stamp = data["stamp"].as_f64().unwrap_or(0.0);
    if stamp
        < state
            .get("warnings_stamp")
            .and_then(Value::as_f64)
            .unwrap_or(-1.0)
    {
        return Err("이전 수집 특보입니다".into());
    }
    state.insert("warnings_stamp".into(), stamp.into());
    let new = data["items"].as_object().cloned().unwrap_or_default();
    let Some(old) = state.get("warnings").and_then(Value::as_object).cloned() else {
        state.insert("warnings".into(), Value::Object(new));
        return Ok(None);
    };
    if old == new {
        state.remove("warnings_candidate");
        return Ok(None);
    }
    if old.is_empty() || new.is_empty() || !old.keys().any(|k| new.contains_key(k)) {
        let cand = state.get("warnings_candidate").cloned();
        let same = cand
            .as_ref()
            .is_some_and(|c| c["items"] == Value::Object(new.clone()));
        if !same
            || stamp
                < cand
                    .as_ref()
                    .and_then(|c| c["stamp"].as_f64())
                    .unwrap_or(0.0)
                    + 30.0
        {
            if !same {
                state.insert("warnings_candidate".into(), data.clone());
            }
            return Ok(None);
        }
    }
    state.remove("warnings_candidate");
    let mut keys: Vec<&String> = old.keys().chain(new.keys()).collect();
    keys.sort();
    keys.dedup();
    let lines: Vec<String> = keys
        .into_iter()
        .filter_map(|k| match (old.get(k), new.get(k)) {
            (None, Some(n)) => Some(format!("[신규] {k} · {}", txt(n))),
            (Some(_), None) => Some(format!("[해제] {k}")),
            (Some(o), Some(n)) if o != n => Some(format!("[변경] {k} · {}", txt(n))),
            _ => None,
        })
        .collect();
    state.insert("warnings".into(), Value::Object(new));
    Ok(Some(format!(
        "기상특보 변경 · {} KST\n{}",
        kst_fmt(stamp, "%Y-%m-%d %H:%M"),
        lines.join("\n")
    )))
}

// ── 서비스 ──────────────────────────────────────────────────────────

pub struct Watch {
    pub store: Store,
    state_path: PathBuf,
    info: Mutex<Value>,
    busy: tokio::sync::Mutex<()>,
    wake: tokio::sync::Notify,
    manual: Mutex<(bool, f64, f64)>, // (수동 조회 대기, 마지막 수동, 마지막 시험)
    running: std::sync::atomic::AtomicBool,
}

fn db_open(p: &Path) -> rusqlite::Result<rusqlite::Connection> {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let c = rusqlite::Connection::open(p)?;
    c.busy_timeout(Duration::from_secs(10))?;
    c.execute_batch(
        "PRAGMA synchronous=FULL;
         CREATE TABLE IF NOT EXISTS state (id INTEGER PRIMARY KEY CHECK(id=1), body TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS outbox (id INTEGER PRIMARY KEY, cid INTEGER NOT NULL, body TEXT NOT NULL, image INTEGER NOT NULL,
             attempts INTEGER NOT NULL DEFAULT 0, next_at REAL NOT NULL DEFAULT 0, kind TEXT NOT NULL DEFAULT 'legacy', media_path TEXT NOT NULL DEFAULT '');",
    )?;
    let cols: Vec<String> = c
        .prepare("PRAGMA table_info(outbox)")?
        .query_map([], |r| r.get::<_, String>(1))?
        .collect::<Result<_, _>>()?;
    if !cols.iter().any(|x| x == "kind") {
        c.execute(
            "ALTER TABLE outbox ADD COLUMN kind TEXT NOT NULL DEFAULT 'legacy'",
            [],
        )?;
    }
    if !cols.iter().any(|x| x == "media_path") {
        c.execute(
            "ALTER TABLE outbox ADD COLUMN media_path TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    Ok(c)
}

fn count(c: &rusqlite::Connection) -> i64 {
    c.query_row("SELECT COUNT(*) FROM outbox", [], |r| r.get(0))
        .unwrap_or(0)
}

type Row = (i64, i64, String, i64, i64, f64, String, String);

impl Watch {
    pub fn new(conf: &crate::conf::Conf) -> Self {
        let path = std::env::var("WATCH_CONFIG_PATH")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| conf.config.join("watch_service.json"));
        let state_path = std::env::var("WATCH_STATE_PATH")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| path.with_file_name("watch_state.sqlite3"));
        Watch {
            store: Store {
                path,
                lock: Mutex::new(()),
            },
            state_path,
            info: Mutex::new(
                json!({"error": "", "channels": {}, "last_check": null, "last_sent": null, "pending": 0, "delivery_error": "", "next_check": null}),
            ),
            busy: tokio::sync::Mutex::new(()),
            wake: tokio::sync::Notify::new(),
            manual: Mutex::new((false, f64::NEG_INFINITY, f64::NEG_INFINITY)),
            running: std::sync::atomic::AtomicBool::new(false),
        }
    }

    fn media_dir(&self) -> PathBuf {
        self.state_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
            .join("watch_media")
    }

    fn set_info(&self, f: impl FnOnce(&mut Value)) {
        if let Ok(mut i) = self.info.lock() {
            f(&mut i);
        }
    }

    pub fn status(&self) -> Value {
        let mut v = self.info.lock().map(|i| i.clone()).unwrap_or_default();
        v["running"] = self
            .running
            .load(std::sync::atomic::Ordering::SeqCst)
            .into();
        v["busy"] = self.busy.try_lock().is_err().into();
        v
    }

    pub fn wake(&self) {
        self.wake.notify_one();
    }

    pub fn request_check(&self) -> Result<(), String> {
        let mut m = self.manual.lock().map_err(|_| "잠금 실패".to_string())?;
        let now = now_epoch();
        if now - m.1 < 5.0 {
            return Err("수동 조회는 5초 뒤 다시 할 수 있습니다".into());
        }
        m.1 = now;
        m.0 = true;
        drop(m);
        self.wake.notify_one();
        Ok(())
    }

    /// 켤 때 한 번 — 설정 간격마다(깨우면 바로) 확인
    pub fn start(self: &Arc<Self>, app: Arc<App>) {
        let me = self.clone();
        tokio::spawn(async move {
            me.running.store(true, std::sync::atomic::Ordering::SeqCst);
            loop {
                let manual = me
                    .manual
                    .lock()
                    .map(|mut m| std::mem::take(&mut m.0))
                    .unwrap_or(false);
                me.check(&app, manual).await;
                let interval = me
                    .store
                    .read()
                    .ok()
                    .and_then(|c| c["interval_sec"].as_u64())
                    .unwrap_or(60);
                me.set_info(|i| i["next_check"] = (now_epoch() + interval as f64).into());
                let _ =
                    tokio::time::timeout(Duration::from_secs(interval), me.wake.notified()).await;
            }
        });
    }

    async fn read_rain(
        &self,
        app: &Arc<App>,
        cfg: &Map<String, Value>,
        now: f64,
    ) -> Result<Value, String> {
        let hours = cfg["hours"].as_u64().unwrap_or(6) as usize;
        let stale = cfg["stale_sec"].as_f64().unwrap_or(1800.0);
        let mode = cfg["source_mode"].as_str().unwrap_or("auto");
        let direct = || {
            let a = app.clone();
            async move {
                tokio::task::spawn_blocking(move || direct_rain(&a, hours, stale, now))
                    .await
                    .unwrap_or_else(|_| Err("기상청 초단기예측 직접 조회 실패".into()))
            }
        };
        if mode == "direct" {
            return direct().await;
        }
        let m = async {
            monitor_health(app, "forecast", stale, now).await?;
            let d = monitor_json(app, &format!("/api/forecast?hours={hours}&sigun=all")).await?;
            monitor_rain_from(&d, hours, stale, now)
        }
        .await;
        match m {
            Err(_) if mode == "auto" => direct().await,
            r => r,
        }
    }

    async fn read_warnings(
        &self,
        app: &Arc<App>,
        cfg: &Map<String, Value>,
        now: f64,
    ) -> Result<Value, String> {
        let stale = cfg["stale_sec"].as_f64().unwrap_or(1800.0);
        let mode = cfg["source_mode"].as_str().unwrap_or("auto");
        let direct = || {
            let a = app.clone();
            async move {
                tokio::task::spawn_blocking(move || direct_warnings(&a, stale, now))
                    .await
                    .unwrap_or_else(|_| Err("기상청 특보 직접 조회 실패".into()))
            }
        };
        if mode == "direct" {
            return direct().await;
        }
        let m = async {
            monitor_health(app, "alerts", stale, now).await?;
            monitor_warnings_from(&monitor_json(app, "/api/alerts").await?, stale, now)
        }
        .await;
        match m {
            Err(_) if mode == "auto" => direct().await,
            r => r,
        }
    }

    fn recipients(cfg: &Map<String, Value>, allowed: &[i64]) -> Vec<i64> {
        let mut v: Vec<i64> = cfg["recipients"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
            .filter(|c| allowed.contains(c))
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// 한 번 확인 — 이미 도는 중이면 false
    pub async fn check(&self, app: &Arc<App>, manual: bool) -> bool {
        let Ok(_g) = self.busy.try_lock() else {
            return false;
        };
        match self.check_inner(app, manual).await {
            Ok(()) => true,
            Err(e) => {
                self.set_info(|i| i["error"] = format!("감시 저장/설정 오류 · {e}").into());
                false
            }
        }
    }

    async fn check_inner(&self, app: &Arc<App>, manual: bool) -> Result<(), String> {
        let now = now_epoch();
        let cfg = self.store.read()?;
        let on = |k: &str| cfg[k].as_bool().unwrap_or(false);
        let db = db_open(&self.state_path).map_err(|_| "DatabaseError")?;
        if !on("enabled") && !manual {
            let n = count(&db);
            self.set_info(|i| {
                i["pending"] = n.into();
                i["error"] = "".into();
            });
            return Ok(());
        }
        let mut state: Map<String, Value> = db
            .query_row("SELECT body FROM state WHERE id=1", [], |r| {
                r.get::<_, String>(0)
            })
            .ok()
            .map(|b| serde_json::from_str::<Value>(&b))
            .transpose()
            .map_err(|_| "ValueError")?
            .map(|v| v.as_object().cloned().ok_or("ValueError"))
            .transpose()?
            .unwrap_or_default();
        drop(db);
        let allowed = crate::telegram::allowed_chats(app);
        let tg = on("enabled") && on("telegram_on");
        if tg {
            self.deliver(app, now).await?;
        }
        let mut channels = Map::new();
        let mut events: Vec<(&str, String)> = vec![];
        for kind in ["rain", "warnings"] {
            if !on(if kind == "rain" {
                "rain_on"
            } else {
                "warnings_on"
            }) {
                channels.insert(kind.into(), json!({"enabled": false, "error": ""}));
                continue;
            }
            let r = if kind == "rain" {
                self.read_rain(app, &cfg, now).await
            } else {
                self.read_warnings(app, &cfg, now).await
            };
            let r = r.and_then(|data| {
                let t = if kind == "rain" {
                    apply_rain(&mut state, &data, &cfg)?
                } else {
                    apply_warnings(&mut state, &data)?
                };
                Ok((data, t))
            });
            match r {
                Ok((data, t)) => {
                    channels.insert(
                        kind.into(),
                        json!({"enabled": true, "error": "", "data": data}),
                    );
                    if let Some(t) = t {
                        let cut: String = t.chars().take(3800).collect();
                        events.push((
                            kind,
                            if t.chars().count() > 3800 {
                                cut + "\n… 나머지는 대시보드 확인"
                            } else {
                                cut
                            },
                        ));
                    }
                }
                Err(e) => {
                    state.remove(if kind == "rain" {
                        "rain_low"
                    } else {
                        "warnings_candidate"
                    }); // 받아 둔 기준선은 지우지 않는다
                    channels.insert(
                        kind.into(),
                        json!({"enabled": true, "error": format!("자료 오류 · {e}")}),
                    );
                }
            }
        }
        let recipients = Self::recipients(&cfg, &allowed);
        if tg {
            let db = db_open(&self.state_path).map_err(|_| "DatabaseError")?;
            if count(&db) + (events.len() * recipients.len()) as i64 > 500 {
                return Err("ValueError".into()); // outbox full
            }
        }
        let mut prepared = vec![];
        for (kind, text) in events {
            let mut media = String::new();
            if kind == "warnings" && tg && !recipients.is_empty() {
                match self.alert_map(app, now).await {
                    Some(p) => media = p,
                    None => {
                        if let Some(c) = channels.get_mut(kind) {
                            c["map_error"] = "특보 지도 생성 실패".into();
                        }
                    }
                }
            }
            prepared.push((kind, text, media));
        }
        {
            let mut db = db_open(&self.state_path).map_err(|_| "DatabaseError")?;
            let tx = db.transaction().map_err(|_| "DatabaseError")?;
            if tg {
                for (kind, text, media) in &prepared {
                    for cid in &recipients {
                        tx.execute("INSERT INTO outbox (cid, body, image, kind, media_path) VALUES (?1, ?2, ?3, ?4, ?5)", rusqlite::params![cid, text, on("image") as i64, kind, media]).map_err(|_| "DatabaseError")?;
                    }
                }
            }
            if on("enabled") {
                tx.execute(
                    "INSERT OR REPLACE INTO state (id, body) VALUES (1, ?1)",
                    [Value::Object(state).to_string()],
                )
                .map_err(|_| "DatabaseError")?;
            }
            tx.commit().map_err(|_| "DatabaseError")?;
        }
        self.set_info(|i| {
            i["error"] = "".into();
            i["last_check"] = now.into();
            i["channels"] = Value::Object(channels);
        });
        if tg {
            self.deliver(app, now).await?;
        }
        let n = db_open(&self.state_path).map(|c| count(&c)).unwrap_or(0);
        self.set_info(|i| i["pending"] = n.into());
        Ok(())
    }

    /// 지금 특보 지도 — 줄(`alert`, 빈 특보도)로 만들어 watch_media 에 사본
    async fn alert_map(&self, app: &Arc<App>, now: f64) -> Option<String> {
        let mut a = Map::new();
        a.insert("include_empty".into(), true.into());
        a.insert(
            "_watch_event".into(),
            format!("{}", (now * 1e9) as i128).into(),
        );
        let r = app.queue.make("alert", a).await.ok()?;
        let src = app
            .conf
            .output
            .join(r["names"].as_array()?.first()?.as_str()?);
        let meta = std::fs::metadata(&src).ok()?;
        if !src
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
            || meta.len() > 20 * 1024 * 1024
        {
            return None;
        }
        let dir = self.media_dir();
        std::fs::create_dir_all(&dir).ok()?;
        let mut rnd = [0u8; 6];
        let _ = getrandom::getrandom(&mut rnd);
        let dst = dir.join(format!(
            "alert-{}-{}.png",
            (now * 1000.0) as i64,
            rnd.iter().map(|b| format!("{b:02x}")).collect::<String>()
        ));
        let tmp = dir.join(format!(
            ".alert_{}.tmp",
            rnd.iter().map(|b| format!("{b:02x}")).collect::<String>()
        ));
        std::fs::copy(&src, &tmp).ok()?;
        std::fs::rename(&tmp, &dst).ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dst, std::fs::Permissions::from_mode(0o600));
        }
        Some(dst.to_string_lossy().to_string())
    }

    fn remove_map_if_unreferenced(&self, db: &rusqlite::Connection, media: &str) {
        if media.is_empty()
            || db
                .query_row(
                    "SELECT 1 FROM outbox WHERE media_path=?1 LIMIT 1",
                    [media],
                    |_| Ok(()),
                )
                .is_ok()
        {
            return;
        }
        let p = Path::new(media);
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if p.parent() == Some(self.media_dir().as_path())
            && name.starts_with("alert-")
            && name.ends_with(".png")
        {
            let _ = std::fs::remove_file(p);
        }
    }

    async fn deliver(&self, app: &Arc<App>, now: f64) -> Result<(), String> {
        let rows: Vec<Row> = {
            let db = db_open(&self.state_path).map_err(|_| "DatabaseError")?;
            let mut st = db.prepare("SELECT id, cid, body, image, attempts, next_at, kind, media_path FROM outbox ORDER BY id").map_err(|_| "DatabaseError")?;
            st.query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                ))
            })
            .map_err(|_| "DatabaseError")?
            .filter_map(Result::ok)
            .collect()
        };
        let mut blocked: Vec<i64> = vec![];
        for (oid, cid, text, image, attempts, due, kind, media) in rows {
            let cur = self.store.read()?; // 보내기마다 허용 · 스위치를 다시 읽는다
            if cur["enabled"] != true || cur["telegram_on"] != true {
                break;
            }
            let ch = match kind.as_str() {
                "rain" => Some("rain_on"),
                "warnings" => Some("warnings_on"),
                _ => None,
            };
            let in_rec = cur["recipients"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x.as_i64() == Some(cid)));
            if ch.is_none_or(|c| cur[c] != true)
                || !in_rec
                || !crate::telegram::allowed_chats(app).contains(&cid)
            {
                if let Ok(db) = db_open(&self.state_path) {
                    let _ = db.execute("DELETE FROM outbox WHERE id=?1", [oid]);
                    self.remove_map_if_unreferenced(&db, &media);
                }
                continue;
            }
            if blocked.contains(&cid) || due > now {
                blocked.push(cid);
                continue;
            }
            let ok = send(
                app,
                self,
                cid,
                &text,
                image != 0 && cur["image"] == true,
                (!media.is_empty()).then_some(media.as_str()),
            )
            .await;
            let db = db_open(&self.state_path).map_err(|_| "DatabaseError")?;
            if ok {
                let _ = db.execute("DELETE FROM outbox WHERE id=?1", [oid]);
                self.set_info(|i| {
                    i["last_sent"] = now.into();
                    i["delivery_error"] = "".into();
                });
                self.remove_map_if_unreferenced(&db, &media);
            } else {
                let next = now + (60.0 * 2f64.powi(attempts.min(6) as i32)).min(3600.0);
                let _ = db.execute(
                    "UPDATE outbox SET attempts=?1, next_at=?2 WHERE id=?3",
                    rusqlite::params![attempts + 1, next, oid],
                );
                self.set_info(|i| i["delivery_error"] = "텔레그램 전송 실패 · 재시도 대기".into());
                blocked.push(cid);
            }
        }
        Ok(())
    }

    /// 시험 전송 — 60초에 한 번
    pub async fn test_send(&self, app: &Arc<App>) -> Result<Value, String> {
        let Ok(_g) = self.busy.try_lock() else {
            return Err("감시 처리 중입니다. 잠시 뒤 시도하세요".into());
        };
        let now = now_epoch();
        {
            let m = self.manual.lock().map_err(|_| "잠금 실패".to_string())?;
            if now - m.2 < 60.0 {
                return Err("테스트 전송은 60초 뒤 다시 할 수 있습니다".into());
            }
        }
        let cfg = self.store.read()?;
        let rec = Self::recipients(&cfg, &crate::telegram::allowed_chats(app));
        if rec.is_empty() {
            return Err("허용된 수신 대화방을 먼저 선택하세요".into());
        }
        if let Ok(mut m) = self.manual.lock() {
            m.2 = now;
        }
        let text = format!(
            "NAS 기상 감시 테스트 · {}",
            kst_fmt(now, "%Y-%m-%d %H:%M KST")
        );
        let (mut sent, mut failed) = (0, 0);
        for cid in rec {
            if send(app, self, cid, &text, cfg["image"] == true, None).await {
                sent += 1;
            } else {
                failed += 1;
            }
        }
        Ok(json!({"ok": sent + failed > 0 && failed == 0, "sent": sent, "failed": failed}))
    }
}

/// 글 → 감시 카드 그림(PNG) — 1000 폭, 34글자로 줄 바꿈, 110줄까지
pub fn card_png(text: &str) -> Option<Vec<u8>> {
    let (reg, _) = jaenan_reports::alert_img::font_pair()?;
    let pen = jaenan_reports::alert_img::Pen {
        font: &reg,
        em: 26.0,
    };
    let mut lines: Vec<String> = vec![];
    for l in text.lines() {
        let cs: Vec<char> = l.chars().collect();
        if cs.is_empty() {
            lines.push(String::new());
        }
        for ch in cs.chunks(34) {
            lines.push(ch.iter().collect());
        }
    }
    lines.truncate(110);
    let h = 120 + 38 * lines.len() as u32;
    let mut img = image::RgbImage::from_pixel(1000, h, image::Rgb([0xf6, 0xf9, 0xff]));
    for y in 0..=12 {
        for x in 0..1000 {
            img.put_pixel(x, y.min(h - 1), image::Rgb([0x17, 0x64, 0xb7]));
        }
    }
    for (i, l) in lines.iter().enumerate() {
        pen.draw(
            &mut img,
            40.0,
            45.0 + 38.0 * i as f32,
            l,
            [0x19, 0x32, 0x4d],
        );
    }
    let mut out = vec![];
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// 보내기(watch_service.telegram_send) — 허용한 대화방 · 토큰이 있을 때만. 특보 지도는 사진, 강수는 글 · 카드 그림
async fn send(
    app: &Arc<App>,
    w: &Watch,
    cid: i64,
    text: &str,
    image: bool,
    map: Option<&str>,
) -> bool {
    if !crate::telegram::allowed_chats(app).contains(&cid) || crate::telegram::token().is_empty() {
        return false;
    }
    let bot = &app.bot;
    if let Some(m) = map {
        let p = PathBuf::from(m);
        if p.parent() != Some(w.media_dir().as_path())
            || !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"))
            || !p.is_file()
        {
            return false;
        }
        let cap = if text.chars().count() <= 900 {
            text.to_string()
        } else {
            text.chars().take(875).collect::<String>() + "\n… 전체 현황은 첨부 지도"
        };
        return bot.preview(cid, &[p], &cap).await["ok"] == true;
    }
    if !image {
        return bot.say(cid, text).await["ok"] == true;
    }
    let t = text.to_string();
    let Ok(Some(png)) = tokio::task::spawn_blocking(move || card_png(&t)).await else {
        return bot.say(cid, text).await["ok"] == true;
    };
    let mut rnd = [0u8; 6];
    let _ = getrandom::getrandom(&mut rnd);
    let dir = std::env::temp_dir().join(format!(
        "weather_watch_{}",
        rnd.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ));
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let p = dir.join("watch.png");
    let ok = std::fs::write(&p, &png).is_ok()
        && crate::telegram::allowed_chats(app).contains(&cid)
        && bot
            .preview(cid, &[p], &text.chars().take(1000).collect::<String>())
            .await["ok"]
            == true;
    let _ = std::fs::remove_dir_all(&dir);
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Map<String, Value> {
        defaults()
    }

    #[test]
    fn validates() {
        assert!(
            validate(
                &json!({"enabled": true, "hours": 3, "threshold_mm": 12.5, "recipients": [5, -100]})
            )
            .is_ok()
        );
        assert!(validate(&json!({"hours": 3.0})).is_err());
        assert!(validate(&json!({"hours": 7})).is_err());
        assert!(validate(&json!({"enabled": 1})).is_err());
        assert!(validate(&json!({"zzz": 1})).is_err());
        assert!(validate(&json!({"recipients": [0]})).is_err());
        assert!(validate(&json!({"source_mode": "x"})).is_err());
        assert!(validate(&json!([])).is_err());
    }

    #[test]
    fn store_update_dedupes() {
        let d = std::env::temp_dir().join(format!("gnrs-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let s = Store {
            path: d.join("w.json"),
            lock: Mutex::new(()),
        };
        assert_eq!(s.read().unwrap()["enabled"], false);
        let r = s
            .update(&json!({"enabled": true, "recipients": [3, 3, 4]}))
            .unwrap();
        assert_eq!(r["recipients"], json!([3, 4]));
        assert_eq!(s.read().unwrap()["enabled"], true);
    }

    #[test]
    fn g_format() {
        assert_eq!(fmt_g(20.0), "20");
        assert_eq!(fmt_g(12.5), "12.5");
        assert_eq!(fmt_g(12.345678), "12.3457");
    }

    #[test]
    fn freshness() {
        let now = kst_epoch("202612071700").unwrap();
        assert!(fresh("2026-12-07 16:50", 1800.0, now).is_ok());
        assert!(fresh("202612071600", 1800.0, now).is_err());
        assert!(fresh("202612071710", 1800.0, now).is_err());
        assert!(fresh("x", 1800.0, now).is_err());
    }

    #[test]
    fn rain_rules() {
        let mut st = Map::new();
        let d = |stamp: f64, peak: f64| json!({"stamp": stamp, "peak": peak, "sigun": "창원", "emd": "의창동", "at": "18시", "tmfc": "202612071700", "source": "gn-monitor"});
        assert!(
            apply_rain(&mut st, &d(100.0, 25.0), &cfg())
                .unwrap()
                .unwrap()
                .starts_with("강수 예측 기준 초과 · 25mm (기준 20mm)")
        );
        assert!(
            apply_rain(&mut st, &d(160.0, 30.0), &cfg())
                .unwrap()
                .is_none()
        ); // 10mm 더 오르지 않았다
        assert!(
            apply_rain(&mut st, &d(220.0, 35.0), &cfg())
                .unwrap()
                .is_some()
        );
        assert!(apply_rain(&mut st, &d(200.0, 50.0), &cfg()).is_err()); // 이전 발표
        assert!(
            apply_rain(&mut st, &d(300.0, 5.0), &cfg())
                .unwrap()
                .is_none()
        );
        assert!(
            apply_rain(&mut st, &d(340.0, 5.0), &cfg())
                .unwrap()
                .is_none()
        );
        assert!(st["rain_base"].is_null()); // 30초 넘게 밑 — 풀림
        assert!(
            apply_rain(&mut st, &d(400.0, 21.0), &cfg())
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn warning_rules() {
        let mut st = Map::new();
        let d = |stamp: f64, items: Value| json!({"stamp": stamp, "items": items});
        assert!(
            apply_warnings(&mut st, &d(1.0, json!({"호우주의보 | 창원": "a"})))
                .unwrap()
                .is_none()
        ); // 첫 기준
        let t = apply_warnings(
            &mut st,
            &d(
                2.0,
                json!({"호우주의보 | 창원": "b", "강풍주의보 | 거제": "c"}),
            ),
        )
        .unwrap()
        .unwrap();
        assert!(
            t.contains("[변경] 호우주의보 | 창원 · b")
                && t.contains("[신규] 강풍주의보 | 거제 · c"),
            "{t}"
        );
        // 모두 풀림 — 30초 뒤에도 같을 때만
        assert!(
            apply_warnings(&mut st, &d(10.0, json!({})))
                .unwrap()
                .is_none()
        );
        assert!(
            apply_warnings(&mut st, &d(20.0, json!({})))
                .unwrap()
                .is_none()
        );
        let t = apply_warnings(&mut st, &d(45.0, json!({})))
            .unwrap()
            .unwrap();
        assert!(t.contains("[해제] 강풍주의보 | 거제"));
    }

    #[test]
    fn monitor_parsing() {
        let now = kst_epoch("202612071705").unwrap();
        let f = json!({"tmfc": "202612071700", "labels": ["18", "19"], "emd_sigun": [{"sigun": "창원", "emd": "가", "d": [1.0, 3.0]}, {"sigun": "김해", "emd": "나", "d": [7, 2]}]});
        let r = monitor_rain_from(&f, 2, 1800.0, now).unwrap();
        assert_eq!(
            (r["peak"].as_f64(), r["emd"].as_str(), r["at"].as_str()),
            (Some(7.0), Some("나"), Some("18시"))
        );
        assert!(
            monitor_rain_from(
                &json!({"tmfc": "202612071700", "labels": ["1"], "emd_sigun": [{"d": [null]}]}),
                1,
                1800.0,
                now
            )
            .is_err()
        );
        let a = json!({"fetched_at": "2026-12-07 17:04", "data": {"groups": [{"name": "호우주의보", "regions": ["창원"], "lv": "주의보", "tmfc": "17:00"}], "pending": [{"tmef": "202612081159", "name": "강풍 예비특보", "reg": "거제", "kind": "강풍"}]}});
        let w = monitor_warnings_from(&a, 1800.0, now).unwrap();
        assert_eq!(w["items"]["호우주의보 | 창원"], "주의보 · 발표 17:00");
        assert_eq!(
            w["items"]["강풍 예비특보 | 거제"],
            "강풍 · 예상 12/08 오전(09~12)"
        );
    }

    #[test]
    fn direct_rows() {
        let lines = vec![
            "11B00000,경상남도,L1080100,창원시,202612071600,202612071700,호우,주의보,발표,0="
                .to_string(),
            "11B00000,합천군,L1081500,합천군남부,202612071600,202612081159,강풍,예비특보,발표,0="
                .to_string(),
            "11B00000,강원도,L000,춘천시,202612071600,202612071700,호우,주의보,발표,0=".to_string(),
        ];
        let m = direct_items(&lines);
        assert_eq!(
            m["호우주의보 | 창원"],
            "호우주의보 · 발표 12/7 16시 / 발효 12/7 17시"
        );
        assert_eq!(
            m["강풍예비특보 | 합천남부"],
            "강풍예비특보 · 예상 12/8 오전(09~12시)"
        );
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn card() {
        if jaenan_reports::alert_img::font_pair().is_some() {
            let png = card_png("줄 하나\n둘").unwrap();
            assert!(png.starts_with(b"\x89PNG"));
        }
    }
}
