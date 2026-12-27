//! 긴급상황보고(한글 없이) — 서버판 `server/jobs.보고서` → `emergency/rhwp_report.만들기`.
//!
//! 서식(template/서버/재난상황과/03_긴급상황보고.template)에 **모양만 갖춘 표 넷**이 그려져 있다 — 특보 · 예측(시군) · 다우지점 · 구분(시군별 강수).
//! 열을 지우고(시간 칸 10 → 쓰는 만큼) 줄을 늘린 뒤 값 · 음영만 채운다. 날짜 머리글은 자리표({오늘} · {전일} · {전일말} · {a0}/{b0} …)를 바꾼다.
//!
//! - 강수 표: `jaenan_core::rtable::build`(기상청 AWS — 서버판처럼 스방 다우지점은 없다)
//! - 특보 표: 강조 특보(codes) 경보 · 주의보 두 줄 고정 + 아래 한 줄 '※ 기타특보현황'(emergency/alerts)
//! - 예측 표: 초단기예측 RN1 격자(nph-dfs_vsrt_grd) — 읍면동별 시각 칸(emergency/forecast)

use crate::climate::{self, Env};
use crate::table::{Rgb, hex, hr_rgb, is_dark, mm, ramp};
use chrono::{Datelike, Duration, NaiveDateTime, Timelike};
use jaenan_core::rtable::{self, Col, Table};
use jaenan_core::{Ctx, SIGUN, alerts, kma, natural};
use jaenan_hwp::{Doc, Run, TableAt};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const TEMPLATE: &str = "template/서버/재난상황과/03_긴급상황보고.template";
/// 서식 제목 글 — 뒤에 보고 시각을 붙인다
const TITLE: &str = "긴급 기상특보에 따른 상황보고";
/// 서식 표의 시간 칸 수 · 예측 시각 칸 수(emergency/rhwp_template)
const HOUR_COLS: usize = 10;
const FC_COLS: usize = 18;
/// 열 자리: 이름 0 · 총계 1 · 일누계 2 · 시간 3~
const TOTAL_COL: u16 = 1;
const HOUR_FIRST: usize = 3;
const RAMP_TOTAL: (Rgb, Rgb) = ([255, 248, 214], [191, 144, 0]);
const RAMP_GREEN: (Rgb, Rgb) = ([229, 245, 224], [0, 100, 40]);
const RAMP_DAWV: (Rgb, Rgb) = ([214, 240, 243], [0, 105, 148]);
const RAMP_HRSUM: (Rgb, Rgb) = ([228, 228, 248], [67, 56, 160]);
const WD: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];

/// 긴급보고 옵션(서버 _긴급설정 · jobs.보고서 기본값)
#[derive(Clone, Debug)]
pub struct ReportArgs {
    /// 강조 특보 코드(W R C D O N V T S Y H F K)
    pub codes: Vec<String>,
    pub rain_days: i64,
    /// '최근 N시간' 모드(rain_mode=hours)
    pub rain_hours: Option<u32>,
    pub per_sigun: usize,
    pub daw_max: usize,
    pub forecast: bool,
    pub interval: u32,
    pub fc_hours: f64,
    pub fc_per: usize,
    pub fc_max: usize,
}
impl Default for ReportArgs {
    fn default() -> Self {
        Self {
            codes: vec!["R".into()],
            rain_days: 2,
            rain_hours: None,
            per_sigun: 3,
            daw_max: 20,
            forecast: true,
            interval: 10,
            fc_hours: 1.0,
            fc_per: 5,
            fc_max: 50,
        }
    }
}

fn code_name(c: &str) -> String {
    match c {
        "W" => "강풍",
        "R" => "호우",
        "C" => "한파",
        "D" => "건조",
        "O" => "해일",
        "N" => "지진해일",
        "V" => "풍랑",
        "T" => "태풍",
        "S" => "대설",
        "Y" => "황사",
        "H" => "폭염",
        "F" => "안개",
        "K" => "열대야",
        x => x,
    }
    .to_string()
}

fn date_lbl(t: NaiveDateTime) -> String {
    format!(
        "{}.{}.({})",
        t.month(),
        t.day(),
        WD[t.weekday().num_days_from_monday() as usize]
    )
}

// ── 특보 ──────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct Alert {
    pub regions: BTreeSet<String>,
    pub details: BTreeSet<String>,
    pub tm_fc: String,
    pub tm_ef: String,
}

/// 경남 발효 특보 {특보명+레벨: …}(나온 차례) — wrg.get_weather_alerts. 조회 실패면 None
pub fn weather_alerts(ctx: &mut Ctx, tm: &str) -> Option<Vec<(String, Alert)>> {
    let url = |t: &str| {
        format!(
            "{}/typ01/url/wrn_now_data.php?fe=f&tm={t}&disp=0&help=0&authKey=",
            natural::API
        )
    };
    let text = kma::get_text(ctx.fetch, &url(tm))?;
    let mut lines = alerts::data_lines(&text);
    for (before, keys) in alerts::pending(&lines, tm) {
        if let Some(t) = kma::get_text(ctx.fetch, &url(&before)) {
            lines.extend(alerts::restore(&alerts::data_lines(&t), &keys, tm));
        }
    }
    let mut out: Vec<(String, Alert)> = vec![];
    for l in lines {
        let v: Vec<String> = l
            .trim_end_matches('=')
            .split(',')
            .map(|x| x.trim().to_string())
            .collect();
        if v.len() < 10 || !alerts::is_gn(&v[1], &v[3]) {
            continue;
        }
        let k = format!("{}{}", v[6], v[7]);
        let i = match out.iter().position(|x| x.0 == k) {
            Some(i) => i,
            None => {
                out.push((
                    k,
                    Alert {
                        tm_fc: v[4].clone(),
                        tm_ef: v[5].clone(),
                        ..Default::default()
                    },
                ));
                out.len() - 1
            }
        };
        out[i].1.regions.insert(alerts::sigun_of(&v[1], &v[3]));
        out[i].1.details.insert(natural::detail_name(&v[1], &v[3]));
    }
    Some(out)
}

fn canon_level(s: &str) -> String {
    if s.contains("중대") {
        "중대경보".into()
    } else if s.contains("주의") {
        "주의보".into()
    } else if s.contains("경보") || s == "경" {
        "경보".into()
    } else {
        s.into()
    }
}
fn parse_type(a: &str) -> (String, String) {
    for suf in ["중대경보", "주의보", "경보", "중대", "주의", "경"] {
        if let Some(k) = a.strip_suffix(suf) {
            return (k.into(), canon_level(suf));
        }
    }
    (a.into(), String::new())
}
/// '202607191920' → '7.19. 19:20'
fn alert_time(raw: &str) -> String {
    let r = raw.trim();
    if r.len() < 12 {
        return r.chars().take(12).collect();
    }
    match (r[4..6].parse::<u32>(), r[6..8].parse::<u32>()) {
        (Ok(m), Ok(d)) => format!("{m}.{d}. {}:{}", &r[8..10], &r[10..12]),
        _ => r.into(),
    }
}
const SEA: [&str; 5] = ["바다", "해상", "연안", "근해", "먼바다"];
fn is_sea(d: &str) -> bool {
    SEA.iter().any(|k| d.contains(k))
}
fn split_sigun(d: &str) -> String {
    if is_sea(d) {
        return String::new();
    }
    SIGUN
        .iter()
        .find(|c| d.starts_with(**c))
        .map(|c| c.to_string())
        .unwrap_or_else(|| d.to_string())
}

/// 강조 특보 표 — 줄마다 [특보(첫 줄만), 수준, 발표, 발효, 해당 지역] · 지역 조각(윗첨자) · 특보명 세로 합치기(build_alert_struct)
pub struct AlertTable {
    pub rows: Vec<[String; 5]>,
    pub runs: Vec<Option<Vec<(String, bool)>>>,
    pub groups: Vec<(usize, usize)>,
}

pub fn alert_struct(codes: &[String], al: &[(String, Alert)]) -> Option<AlertTable> {
    let mut t = AlertTable {
        rows: vec![],
        runs: vec![],
        groups: vec![],
    };
    for code in codes {
        let name = code_name(code);
        let mut by: BTreeMap<String, &Alert> = BTreeMap::new();
        for (k, a) in al {
            if let Some(suf) = k.strip_prefix(name.as_str()) {
                by.insert(canon_level(suf), a);
            }
        }
        let start = t.rows.len();
        let mut levels = vec!["경보", "주의보"];
        if by.contains_key("중대경보") {
            levels.insert(0, "중대경보");
        }
        for (i, lvl) in levels.iter().enumerate() {
            let (runs, regions, fc, ef) = match by.get(*lvl) {
                Some(a) => {
                    let mut d: Vec<String> = if a.details.is_empty() {
                        a.regions.iter().cloned().collect()
                    } else {
                        a.details.iter().cloned().collect()
                    };
                    d.sort();
                    let r = natural::region_runs(&d, ", ");
                    let p = natural::runs_plain(&r);
                    (Some(r), p, alert_time(&a.tm_fc), alert_time(&a.tm_ef))
                }
                None => (None, String::new(), String::new(), String::new()),
            };
            t.rows.push([
                if i == 0 { name.clone() } else { String::new() },
                lvl.to_string(),
                fc,
                ef,
                regions,
            ]);
            t.runs.push(runs);
        }
        t.groups.push((start, levels.len()));
    }
    (!t.rows.is_empty()).then_some(t)
}

/// '※ 기타특보현황 : 풍랑주의보(1개소), 폭염주의보(18개 시군)' — 강조하지 않은 특보 개수만 한 줄(build_alert_note one_line)
#[allow(clippy::type_complexity)]
pub fn alert_note(codes: &[String], al: &[(String, Alert)]) -> String {
    let sel: BTreeSet<String> = codes.iter().map(|c| code_name(c)).collect();
    let mut items: Vec<((String, String), (BTreeSet<String>, BTreeSet<String>))> = vec![];
    for (k, a) in al {
        let (name, lvl) = parse_type(k);
        if lvl.is_empty() || sel.contains(&name) {
            continue;
        }
        let regs: BTreeSet<String> = if a.details.is_empty() {
            a.regions.clone()
        } else {
            a.details.clone()
        };
        if regs.is_empty() {
            continue;
        }
        let land: BTreeSet<String> = regs.iter().filter(|d| !is_sea(d)).cloned().collect();
        let key = (name, lvl);
        match items.iter_mut().find(|x| x.0 == key) {
            Some(x) => {
                x.1.0.extend(land);
                x.1.1.extend(regs);
            }
            None => items.push((key, (land, regs))),
        }
    }
    if items.is_empty() {
        return String::new();
    }
    let names: Vec<String> = items
        .iter()
        .map(|x| format!("{}{}", x.0.0, x.0.1))
        .collect();
    let order = alerts::sort_alert_types(&names);
    let mut keys: Vec<usize> = (0..items.len()).collect();
    keys.sort_by_key(|i| order.iter().position(|o| *o == names[*i]).unwrap_or(999));
    let parts: Vec<String> = keys
        .iter()
        .map(|i| {
            let ((name, lvl), (land, all)) = &items[*i];
            if land.is_empty() {
                format!("{name}{lvl}({}개소)", all.len())
            } else {
                let n = land
                    .iter()
                    .map(|d| split_sigun(d))
                    .filter(|s| !s.is_empty())
                    .collect::<BTreeSet<_>>()
                    .len();
                format!("{name}{lvl}({n}개 시군)")
            }
        })
        .collect();
    format!("※ 기타특보현황 : {}", parts.join(", "))
}

// ── 초단기예측(읍면동) ─────────────────────────────────────────────────────

pub struct Forecast {
    pub tmfc: NaiveDateTime,
    pub times: Vec<NaiveDateTime>,
    pub interval: u32,
    /// (시군, 읍면동, 시각마다 값(못 받은 시각은 None), 받은 것 가운데 가장 큰 값)
    pub points: Vec<(String, String, Vec<Option<f64>>, f64)>,
    /// 점마다 예상 누적 — 선행 1시간 구간마다 한 번씩만 더한다(칸을 더하면 같은 값이 겹친다). 못 받은 시간은 빠진 합(`missed`)
    pub totals: Vec<f64>,
    /// 점마다 격자 (x, y)
    pub xy: Vec<(i64, i64)>,
    /// 선행 시간(1, 2, …) — 차례대로
    pub leads: Vec<i64>,
    /// 선행 시간별 전체 격자(못 받으면 None) · 격자 폭
    pub grids: BTreeMap<i64, Option<Vec<f64>>>,
    pub gw: i64,
    /// 못 받은 선행 시간 — 비면 다 받았다(통째로 못 받은 것은 `forecast_table` 이 None)
    pub missed: Vec<i64>,
}

/// 못 받은 예측 칸에 적는 글 — '-'(비 없음)와 다르게
pub(crate) const MISS: &str = "받지 못함";
/// 만들지 못한 까닭 — 자료가 '없는' 것이 아니라 못 받은 것
pub(crate) const RAIN_NONE: &str = "강수 자료를 받지 못했습니다";
pub(crate) const FC_NONE: &str = "초단기예측을 받지 못했습니다";
/// 초단기예측을 통째로 못 받았을 때의 알림 한 줄
pub(crate) const FC_FAIL: &str =
    "초단기예측을 받지 못함 — 예측 자리에 '받지 못함'으로 적음. 기상청에서 직접 확인";

impl Forecast {
    /// '6시간 중 2시간 받지 못함' — 다 받았으면 None
    pub fn missed_text(&self) -> Option<String> {
        (!self.missed.is_empty()).then(|| {
            format!(
                "{}시간 중 {}시간 {MISS}",
                self.leads.len(),
                self.missed.len()
            )
        })
    }
    /// 일부 시간만 받았으면 알림 한 줄(보고서 · 그림마다)
    pub fn note_missed(&self) {
        let Some(t) = self.missed_text() else { return };
        let at: Vec<String> = self
            .missed
            .iter()
            .map(|l| format!("{}시", (self.tmfc + Duration::hours(*l)).hour()))
            .collect();
        jaenan_core::temps::push_note(format!(
            "초단기예측 {t}({}) — 누적은 받은 시간만 더한 값. 기상청에서 직접 확인",
            at.join(" · ")
        ));
    }
}

/// RN1 격자(37697개) — 실패면 None(fetch_vsrt_grid, 두 번)
fn vsrt_grid(ctx: &mut Ctx, tmfc: &str, tmef: &str) -> Option<Vec<f64>> {
    let url = format!(
        "https://apihub-pub.kma.go.kr/api/typ01/cgi-bin/url/nph-dfs_vsrt_grd?tmfc={tmfc}&tmef={tmef}&vars=RN1&authKey="
    );
    for _ in 0..2 {
        if let Some(t) = kma::get_text(ctx.fetch, &url) {
            let v: Vec<f64> = t
                .replace('\n', ",")
                .split(',')
                .filter_map(|x| x.trim().parse().ok())
                .collect();
            if v.len() > 1000 {
                return Some(v);
            }
        }
    }
    None
}

/// 초단기예측 읍면동 표 자료(build_forecast_table) — 발표 = 기준 -20분 10분 내림, 칸이 18 을 넘으면 간격을 넓힌다
pub fn forecast_table(
    ctx: &mut Ctx,
    root: &Path,
    interval: u32,
    hours: f64,
    base: NaiveDateTime,
) -> Option<Forecast> {
    let j: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("template/gyeongnam_grids.json")).ok()?)
            .ok()?;
    let gw = j["grid_width"].as_i64().unwrap_or(149);
    let mut interval = interval.max(10);
    let total = (hours * 60.0) as u32;
    if total / interval > FC_COLS as u32 {
        interval = ((total as f64 / FC_COLS as f64 / 10.0).ceil() as u32) * 10;
    }
    let steps = 1.max((total / interval).min(36));
    let t = base - Duration::minutes(20);
    let tmfc = t.with_minute(t.minute() / 10 * 10)?.with_second(0)?;
    let times: Vec<NaiveDateTime> = (1..=steps)
        .map(|k| tmfc + Duration::minutes((interval * k) as i64))
        .collect();
    let mut by_lead: BTreeMap<i64, Option<Vec<f64>>> = BTreeMap::new();
    let mut lead_of = vec![];
    for t in &times {
        let mins = (*t - tmfc).num_seconds() as f64 / 60.0;
        let lh = 1.max((mins / 60.0).ceil() as i64);
        if let std::collections::btree_map::Entry::Vacant(e) = by_lead.entry(lh) {
            let q = tmfc.with_minute(0)? + Duration::hours(lh);
            let g = vsrt_grid(
                ctx,
                &tmfc.format("%Y%m%d%H%M").to_string(),
                &q.format("%Y%m%d%H%M").to_string(),
            );
            e.insert(g);
        }
        lead_of.push(lh);
    }
    if by_lead.values().all(|g| g.is_none()) {
        return None;
    }
    let (mut points, mut totals, mut xy) = (vec![], vec![], vec![]);
    let mut got: BTreeSet<i64> = BTreeSet::new(); // 값이 하나라도 있는 선행 시간
    for sg in SIGUN {
        for cell in j["sigun_grids"][sg].as_array().into_iter().flatten() {
            let (x, y) = (
                cell["xy"][0].as_i64().unwrap_or(0),
                cell["xy"][1].as_i64().unwrap_or(0),
            );
            let i = (y - 1) * gw + (x - 1);
            // 못 받은 격자 · 결측(-99)은 None — 0(비 없음)으로 채우지 않는다
            let at = |g: &Option<Vec<f64>>| {
                g.as_ref()
                    .and_then(|g| (i >= 0).then(|| g.get(i as usize)).flatten())
                    .copied()
                    .filter(|v| *v >= 0.0)
            };
            let vals: Vec<Option<f64>> = lead_of.iter().map(|lh| at(&by_lead[lh])).collect();
            let peak = vals.iter().flatten().cloned().fold(0.0, f64::max);
            totals.push(by_lead.values().filter_map(&at).sum());
            got.extend(by_lead.iter().filter(|x| at(x.1).is_some()).map(|x| *x.0));
            xy.push((x, y));
            points.push((
                sg.to_string(),
                cell["emd"].as_str().unwrap_or("").to_string(),
                vals,
                peak,
            ));
        }
    }
    let leads: Vec<i64> = by_lead.keys().copied().collect();
    let missed: Vec<i64> = leads.iter().copied().filter(|l| !got.contains(l)).collect();
    if missed.len() == leads.len() {
        return None;
    }
    Some(Forecast {
        tmfc,
        times,
        interval,
        points,
        totals,
        xy,
        leads,
        grids: by_lead,
        gw,
        missed,
    })
}

fn mm_int(v: f64) -> String {
    let n = jaenan_core::short::py_round(v);
    if n != 0 { n.to_string() } else { "-".into() }
}
fn level_fill(v: Option<f64>) -> Option<Rgb> {
    match v {
        Some(v) if v > 0.0 => Some(if v < 10.0 {
            [218, 236, 247]
        } else if v < 30.0 {
            [146, 196, 230]
        } else if v < 60.0 {
            [73, 143, 205]
        } else {
            [31, 96, 163]
        }),
        _ => None,
    }
}
fn cell_num(s: &str) -> Option<f64> {
    let s = s.trim();
    s.parse().ok().or_else(|| {
        regex::Regex::new(r"\(([\d.]+)\)")
            .unwrap()
            .captures(s)
            .and_then(|c| c[1].parse().ok())
    })
}

/// 예측 표 줄 — 비 오는 읍면동만, 시군 강수 순위, 시군당 per · 모두 max(forecast_to_df · _group_forecast)
#[allow(clippy::type_complexity)]
fn forecast_rows(f: &Forecast, per: usize, max: usize) -> Vec<Vec<String>> {
    let mut by: Vec<(String, Vec<&(String, String, Vec<Option<f64>>, f64)>)> = vec![];
    for p in f.points.iter().filter(|p| p.3 > 0.0) {
        match by.iter_mut().find(|x| x.0 == p.0) {
            Some(x) => x.1.push(p),
            None => by.push((p.0.clone(), vec![p])),
        }
    }
    for x in by.iter_mut() {
        x.1.sort_by(|a, b| b.3.partial_cmp(&a.3).unwrap_or(std::cmp::Ordering::Equal));
    }
    by.sort_by(|a, b| {
        b.1[0]
            .3
            .partial_cmp(&a.1[0].3)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut out = vec![];
    'o: for (sg, ps) in &by {
        for (k, p) in ps.iter().take(per).enumerate() {
            if out.len() >= max {
                break 'o;
            }
            let mut r = vec![if k == 0 { sg.clone() } else { String::new() }, p.1.clone()];
            r.extend(p.2.iter().map(|v| v.map_or(MISS.into(), mm_int)));
            out.push(r);
        }
    }
    if out.is_empty() {
        let dry = if f.missed.is_empty() {
            "예측 강수 없음"
        } else {
            "받은 시간은 강수 없음"
        };
        let mut r = vec!["-".to_string(), dry.into()];
        r.extend((0..f.times.len()).map(|i| {
            if f.points.iter().all(|p| p.2[i].is_none()) {
                MISS.into()
            } else {
                String::new()
            }
        }));
        out.push(r);
    }
    out
}

// ── 강수 표 구조(_rain_hwp_struct · _daw_hwp_struct) ──────────────────────

#[derive(Clone, Debug)]
enum Rich {
    /// 시군 두 글자(윗첨자) + 지점명
    Sup(String, String),
    /// 값 + 관측 시각 차이(윗첨자)
    ValSup(String, String),
}

struct Struct {
    top: Vec<String>,
    sub: Vec<String>,
    data: Vec<Vec<String>>,
    fills: Vec<Vec<Option<Rgb>>>,
    rich: Vec<Vec<Option<Rich>>>,
    /// 오늘 묶음 (일누계 칸, 마지막 시간 칸)
    hmerge: (usize, usize),
    vmerge: Vec<usize>,
    widths: Vec<f64>,
}

fn col_max(vs: impl Iterator<Item = f64>) -> f64 {
    vs.filter(|v| *v != 0.0).fold(0.0, f64::max)
}
/// 시간 칸 색칠 — 두 시간 넘게 묶은 칸은 그 칸 최댓값 대비(보라), 1시간 칸은 시우량 절대 임계(colors._hour_fill_fn)
pub(crate) fn hour_fill<'a>(
    cols: &'a [Col],
    rows: &[&[f64]],
) -> impl Fn(usize, f64) -> Option<Rgb> + 'a {
    let mx: Vec<f64> = cols
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if c.is_group() {
                rows.iter()
                    .filter_map(|r| r.get(i).copied())
                    .fold(0f64, f64::max)
            } else {
                0.0
            }
        })
        .collect();
    move |i, v| {
        if cols[i].is_group() {
            ramp(v, mx[i], RAMP_HRSUM, 10.0)
        } else {
            hr_rgb(v)
        }
    }
}

fn rain_struct(t: &Table) -> Struct {
    let hl: Vec<String> = t.cols.iter().map(|c| c.label.clone()).collect();
    let n = hl.len();
    let has_prev = !t.prev_label.is_empty();
    let has_total = t.show_total;
    let swap = t.hours.is_some();
    let (to, po) = (has_total as usize, has_prev as usize);
    let ncol = 4 + n + to + po;
    let (ts, te) = (1 + to, 1 + to + n);
    let prev_c = has_prev.then_some(te + 1);
    let daw_c = prev_c.map(|p| p + 1).unwrap_or(te + 1);
    let dawv_c = daw_c + 1;
    let (mut top, mut sub) = (vec![String::new(); ncol], vec![String::new(); ncol]);
    top[0] = "구분".into();
    top[ts] = date_lbl(t.base);
    if has_total {
        top[1] = if swap {
            "일누계".into()
        } else {
            "총계".into()
        };
    }
    if let Some(p) = prev_c {
        top[p] = t.prev_label.clone();
        sub[p] = if t.days <= 2 {
            "전일".into()
        } else {
            "누적".into()
        };
    }
    top[daw_c] = "다우지점".into();
    sub[ts] = match t.hours {
        Some(h) => format!("{h}시간 누계"),
        None => "일누계".into(),
    };
    for (i, h) in hl.iter().enumerate() {
        sub[ts + 1 + i] = h.clone();
    }
    sub[daw_c] = "지점".into();
    sub[dawv_c] = "강수량".into();
    let mut widths = vec![1.0; ncol];
    for w in widths.iter_mut().skip(ts + 1).take(n) {
        *w = 0.8;
    }
    if let Some(p) = prev_c {
        widths[p] = 1.3;
    }
    widths[daw_c] = 1.3;
    widths[dawv_c] = 0.8;
    let rws = &t.rows;
    let (mx_total, mx_today, mx_prev) = (
        col_max(rws.iter().map(|r| r.v.total)),
        col_max(rws.iter().map(|r| r.v.today)),
        col_max(rws.iter().map(|r| r.v.prev)),
    );
    let mx_dawv = col_max(rws.iter().filter_map(|r| r.daw.as_ref().map(|d| d.1)));
    let rc: Vec<&[f64]> = rws.iter().map(|r| r.v.cols.as_slice()).collect();
    let hfill = hour_fill(&t.cols, &rc);
    let c1 = |tot: f64, d: f64| {
        if swap {
            (d, mx_today, RAMP_GREEN)
        } else {
            (tot, mx_total, RAMP_TOTAL)
        }
    };
    let c2 = |tot: f64, d: f64| {
        if swap {
            (tot, mx_total, RAMP_TOTAL)
        } else {
            (d, mx_today, RAMP_GREEN)
        }
    };
    let part_col = t.part_idx.map(|p| ts + 1 + p);
    let (mut data, mut fills, mut rich) = (vec![], vec![], vec![]);
    for r in rws {
        let dv = r.daw.as_ref().map(|d| d.1).unwrap_or(0.0);
        let has = r.daw.is_some() && dv > 0.0;
        let sg2: String = r.sigun.chars().take(2).collect();
        let mut row = vec![r.sigun.clone()];
        let mut f: Vec<Option<Rgb>> = vec![None];
        if has_total {
            let (v, m, rp) = c1(r.v.total, r.v.today);
            row.push(mm(v));
            f.push(ramp(v, m, rp, 10.0));
        }
        let (v, m, rp) = c2(r.v.total, r.v.today);
        row.push(mm(v));
        f.push(ramp(v, m, rp, 10.0));
        for (i, c) in r.v.cols.iter().enumerate() {
            row.push(mm(*c));
            f.push(hfill(i, *c));
        }
        if has_prev {
            row.push(mm(r.v.prev));
            f.push(ramp(r.v.prev, mx_prev, RAMP_GREEN, 10.0));
        }
        row.push(if has {
            format!("{sg2}{}", r.daw.as_ref().unwrap().0)
        } else {
            String::new()
        });
        row.push(if has { mm(dv) } else { String::new() });
        f.push(None);
        f.push(if has {
            ramp(dv, mx_dawv, RAMP_DAWV, 10.0)
        } else {
            None
        });
        let mut rr = vec![None; ncol];
        if has {
            rr[daw_c] = Some(Rich::Sup(
                r.sigun.clone(),
                r.daw.as_ref().unwrap().0.clone(),
            ));
        }
        if let (Some(pc), Some(off)) = (part_col, r.part_off)
            && off != 0
        {
            let v = mm(r.v.cols[t.part_idx.unwrap()]);
            if v != "-" {
                rr[pc] = Some(Rich::ValSup(v, off.to_string()));
            }
        }
        data.push(row);
        fills.push(f);
        rich.push(rr);
    }
    let mut vmerge = if has_total { vec![0, 1] } else { vec![0] };
    vmerge.extend(prev_c);
    Struct {
        top,
        sub,
        data,
        fills,
        rich,
        hmerge: (ts, te),
        vmerge,
        widths,
    }
}

/// 비 온 시군만 — 시군 강수 순위, 시군마다 강수 > 0 지점 per 개, 모두 max 줄(rain._group_daw_all)
pub(crate) fn group_daw(t: &Table, per: usize, max: usize) -> Vec<(String, &rtable::StnRow)> {
    let mut rained: Vec<(&str, &Vec<rtable::StnRow>)> = SIGUN
        .iter()
        .filter_map(|s| {
            t.daw_by_sigun
                .iter()
                .find(|x| x.0 == *s)
                .map(|x| (*s, &x.1))
        })
        .filter(|(_, l)| l.first().is_some_and(|d| d.v.known() > 0.0)) // 총계가 결측이어도 온 비는 보인다
        .collect();
    rained.sort_by(|a, b| {
        b.1[0]
            .v
            .known()
            .partial_cmp(&a.1[0].v.known())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut out = vec![];
    for (s, l) in rained {
        for d in l.iter().filter(|d| d.v.known() > 0.0).take(per) {
            if max > 0 && out.len() >= max {
                return out;
            }
            out.push((s.to_string(), d));
        }
    }
    out
}

fn daw_struct(t: &Table, per: usize, max: usize) -> Struct {
    let hl: Vec<String> = t.cols.iter().map(|c| c.label.clone()).collect();
    let n = hl.len();
    let has_prev = !t.prev_label.is_empty();
    let has_total = t.show_total;
    let swap = t.hours.is_some();
    let (to, po) = (has_total as usize, has_prev as usize);
    let ncol = 2 + n + to + po;
    let (ts, te) = (1 + to, 1 + to + n);
    let prev_c = has_prev.then_some(te + 1);
    let (mut top, mut sub) = (vec![String::new(); ncol], vec![String::new(); ncol]);
    top[0] = "다우지점".into();
    top[ts] = date_lbl(t.base);
    if has_total {
        top[1] = if swap {
            "일누계".into()
        } else {
            "총계".into()
        };
    }
    if let Some(p) = prev_c {
        top[p] = t.prev_label.clone();
        sub[p] = if t.days <= 2 {
            "전일".into()
        } else {
            "누적".into()
        };
    }
    sub[ts] = match t.hours {
        Some(h) => format!("{h}시간 누계"),
        None => "일누계".into(),
    };
    for (i, h) in hl.iter().enumerate() {
        sub[ts + 1 + i] = h.clone();
    }
    let mut widths = vec![1.0; ncol];
    for w in widths.iter_mut().skip(ts + 1).take(n) {
        *w = 0.8;
    }
    if let Some(p) = prev_c {
        widths[p] = 1.3;
    }
    widths[0] = 1.3;
    let g = group_daw(t, per, max);
    let (mx_total, mx_today, mx_prev) = (
        col_max(g.iter().map(|x| x.1.v.total)),
        col_max(g.iter().map(|x| x.1.v.today)),
        col_max(g.iter().map(|x| x.1.v.prev)),
    );
    let rc: Vec<&[f64]> = g.iter().map(|x| x.1.v.cols.as_slice()).collect();
    let hfill = hour_fill(&t.cols, &rc);
    let c1 = |tot: f64, d: f64| {
        if swap {
            (d, mx_today, RAMP_GREEN)
        } else {
            (tot, mx_total, RAMP_TOTAL)
        }
    };
    let c2 = |tot: f64, d: f64| {
        if swap {
            (tot, mx_total, RAMP_TOTAL)
        } else {
            (d, mx_today, RAMP_GREEN)
        }
    };
    let part_col = t.part_idx.map(|p| ts + 1 + p);
    let (mut data, mut fills, mut rich) = (vec![], vec![], vec![]);
    for (sg, d) in &g {
        let sg2: String = sg.chars().take(2).collect();
        let mut row = vec![format!("{sg2}{}", d.name)];
        let mut f: Vec<Option<Rgb>> = vec![None];
        if has_total {
            let (v, m, rp) = c1(d.v.total, d.v.today);
            row.push(mm(v));
            f.push(ramp(v, m, rp, 10.0));
        }
        let (v, m, rp) = c2(d.v.total, d.v.today);
        row.push(mm(v));
        f.push(ramp(v, m, rp, 10.0));
        for (i, c) in d.v.cols.iter().enumerate() {
            row.push(mm(*c));
            f.push(hfill(i, *c));
        }
        if has_prev {
            row.push(mm(d.v.prev));
            f.push(ramp(d.v.prev, mx_prev, RAMP_GREEN, 10.0));
        }
        let mut rr = vec![None; ncol];
        rr[0] = Some(Rich::Sup(sg.clone(), d.name.clone()));
        if let (Some(pc), Some(off)) = (part_col, d.part_off)
            && off != 0
        {
            let v = mm(d.v.cols[t.part_idx.unwrap()]);
            if v != "-" {
                rr[pc] = Some(Rich::ValSup(v, off.to_string()));
            }
        }
        data.push(row);
        fills.push(f);
        rich.push(rr);
    }
    if data.is_empty() {
        let mut row = vec!["강수 없음".to_string()];
        row.extend(std::iter::repeat_n(String::new(), ncol - 1));
        data.push(row);
        fills.push(vec![None; ncol]);
        rich.push(vec![None; ncol]);
    }
    let mut vmerge = if has_total { vec![0, 1] } else { vec![0] };
    vmerge.extend(prev_c);
    Struct {
        top,
        sub,
        data,
        fills,
        rich,
        hmerge: (ts, te),
        vmerge,
        widths,
    }
}

// ── 서식 표 고치기 ────────────────────────────────────────────────────────

/// 열을 지운 뒤 원래 표 폭을 같은 비율로 다시 채운다(_폭맞추기)
fn fit_widths(doc: &mut Doc, t: &TableAt, total: u32, ratio: &[f64]) {
    let s: f64 = ratio.iter().sum();
    let mut w: Vec<u32> = ratio
        .iter()
        .map(|r| (total as f64 * r / s) as u32)
        .collect();
    let sum: u32 = w.iter().sum();
    if let Some(l) = w.last_mut() {
        *l += total - sum;
    }
    let _ = doc.set_col_widths(t, w);
}
/// 자료 줄을 rows 줄로 — 머리 바로 아래 원형 한 줄을 복제(_줄늘리기)
fn grow_rows(doc: &mut Doc, t: &TableAt, head: u16, rows: usize) -> Result<(), String> {
    let more = rows as i64 - (t.rows as i64 - head as i64);
    if more > 0 {
        doc.repeat_rows(t, head, head + 1, head + 1, more as usize)?;
    }
    Ok(())
}

/// 강수 표를 구조의 칸 · 줄 수로(_구조맞추기)
fn fit_struct(doc: &mut Doc, head: &str, s: &Struct) -> Result<TableAt, String> {
    let t = doc
        .find_table(head)
        .ok_or(format!("서식에 '{head}' 표가 없다"))?;
    let n = s.hmerge.1 - s.hmerge.0;
    let total = s.vmerge.contains(&1);
    let prev = s.vmerge.iter().any(|c| *c > s.hmerge.1);
    let width = doc.table_width(&t)?;
    if !prev {
        doc.delete_col(&t, (HOUR_FIRST + HOUR_COLS) as u16)?;
    }
    for _ in n..HOUR_COLS {
        doc.delete_col(&t, (HOUR_FIRST + n) as u16)?;
    }
    for _ in HOUR_COLS..n {
        doc.insert_col(&t, (HOUR_FIRST + HOUR_COLS - 1) as u16, true)?;
    }
    if !total {
        doc.delete_col(&t, TOTAL_COL)?;
    }
    fit_widths(doc, &t, width, &s.widths);
    grow_rows(doc, &t, 2, s.data.len())?;
    Ok(t)
}

/// 칸 음영 — 진한 칸은 흰 글자(_색칠)
fn paint(doc: &mut Doc, t: &TableAt, r: u16, c: u16, rgb: Rgb, text: &str) {
    if rgb == [255, 255, 255] {
        return;
    }
    let _ = doc.cell_fill(t, r, c, &hex(rgb));
    if !text.is_empty() && is_dark(rgb) {
        let _ = doc.cell_char(t, r, c, json!({"textColor": "#ffffff"}), None);
    }
}

/// 강수 표 하나의 글자 · 음영(_글자와서식)
fn write_struct(doc: &mut Doc, t: &TableAt, s: &Struct) -> Result<(), String> {
    let (ts, te) = s.hmerge;
    if s.vmerge.contains(&1) {
        doc.set_cell_text(t, 0, TOTAL_COL, &s.top[TOTAL_COL as usize])?;
    }
    for (c, sub) in s.sub.iter().enumerate().take(te + 1).skip(ts) {
        doc.set_cell_text(t, 1, c as u16, sub)?;
    }
    let mut fmts = vec![];
    for (ri, row) in s.data.iter().enumerate() {
        let r = (2 + ri) as u16;
        for (c, txt) in row.iter().enumerate() {
            let mut txt = txt.clone();
            match &s.rich[ri][c] {
                Some(Rich::Sup(sg, name)) => {
                    txt = format!("{}{name}", sg.chars().take(2).collect::<String>());
                    fmts.push((r, c as u16, 0, 2));
                }
                Some(Rich::ValSup(v, off)) => {
                    txt = format!("{v}{off}");
                    fmts.push((r, c as u16, v.chars().count(), txt.chars().count()));
                }
                None => {}
            }
            doc.set_cell_text(t, r, c as u16, &txt)?;
            if let Some(rgb) = s.fills[ri][c] {
                paint(doc, t, r, c as u16, rgb, &txt);
            }
        }
    }
    for (r, c, a, b) in fmts {
        let _ = doc.cell_char_range(t, r, c, json!({"superscript": true}), a, b);
    }
    Ok(())
}

/// 특보 표(_특보표) — 줄 늘리기 · 글자(해당 지역 세부구역 윗첨자) · 특보명 세로 합치기
fn write_alert(doc: &mut Doc, a: &AlertTable) -> Result<(), String> {
    let t = doc.find_table("특보").ok_or("서식에 '특보' 표가 없다")?;
    grow_rows(doc, &t, 1, a.rows.len())?;
    let mut fmts = vec![];
    for (ri, row) in a.rows.iter().enumerate() {
        let r = (1 + ri) as u16;
        for (c, txt) in row.iter().enumerate() {
            let mut txt = txt.clone();
            if c == row.len() - 1
                && let Some(runs) = &a.runs[ri]
            {
                txt = String::new();
                let mut at = 0;
                for (s, sup) in runs {
                    let len = s.chars().count();
                    if *sup {
                        fmts.push((r, c as u16, at, at + len));
                    }
                    txt.push_str(s);
                    at += len;
                }
            }
            doc.set_cell_text(&t, r, c as u16, &txt)?;
        }
    }
    for (r, c, x, y) in fmts {
        let _ = doc.cell_char_range(&t, r, c, json!({"superscript": true}), x, y);
    }
    for (first, n) in &a.groups {
        if *n > 1 {
            let _ = doc.merge(&t, (1 + first) as u16, 0, (first + n) as u16, 0);
        }
    }
    Ok(())
}

/// 예측 표(_예측표) — 남는 시각 칸 지우기 · 폭 · 줄 · 머리 자리표(시 / 분) · 값 · 음영
fn write_forecast(doc: &mut Doc, f: &Forecast, rows: &[Vec<String>]) -> Result<(), String> {
    let t = doc.find_table("시군").ok_or("서식에 '시군' 표가 없다")?;
    let n = f.times.len();
    let width = doc.table_width(&t)?;
    for _ in n..FC_COLS {
        doc.delete_col(&t, (2 + n) as u16)?;
    }
    for _ in FC_COLS..n {
        doc.insert_col(&t, (1 + FC_COLS) as u16, true)?;
    }
    let mut ratio = vec![1.0, 1.0];
    ratio.extend(std::iter::repeat_n(0.6, n));
    fit_widths(doc, &t, width, &ratio);
    grow_rows(doc, &t, 1, rows.len())?;
    for (i, at) in f.times.iter().enumerate() {
        if i < FC_COLS {
            let _ = doc.replace_all(&format!("{{a{i}}}"), &at.format("%H").to_string());
            let _ = doc.replace_all(&format!("{{b{i}}}"), &at.format("%M").to_string());
        } else {
            doc.set_cell_text(&t, 0, (2 + i) as u16, &at.format("%H:%M").to_string())?;
        }
    }
    for (ri, row) in rows.iter().enumerate() {
        let r = (1 + ri) as u16;
        let mut miss: Vec<(usize, usize)> = vec![]; // 못 받은 시각이 이어진 칸들(첫 칸, 끝 칸)
        for (c, txt) in row.iter().enumerate() {
            if txt == MISS {
                match miss.last_mut() {
                    Some(m) if m.1 + 1 == c => {
                        m.1 = c;
                        doc.set_cell_text(&t, r, c as u16, "")?;
                        continue;
                    }
                    _ => miss.push((c, c)),
                }
            }
            doc.set_cell_text(&t, r, c as u16, txt)?;
            if let Some(rgb) = level_fill(cell_num(txt)) {
                paint(doc, &t, r, c as u16, rgb, txt);
            }
        }
        for (a, b) in miss {
            let _ = doc.cell_char(&t, r, a as u16, json!({"textColor": RED}), None);
            if b > a {
                let _ = doc.merge(&t, r, a as u16, r, b as u16); // 10 · 20분 칸 하나에는 글이 안 들어간다
                let _ = doc.cell_para(&t, r, a as u16, json!({"alignment": "center"}));
            }
        }
    }
    Ok(())
}

/// 보고 시각 — 서식 머리에는 일시 칸이 없어 제목 뒤에 붙인다. 제목 크기(18pt)로는 글상자를 넘어 아랫줄이 잘리므로 시각만 12pt
fn title_time(doc: &mut Doc, at: &str) {
    let _ = doc.replace_all(TITLE, &format!("{TITLE}{at}"));
    let Some(t) = doc.tables().into_iter().next() else {
        return;
    };
    // 머리 표 둘째 칸의 글상자 첫 문단
    let path = [(t.control, 1, 0), (0, 0, 0)];
    let a = TITLE.chars().count();
    let _ = doc.core.apply_char_format_in_cell_by_path(
        t.section,
        t.para,
        &path,
        a,
        a + at.chars().count(),
        &json!({"fontSize": 1200}).to_string(),
    );
}

const RED: &str = "#ff0000";
fn red(t: impl Into<String>) -> Run {
    Run {
        text: t.into(),
        color: Some(RED.into()),
        ..Default::default()
    }
}

/// 긴급상황보고 — 강수 표(시군 · 다우지점) · 특보 표 · 초단기예측 표. 특보 · 예측은 못 받아도 강수 보고서는 나간다(그 표만 지우고 받지 못했다고 적는다)
pub fn report(ctx: &mut Ctx, env: &Env, a: &ReportArgs, out: &Path) -> Result<(), String> {
    let base = climate::base_time(ctx);
    let st = rtable::load_stations(&env.root);
    let table = rtable::build(
        ctx,
        &st,
        Some(base),
        a.rain_days,
        a.rain_hours.filter(|h| *h >= 1),
        true,
    )
    .ok_or(RAIN_NONE)?;
    let tm = base.format("%Y%m%d%H%M").to_string();
    // 못 받은 것을 적을 칸 — 빨간 글씨
    let mut rich: Vec<(&str, Vec<Run>)> = vec![];
    let (alert, note) = match weather_alerts(ctx, &tm) {
        Some(al) => (alert_struct(&a.codes, &al), alert_note(&a.codes, &al)),
        None => {
            let t = crate::WRN_FAIL;
            jaenan_core::temps::push_note(t.into());
            rich.push(("표_특보", vec![red(format!("※ {t}"))]));
            (None, String::new())
        }
    };
    let ft = if a.forecast {
        forecast_table(ctx, &env.root, a.interval, a.fc_hours, base)
    } else {
        None
    };
    let daw = daw_struct(&table, a.per_sigun, a.daw_max);
    let rain = rain_struct(&table);
    let mut doc = Doc::open_path(crate::tpl(&env.root, TEMPLATE))?;
    // 안 쓰는 표부터 지운다(표 번호가 밀리므로 먼저)
    if alert.is_none()
        && let Some(t) = doc.find_table("특보")
    {
        doc.delete_table(&t)?;
    }
    if ft.is_none()
        && let Some(t) = doc.find_table("시군")
    {
        doc.delete_table(&t)?;
    }
    let at = format!(
        "({}.{}. {} 기준)",
        base.month(),
        base.day(),
        base.format("%H:%M")
    );
    title_time(&mut doc, &at);
    let t_daw = fit_struct(&mut doc, "다우지점", &daw)?;
    let t_rain = fit_struct(&mut doc, "구분", &rain)?;
    if let Some(al) = &alert {
        write_alert(&mut doc, al)?;
    }
    let fc_rows = ft.as_ref().map(|f| forecast_rows(f, a.fc_per, a.fc_max));
    if let (Some(f), Some(rows)) = (&ft, &fc_rows) {
        write_forecast(&mut doc, f, rows)?;
    }
    // 날짜 머리글 자리표(두 강수 표에 같이 있다)
    let (ts, te) = rain.hmerge;
    let _ = doc.replace_all("{오늘}", &rain.top[ts]);
    if rain.vmerge.iter().any(|c| *c > te) {
        let _ = doc.replace_all("{전일}", &rain.top[te + 1]);
        let _ = doc.replace_all("{전일말}", &rain.sub[te + 1]);
    }
    write_struct(&mut doc, &t_daw, &daw)?;
    write_struct(&mut doc, &t_rain, &rain)?;
    let _ = doc.replace_all("- 있으면 작성 (도로통제, 도로침수 등등)", "- (작성)");
    let at = table.latest;
    let mut fields: Vec<(&str, String)> = vec![
        (
            "표_강수량_text",
            format!(
                "'{}. {}. {}. {} 기준",
                at.format("%y"),
                at.month(),
                at.day(),
                at.format("%H:%M")
            ),
        ),
        ("표_특보", note),
        ("그림_QPF", " ".into()), // 서버판은 초단기예측 그림을 넣지 않는다 — 칸 이름이 제목 줄에 남지 않게
    ];
    match &ft {
        Some(f) => {
            let t = format!(
                "{} 발표 기준, {}분 간격",
                f.tmfc.format("%Y.%m.%d %H:%M"),
                f.interval
            );
            f.note_missed();
            if f.missed.is_empty() {
                fields.push(("표_예측_text", t));
            } else {
                // 짧게 — 제목 줄이 넘치지 않게
                let head = Run {
                    text: format!(
                        "{} 발표, {}분 간격, ",
                        f.tmfc.format("%m.%d %H:%M"),
                        f.interval
                    ),
                    ..Default::default()
                };
                let miss = red(format!("{}시간 {MISS}", f.missed.len()));
                rich.push(("표_예측_text", vec![head, miss]));
            }
        }
        None if a.forecast => {
            jaenan_core::temps::push_note(FC_FAIL.into());
            rich.push(("표_예측_text", vec![red(format!("{MISS} — 직접 확인"))]));
        }
        None => fields.push(("표_예측_text", "넣지 않음".into())),
    }
    for (k, runs) in rich {
        doc.rich(k, &runs)?;
        fields.retain(|x| x.0 != k);
    }
    for (k, v) in fields {
        doc.fill(k, &v)?;
    }
    std::fs::write(out, doc.export_hwpx()?).map_err(|e| e.to_string())
}
