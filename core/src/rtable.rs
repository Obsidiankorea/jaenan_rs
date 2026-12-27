//! 시군별 강수량 표 자료 — 파이썬 `emergency/rain.py` build_rain_table(기상청 AWS 정시 RN + 매분 보강).
//! 긴급상황보고 · 호우 대처상황 · 강우예상 · 상황판단회의가 같은 표를 쓴다.
//!
//! - RN_DAY(t) = 그날 00시~t 누적, RN_DAY(D+1 00시) = D 하루 총량 → 앞날들은 다음 날 00시 RN_DAY 로
//! - 시간 칸: 이전 합(0~X시) + 최근 개별 시간(X+1..H) + 정시 자료가 아직 없는 시각은 매분(RN-60m · RN-DAY 증분)
//! - '최근 N시간' 모드(hours): 절대 시각 칸 · 총계 = N시간 합
//! - 못 받은 조각은 0 이 아니라 NaN — 그 열 · 총계 · 평균까지 번져 표에 '결측' 으로 나온다([`whole`]).
//!   조각은 왔는데 지점 하나만 빠진 것은 예전처럼 0
//! - shortcut: 스방 다우지점 바꿔끼우기 · 스방 화면 표(내부망)는 없다 — 기상청 AWS 만(서버판과 같다)

use crate::{Ctx, REP_STN, SIGUN};
use chrono::{Duration, NaiveDate, NaiveDateTime, Timelike};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Station {
    pub stn: String,
    pub name: String,
    pub sigun: String,
}

/// template/aws_stations.json → 지점들(못 읽으면 대표 관측소만 — emergency.rain.load_stations)
pub fn load_stations(root: &std::path::Path) -> Vec<Station> {
    let mut v = vec![];
    if let Ok(b) = std::fs::read(root.join("template/aws_stations.json"))
        && let Ok(j) = serde_json::from_slice::<serde_json::Value>(&b)
    {
        for s in j["stations"].as_array().into_iter().flatten() {
            let g = |k: &str| {
                s[k].as_str()
                    .map(String::from)
                    .or_else(|| s[k].as_u64().map(|n| n.to_string()))
            };
            if let (Some(stn), Some(name), Some(sigun)) = (g("stn"), g("name"), g("sigun")) {
                v.push(Station { stn, name, sigun });
            }
        }
    }
    if v.is_empty() {
        v = SIGUN
            .iter()
            .zip(REP_STN)
            .map(|(c, s)| Station {
                stn: s.to_string(),
                name: c.to_string(),
                sigun: c.to_string(),
            })
            .collect();
    }
    v
}

type Snap = HashMap<String, (Option<f64>, Option<f64>)>;

const API: &str = "https://apihub-pub.kma.go.kr/api";

/// awsh.php?var=RN → {stn: (RN_DAY, RN_HR1)} — 음수는 결측. 실패면 한 번 더
pub fn snapshot(ctx: &mut Ctx, tm: &str) -> Snap {
    let url = format!("{API}/typ01/url/awsh.php?var=RN&tm={tm}&help=0&authKey=");
    let num = |x: &str| x.parse::<f64>().ok().filter(|v| *v >= 0.0);
    for _ in 0..2 {
        if let Some(t) = crate::kma::get_text(ctx.fetch, &url) {
            let mut out = HashMap::new();
            for ln in t.trim().split('\n') {
                if ln.starts_with('#') || ln.trim().is_empty() {
                    continue;
                }
                let p: Vec<&str> = ln.split_whitespace().collect();
                if p.len() >= 7 {
                    out.insert(p[1].to_string(), (num(p[4]), num(p[6])));
                }
            }
            return out;
        }
    }
    HashMap::new()
}

/// 매분자료(nph-aws2_min) 한 분 → {stn: (RN-60m, RN-DAY)} — -50 이하 결측. 빈 응답이면 한 번 더
pub fn min_snapshot(ctx: &mut Ctx, tm: &str) -> Snap {
    let url = format!("{API}/typ01/cgi-bin/url/nph-aws2_min?tm2={tm}&stn=0&disp=0&help=0&authKey=");
    let num = |x: &str| x.parse::<f64>().ok().filter(|v| *v > -50.0);
    for _ in 0..2 {
        if let Some(t) = crate::kma::get_text(ctx.fetch, &url) {
            let rows: Vec<Vec<&str>> = t
                .split('\n')
                .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
                .map(|l| l.split_whitespace().collect::<Vec<_>>())
                .filter(|p| p.len() >= 14)
                .collect();
            if !rows.is_empty() {
                return rows
                    .iter()
                    .map(|p| (p[1].to_string(), (num(p[11]), num(p[13]))))
                    .collect();
            }
        }
    }
    HashMap::new()
}

static PREFS_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// 앱 폴더(emergency_prefs.json 이 있는 곳) — 매분 창(`min_window`)을 읽고 `logs/매분지연.csv` 를 쓴다. 안 부르면(시험) 30분 · 기록 없음
pub fn set_prefs_dir(p: std::path::PathBuf) {
    let _ = PREFS_DIR.set(p);
}

/// 매분자료를 몇 분 거슬러 볼지 — 기본 30(15분 1.4MB · 30분 2.9MB, 호출은 한 번). emergency.rain.매분창
fn min_window() -> i64 {
    PREFS_DIR
        .get()
        .and_then(|d| std::fs::read(d.join("emergency_prefs.json")).ok())
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|j| j["min_window"].as_i64())
        .filter(|n| *n != 0)
        .unwrap_or(30)
        .clamp(5, 60)
}

/// 매분자료 **한 번에** end-(n-1) ~ end(전 지점) → {분: {stn: (RN-60m, RN-DAY)}}. 실패면 빈 것(뒤에서 한 분씩 받는다) — emergency.rain.매분범위
pub fn min_range(ctx: &mut Ctx, end: NaiveDateTime, n: i64) -> HashMap<String, Snap> {
    let url = format!(
        "{API}/typ01/cgi-bin/url/nph-aws2_min?tm1={}&tm2={}&stn=0&disp=0&help=0&authKey=",
        tm(end - Duration::minutes(n - 1)),
        tm(end)
    );
    let num = |x: &str| x.parse::<f64>().ok().filter(|v| *v > -50.0);
    for _ in 0..2 {
        if let Some(t) = crate::kma::get_text(ctx.fetch, &url) {
            let mut out: HashMap<String, Snap> = HashMap::new();
            for l in t.split('\n').filter(|l| !l.starts_with('#')) {
                let p: Vec<&str> = l.split_whitespace().collect();
                if p.len() >= 14 {
                    out.entry(p[0].to_string())
                        .or_default()
                        .insert(p[1].to_string(), (num(p[11]), num(p[13])));
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }
    HashMap::new()
}

/// 창이 알맞은지 나중에 보게 — 지연 분포 · 창밖(줄은 있는데 값 없음 = 늦음) · 안냄(응답에 없음) → 로그 + logs/매분지연.csv 한 줄. emergency.rain.매분지연기록
fn lag_log(
    at: NaiveDateTime,
    win: i64,
    st: &[Station],
    found: &HashMap<String, NaiveDateTime>,
    seen: &std::collections::HashSet<String>,
) -> Vec<i64> {
    let mut lag: Vec<i64> = found.values().map(|t| (at - *t).num_minutes()).collect();
    lag.sort();
    let out: Vec<&str> = st
        .iter()
        .filter(|s| seen.contains(&s.stn) && !found.contains_key(&s.stn))
        .map(|s| s.name.as_str())
        .collect();
    let none: Vec<&str> = st
        .iter()
        .filter(|s| !seen.contains(&s.stn))
        .map(|s| s.name.as_str())
        .collect();
    if !out.is_empty() {
        let more = if out.len() > 10 { " …" } else { "" };
        eprintln!(
            "[실측] ⚠️ {win}분 안에 매분자료 없는 지점 {}곳: {}{more} — 늘 이러면 emergency_prefs 'min_window' 를 늘린다",
            out.len(),
            out[..out.len().min(10)].join(", ")
        );
    }
    if let Some(d) = PREFS_DIR.get() {
        let d = d.join("logs");
        let f = d.join("매분지연.csv");
        let new = !f.exists();
        let _ = std::fs::create_dir_all(&d);
        if let Ok(mut fp) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&f)
        {
            use std::io::Write;
            let g = |i: Option<&i64>| i.map(|v| v.to_string()).unwrap_or_default();
            let head = if new {
                "\u{feff}조회,창(분),지점,지연최소,지연중앙,지연최대,창밖,창밖지점,안냄\n"
            } else {
                ""
            };
            let _ = writeln!(
                fp,
                "{head}{},{win},{},{},{},{},{},{},{}",
                at.format("%Y-%m-%d %H:%M"),
                st.len(),
                g(lag.first()),
                g(lag.get(lag.len() / 2)),
                g(lag.last()),
                out.len(),
                out.join(" "),
                none.join(" ")
            );
        }
    }
    lag
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// 이전 합(0~X시) · 묶은 시간 수
    Sum(u32),
    Hr1(u32),
    Hr1Abs(String),
    Min60(String),
    /// (끝 분, 시작 정시)
    MinPart(String, String),
}

#[derive(Clone, Debug)]
pub struct Col {
    pub label: String,
    pub kind: Kind,
}

impl Col {
    /// 색칠 잣대 — 두 시간 이상 묶은 칸인가(colors._묶음시간)
    pub fn is_group(&self) -> bool {
        matches!(self.kind, Kind::Sum(h) if h >= 2)
    }
}

/// 강수량 — 못 받은 값은 NaN(0 = 비 없음)
#[derive(Clone, Debug, Default)]
pub struct Vals {
    pub prev: f64,
    pub cols: Vec<f64>,
    pub today: f64,
    pub total: f64,
}

impl Vals {
    /// 차례를 매기는 값 — 총계. 총계가 결측이면 받은 것만 더한 값(표에 적을 때는 `total` 을 쓴다)
    pub fn known(&self) -> f64 {
        if !self.total.is_nan() {
            return self.total;
        }
        let ok = |x: &f64| if x.is_nan() { 0.0 } else { *x };
        (ok(&self.prev) + ok(&self.today)).max(self.cols.iter().map(ok).sum())
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    pub sigun: String,
    pub v: Vals,
    pub daw: Option<(String, f64)>,
    pub part_off: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct StnRow {
    pub sigun: String,
    pub name: String,
    pub v: Vals,
    pub part_off: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Table {
    pub base: NaiveDateTime,
    pub latest: NaiveDateTime,
    pub cols: Vec<Col>,
    pub rows: Vec<Row>,
    pub avg: Vals,
    pub days: i64,
    pub hours: Option<u32>,
    pub prev_label: String,
    pub show_total: bool,
    /// 시군별 지점 — 지점 목록 차례로 시군, 시군 안은 총계 큰 순
    pub daw_by_sigun: Vec<(String, Vec<StnRow>)>,
    pub part_idx: Option<usize>,
    /// 조회한 때(분) — 지점마다 이때 들어와 있던 최신 매분 값을 쓴다
    pub queried: NaiveDateTime,
    /// 지점별 지연(분) 최소 · 최대 — 제목 '조회 · 지점별 최신 a~b분 전'. 과거 재현이면 None
    pub lag: Option<(i64, i64)>,
}

pub fn round1(x: f64) -> f64 {
    format!("{x:.1}").parse().unwrap_or(x)
}

fn tm(t: NaiveDateTime) -> String {
    t.format("%Y%m%d%H%M").to_string()
}
fn dt(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M").unwrap()
}
/// RN_DAY 가 어느 날 누적인가 — 00:00 기록은 전날 몫
fn acc_day(t: NaiveDateTime) -> NaiveDate {
    (t - Duration::minutes(1)).date()
}
fn prev_label(days: &[NaiveDate]) -> String {
    use chrono::Datelike;
    let (Some(a), Some(b)) = (days.first(), days.last()) else {
        return String::new();
    };
    if a == b {
        return format!("{}.{}.", a.month(), a.day());
    }
    let back = if b.month() != a.month() {
        format!("{}.{}.", b.month(), b.day())
    } else {
        format!("{}.", b.day())
    };
    format!("{}.{}.~{back}", a.month(), a.day())
}

/// 통째로 온 조각인가 — 물은 지점의 절반 넘게 값이 있어야. 빈 답 · 앞 몇 줄만 온 답은 못 받은 것으로 친다
fn whole(st: &[Station], s: &Snap) -> bool {
    let n = st
        .iter()
        .filter(|x| {
            s.get(&x.stn)
                .is_some_and(|v| v.0.is_some() || v.1.is_some())
        })
        .count();
    n > 0 && n * 2 >= st.len()
}

/// 정시 자료들을 받아 둔다 — 다 돌고 나서도 비었거나 모자란 것은 한 번 더
fn take(ctx: &mut Ctx, st: &[Station], snaps: &mut HashMap<String, Snap>, keys: &[String]) {
    for k in keys {
        if !snaps.contains_key(k) {
            let s = snapshot(ctx, k);
            snaps.insert(k.clone(), s);
        }
    }
    for k in keys {
        if !whole(st, &snaps[k]) {
            let s = snapshot(ctx, k);
            if s.len() > snaps[k].len() {
                snaps.insert(k.clone(), s);
            }
        }
    }
}

/// 기준 정시와 그 스냅샷 — 기준 시각 정시 → -1h → -2h(find_latest_tm). 셋 다 모자라면 그나마 있는 첫 시각
fn latest(ctx: &mut Ctx, st: &[Station], base: NaiveDateTime) -> Option<(String, Snap)> {
    let now = base.with_minute(0)?.with_second(0)?;
    let mut poor = None;
    for h in 0..3 {
        let k = tm(now - Duration::hours(h));
        let s = snapshot(ctx, &k);
        if whole(st, &s) {
            return Some((k, s));
        }
        if poor.is_none() && st.iter().any(|x| s.contains_key(&x.stn)) {
            poor = Some((k, s));
        }
    }
    poor
}

/// build_rain_table — base_dt 없으면 ctx.now
pub fn build(
    ctx: &mut Ctx,
    st: &[Station],
    base_dt: Option<NaiveDateTime>,
    days: i64,
    hours: Option<u32>,
    station_times: bool,
) -> Option<Table> {
    let (mut tm0, mut snap_now) = latest(ctx, st, base_dt.unwrap_or(ctx.now))?;
    let mut base = dt(&tm0);
    let hmode = hours.is_some_and(|h| h >= 1);
    let mut snaps: HashMap<String, Snap> = HashMap::new();
    if !hmode && base.hour() == 0 {
        let prev = base - Duration::hours(1);
        let pk = tm(prev);
        let s = snapshot(ctx, &pk);
        if whole(st, &s) {
            snaps.insert(tm0.clone(), snap_now.clone());
            (base, tm0, snap_now) = (prev, pk, s);
        }
    }
    let hh = base.hour();
    let day0 = base.date().and_hms_opt(0, 0, 0).unwrap();
    let tmof = |h: u32| tm(day0.with_hour(h).unwrap());
    let (indiv, earlier_end, show_earlier): (Vec<u32>, u32, bool) = if hmode {
        (vec![], 0, false)
    } else {
        let start = 1.max(hh as i64 - 4) as u32;
        ((start..=hh).collect(), start - 1, start >= 2)
    };
    snaps.insert(tm0.clone(), snap_now.clone());
    let days = days.max(1);
    let prev_days: Vec<NaiveDate> = if hmode {
        vec![]
    } else {
        (1..days)
            .rev()
            .map(|k| (day0 - Duration::days(k)).date())
            .collect()
    };
    let mut need: Vec<String> = prev_days
        .iter()
        .map(|d| tm(d.and_hms_opt(0, 0, 0).unwrap() + Duration::days(1)))
        .collect();
    if show_earlier {
        need.push(tmof(earlier_end));
    }
    need.extend(indiv.iter().map(|h| tmof(*h)));
    take(ctx, st, &mut snaps, &need);
    if !hmode {
        snap_now = snaps[&tm0].clone(); // 모자라서 다시 받았으면 그것으로
    }
    let prev_snaps: Vec<Snap> = prev_days
        .iter()
        .map(|d| snaps[&tm(d.and_hms_opt(0, 0, 0).unwrap() + Duration::days(1))].clone())
        .collect();
    let snap_earlier = if show_earlier {
        snaps[&tmof(earlier_end)].clone()
    } else {
        HashMap::new()
    };
    let mut cols: Vec<Col> = vec![];
    if !hmode {
        if show_earlier {
            cols.push(Col {
                label: format!("0~{earlier_end}시"),
                kind: Kind::Sum(earlier_end),
            });
        }
        for h in &indiv {
            cols.push(Col {
                label: format!("{h}시"),
                kind: Kind::Hr1(*h),
            });
        }
    }
    // 정시 자료가 아직 없는 최근 시각 — 매분
    let mut mins: HashMap<String, Snap> = HashMap::new();
    let min_at = |ctx: &mut Ctx, mins: &mut HashMap<String, Snap>, k: &str| -> bool {
        if !mins.contains_key(k) {
            let s = min_snapshot(ctx, k);
            mins.insert(k.to_string(), s);
        }
        !mins[k].is_empty()
    };
    let want: Vec<&str> = st.iter().map(|s| s.stn.as_str()).collect();
    let reference = base_dt
        .unwrap_or(ctx.now)
        .with_second(0)
        .unwrap()
        .with_nanosecond(0)
        .unwrap();
    let win = min_window();
    mins.extend(min_range(ctx, reference, win)); // 아래 분 조회는 거의 여기서(실패하면 한 분씩)
    let mut run_now = reference;
    for back in 0..=12 {
        let t = reference - Duration::minutes(back);
        let k = tm(t);
        if !min_at(ctx, &mut mins, &k) {
            continue;
        }
        let ok = want
            .iter()
            .filter(|s| mins[&k].get(**s).is_some_and(|v| v.1.is_some()))
            .count();
        if ok >= 5 {
            run_now = t;
            break;
        }
    }
    let mut marks = vec![];
    let mut t = base + Duration::hours(1);
    while t <= run_now {
        marks.push(t);
        t += Duration::hours(1);
    }
    let last_full = marks.last().copied().unwrap_or(base);
    let partial = (run_now > last_full).then_some(run_now);
    // 받은 마지막 정시까지 — 그 뒤(아직 안 나온 시각)는 칸을 만들지 않고, 그 앞에서 빠진 정시는 칸을 두고 '결측' 으로
    let got: Vec<bool> = marks
        .iter()
        .map(|h| min_at(ctx, &mut mins, &tm(*h)))
        .collect();
    let last = got.iter().rposition(|x| *x).map_or(0, |i| i + 1);
    let valid: Vec<NaiveDateTime> = marks[..last].to_vec();
    let partial_ok = partial
        .is_some_and(|p| min_at(ctx, &mut mins, &tm(p)) && min_at(ctx, &mut mins, &tm(last_full)));
    for h in &valid {
        cols.push(Col {
            label: format!("{}시", h.hour()),
            kind: Kind::Min60(tm(*h)),
        });
    }
    if partial_ok {
        let p = partial.unwrap();
        cols.push(Col {
            label: p.format("%H:%M").to_string(),
            kind: Kind::MinPart(tm(p), tm(last_full)),
        });
    }
    if hmode {
        let n = hours.unwrap() as i64;
        let left = 0.max(n - valid.len() as i64);
        let front: Vec<Col> = (0..left)
            .rev()
            .map(|k| base - Duration::hours(k))
            .map(|t| Col {
                label: format!("{}시", t.hour()),
                kind: Kind::Hr1Abs(tm(t)),
            })
            .collect();
        cols.splice(0..0, front);
    }
    let need: Vec<String> = cols
        .iter()
        .filter_map(|c| match &c.kind {
            Kind::Hr1Abs(k) => Some(k.clone()),
            _ => None, // Hr1 은 위에서 받았다
        })
        .collect();
    take(ctx, st, &mut snaps, &need);
    let latest_min = if partial_ok {
        partial.map(tm)
    } else {
        valid.last().map(|t| tm(*t))
    };
    let midnight = latest_min
        .as_ref()
        .is_some_and(|m| acc_day(dt(m)) > day0.date());
    let mid_key = tm(day0 + Duration::days(1));
    // 지점마다 **자기 최신 분** — 표 값(일누계 · 진행 칸)도 이것으로(예전엔 기준 분 하나라 늦은 지점은 정시값 · 진행 칸 0).
    // station_times=false(종합)면 윗첨자만 뺀다
    let mut offset: HashMap<String, i64> = HashMap::new();
    let mut found: HashMap<String, NaiveDateTime> = HashMap::new();
    let mut lag = None;
    if partial_ok {
        let p = partial.unwrap();
        let mut seen = std::collections::HashSet::new();
        let until = 0.max((p - (reference - Duration::minutes(win - 1))).num_minutes());
        for back in 0..=until {
            let mt = p - Duration::minutes(back);
            if !min_at(ctx, &mut mins, &tm(mt)) {
                continue;
            }
            let ms = &mins[&tm(mt)];
            seen.extend(ms.keys().cloned());
            for s in &want {
                if !found.contains_key(*s) && ms.get(*s).is_some_and(|v| v.1.is_some()) {
                    found.insert(s.to_string(), mt);
                    offset.insert(s.to_string(), -back);
                }
            }
            if found.len() >= want.len() {
                break;
            }
        }
        if base_dt.is_none() {
            // 과거 재현은 지연이 뜻없다
            let l = lag_log(reference, win, st, &found, &seen);
            lag = l.first().zip(l.last()).map(|(a, b)| (*a, *b));
        }
    }
    if !station_times {
        offset.clear();
    }
    let gv = |s: &Snap, stn: &str| s.get(stn).copied().unwrap_or((None, None));
    // 값이 없을 때 — 조각을 통째로 못 받았으면 NaN(결측), 그 지점만 빠졌으면 예전처럼 0
    let or0 = |v: Option<f64>, whole: bool| v.unwrap_or(if whole { 0.0 } else { f64::NAN });
    let ok: HashMap<&String, bool> = snaps.iter().map(|(k, s)| (k, whole(st, s))).collect();
    let prev_ok: Vec<bool> = prev_snaps.iter().map(|s| whole(st, s)).collect();
    // 그 지점의 최신 분 — 없거나 누적일이 다르면(자정 앞뒤) 공통 기준 분
    let own = |stn: &str| -> Option<String> {
        match (found.get(stn), latest_min.as_ref()) {
            (Some(t), Some(m)) if acc_day(*t) == acc_day(dt(m)) => Some(tm(*t)),
            _ => latest_min.clone(),
        }
    };
    let station = |stn: &str| -> Vals {
        let prev: f64 = prev_snaps
            .iter()
            .zip(&prev_ok)
            .map(|(s, ok)| or0(gv(s, stn).0, *ok))
            .sum();
        let hourly = if acc_day(base) == day0.date() {
            gv(&snap_now, stn).0
        } else {
            None
        };
        let minv = own(stn).and_then(|m| gv(&mins[&m], stn).1);
        let mut cand = vec![hourly.unwrap_or(0.0)];
        if midnight {
            let day = mins
                .get(&mid_key)
                .and_then(|m| m.get(stn))
                .and_then(|v| v.1)
                .or_else(|| {
                    snaps
                        .get(&mid_key)
                        .and_then(|m| m.get(stn))
                        .and_then(|v| v.0)
                });
            if let Some(d) = day {
                cand.push(d);
                if let Some(m) = minv {
                    cand.push(d + m);
                }
            }
        } else if let Some(m) = minv {
            cand.push(m);
        }
        let today = if hourly.is_none() && cand.len() == 1 && !ok[&tm0] {
            f64::NAN // 지금 정시 자료가 모자란데 매분 값도 없다
        } else {
            cand.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
        };
        let cv: Vec<f64> = cols
            .iter()
            .map(|c| match &c.kind {
                Kind::Sum(_) => or0(gv(&snap_earlier, stn).0, ok[&tmof(earlier_end)]),
                Kind::Hr1(h) => or0(gv(&snaps[&tmof(*h)], stn).1, ok[&tmof(*h)]),
                Kind::Hr1Abs(k) => or0(gv(&snaps[k], stn).1, ok[k]),
                Kind::Min60(k) => or0(gv(&mins[k], stn).0, !mins[k].is_empty()),
                Kind::MinPart(e, s) => {
                    let e = own(stn).unwrap_or_else(|| e.clone()); // 그 지점의 최신 분(정시 앞이면 이 칸 몫 없음)
                    match (
                        (e >= *s).then(|| gv(&mins[&e], stn).1).flatten(),
                        gv(&mins[s], stn).1,
                    ) {
                        (Some(de), Some(ds)) => {
                            if acc_day(dt(&e)) != acc_day(dt(s)) {
                                de
                            } else {
                                0f64.max(de - ds)
                            }
                        }
                        _ => 0.0,
                    }
                }
            })
            .collect();
        if hmode {
            let sum = round1(
                cv.iter()
                    .zip(&cols)
                    .filter(|(_, c)| !matches!(c.kind, Kind::MinPart(..)))
                    .map(|(v, _)| *v)
                    .sum(),
            );
            return Vals {
                prev: 0.0,
                cols: cv,
                today,
                total: sum,
            };
        }
        Vals {
            prev,
            total: prev + today,
            cols: cv,
            today,
        }
    };
    let mut daw: Vec<(String, Vec<StnRow>)> = vec![];
    for s in st {
        let mut v = station(&s.stn);
        v.total = round1(v.total);
        let r = StnRow {
            sigun: s.sigun.clone(),
            name: s.name.clone(),
            v,
            part_off: offset.get(&s.stn).copied(),
        };
        match daw.iter_mut().find(|x| x.0 == s.sigun) {
            Some(x) => x.1.push(r),
            None => daw.push((s.sigun.clone(), vec![r])),
        }
    }
    for x in daw.iter_mut() {
        x.1.sort_by(|a, b| {
            b.v.known()
                .partial_cmp(&a.v.known())
                .unwrap_or(std::cmp::Ordering::Equal)
        }); // 같은 값은 차례 그대로(파이썬 sort 안정)
    }
    let mut rows = vec![];
    for (sg, stn) in SIGUN.iter().zip(REP_STN) {
        let k = stn.to_string();
        let v = station(&k);
        let top = daw
            .iter()
            .find(|x| x.0 == *sg)
            .and_then(|x| x.1.first())
            .map(|t| (t.name.clone(), t.v.total));
        rows.push(Row {
            sigun: sg.to_string(),
            v,
            daw: top,
            part_off: offset.get(&k).copied(),
        });
    }
    let n = rows.len() as f64;
    let avg = Vals {
        prev: rows.iter().map(|r| r.v.prev).sum::<f64>() / n,
        cols: (0..cols.len())
            .map(|i| rows.iter().map(|r| r.v.cols[i]).sum::<f64>() / n)
            .collect(),
        today: rows.iter().map(|r| r.v.today).sum::<f64>() / n,
        total: rows.iter().map(|r| r.v.total).sum::<f64>() / n,
    };
    let latest_dt = latest_min.as_deref().map(dt).unwrap_or(base);
    let part_idx = cols
        .iter()
        .position(|c| matches!(c.kind, Kind::MinPart(..)));
    let t = Table {
        base,
        latest: latest_dt,
        cols,
        rows,
        avg,
        days,
        hours: if hmode { hours } else { None },
        prev_label: if hmode {
            String::new()
        } else {
            prev_label(&prev_days)
        },
        show_total: hmode || !prev_days.is_empty(),
        daw_by_sigun: daw,
        part_idx,
        queried: reference,
        lag,
    };
    if let Some(m) = missing(&t) {
        crate::temps::push_note(format!(
            "강수 자료 일부({m})를 받지 못함 — '결측' · '받은 것만' 으로 적은 곳을 직접 확인해 주세요"
        ));
    }
    Some(t)
}

/// 통째로 못 받은 조각의 이름('8.16. · 0~1시') — 다 받았으면 None
pub fn missing(t: &Table) -> Option<String> {
    let nan = |f: &dyn Fn(&Vals) -> f64| {
        t.rows.iter().any(|r| f(&r.v).is_nan())
            || t.daw_by_sigun
                .iter()
                .flat_map(|x| &x.1)
                .any(|r| f(&r.v).is_nan())
    };
    let mut out: Vec<&str> = vec![];
    if nan(&|v| v.prev) {
        out.push(&t.prev_label);
    }
    for (i, c) in t.cols.iter().enumerate() {
        if nan(&|v| v.cols[i]) {
            out.push(&c.label);
        }
    }
    if nan(&|v| v.today) {
        out.push("금일누계");
    }
    (!out.is_empty()).then(|| out.join(" · "))
}

/// '최근 N시간' 표의 앞 시간 칸을 한 칸('22~17시')으로 묶는다 — 끝 5칸만 따로(_natural_report.시간칸묶기)
pub fn fold_hours(t: &mut Table, keep: usize) {
    let hc = &t.cols;
    if hc.len() < keep + 2 {
        return;
    }
    let k = hc.len() - keep;
    let first = match &hc[0].kind {
        Kind::Hr1Abs(s) => Some(dt(s) - Duration::hours(1)),
        _ => None,
    };
    let end_h = hc[k - 1].label.trim_end_matches('시').to_string();
    use chrono::Datelike;
    let name = match first {
        Some(f) => format!("{}일 {}~{end_h}시", f.day(), f.hour()),
        None => format!("~{end_h}시"),
    };
    let fold = |c: &mut Vec<f64>| {
        if c.len() == k + keep {
            let s = round1(c[..k].iter().sum());
            c.splice(0..k, [s]);
        }
    };
    for r in t.rows.iter_mut() {
        fold(&mut r.v.cols);
    }
    fold(&mut t.avg.cols);
    let mut nc = vec![Col {
        label: name,
        kind: Kind::Sum(k as u32),
    }];
    nc.extend(t.cols[k..].iter().cloned());
    t.cols = nc;
    if let Some(p) = t.part_idx.as_mut() {
        *p -= k - 1;
    }
}

/// 기간 다우지점 상위 [(값, 시군, 지점)] — 큰 순, 시군당 per 개, 모두 n 개(다우지점고르기)
pub fn top_stations(t: &Table, per: usize, n: usize) -> Vec<(f64, String, String)> {
    let mut all: Vec<(f64, String, String)> = t
        .daw_by_sigun
        .iter()
        .flat_map(|(sg, l)| {
            l.iter()
                .filter(|d| d.v.total > 0.0)
                .map(move |d| (d.v.total, sg.clone(), d.name.clone()))
        })
        .collect();
    all.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = vec![];
    let mut cnt: HashMap<String, usize> = HashMap::new();
    for x in all {
        let c = cnt.entry(x.1.clone()).or_default();
        if *c >= per {
            continue;
        }
        *c += 1;
        out.push(x);
        if out.len() >= n {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct One(String);
    impl crate::Fetch for One {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            assert!(url.contains("tm1=202611262257&tm2=202611262311"), "{url}");
            Ok(self.0.clone().into_bytes())
        }
    }

    #[test]
    fn 범위_한_번을_분마다_나눈다() {
        let row = |tm: &str, stn: &str, day: &str| {
            format!("{tm} {stn} {} {day} 90.0", ["0.0"; 11].join(" "))
        };
        let body = [
            "#START7777".to_string(),
            row("202611262310", "155", "1.0"),
            row("202611262311", "155", "-99.9"),
            row("202611262311", "192", "2.0"),
        ]
        .join("\n");
        let mut f = One(body);
        let mut ctx = Ctx {
            tm: String::new(),
            now: dt("202611262311"),
            kind: crate::Kind::Weather,
            fetch: &mut f,
        };
        let m = min_range(&mut ctx, dt("202611262311"), 15);
        assert_eq!(m.len(), 2);
        assert_eq!(m["202611262311"]["155"], (Some(0.0), None));
        assert_eq!(m["202611262311"]["192"], (Some(0.0), Some(2.0)));
        assert_eq!(m["202611262310"]["155"].1, Some(1.0));
    }

    /// 정시 자료를 지어 주는 받기 — (정시, RN_DAY, RN_HR1) 이 대표지점 모두에. bad 는 (시각, 몇 번째까지 못 주나), 매분은 늘 실패
    struct Hours {
        rows: Vec<(&'static str, f64, f64)>,
        /// (시각, 못 주는 횟수)
        bad: Vec<(&'static str, usize)>,
        /// 앞 몇 지점만 주는 시각
        part: Vec<(&'static str, usize)>,
        asked: HashMap<String, usize>,
    }
    impl crate::Fetch for Hours {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            let Some((_, r)) = url.split_once("awsh.php?var=RN&tm=") else {
                return Err("매분 없음".into());
            };
            let at = r[..12].to_string();
            let n = self.asked.entry(at.clone()).or_default();
            *n += 1;
            if self.bad.iter().any(|(t, k)| *t == at && *n <= *k) {
                return Err("받지 못함".into());
            }
            let few = self
                .part
                .iter()
                .find(|x| x.0 == at)
                .map_or(REP_STN.len(), |x| x.1);
            let mut out = "#START7777\n".to_string();
            if let Some((_, day, hr)) = self.rows.iter().find(|x| x.0 == at) {
                for s in &REP_STN[..few] {
                    out += &format!("{at} {s} -99.0 -99.0 {day} 1 {hr}\n");
                }
            }
            Ok((out + "#7777END\n").into_bytes())
        }
    }
    /// 8.17. 03시 이틀 표 — 전날 294.4, 오늘 1시 100 · 2시 200 · 3시 33.8
    fn hours(bad: &[(&'static str, usize)], part: &[(&'static str, usize)]) -> Hours {
        Hours {
            rows: vec![
                ("202608170000", 294.4, 0.0),
                ("202608170100", 100.0, 100.0),
                ("202608170200", 300.0, 200.0),
                ("202608170300", 333.8, 33.8),
            ],
            bad: bad.to_vec(),
            part: part.to_vec(),
            asked: HashMap::new(),
        }
    }
    fn table(f: &mut Hours, h: Option<u32>) -> (Table, Vec<String>) {
        crate::temps::take_notes();
        let st = load_stations(std::path::Path::new("/없는 폴더"));
        let mut ctx = Ctx {
            tm: "202608170300".into(),
            now: dt("202608170300"),
            kind: crate::Kind::Weather,
            fetch: f,
        };
        let t = build(&mut ctx, &st, Some(dt("202608170300")), 2, h, true).unwrap();
        (t, crate::temps::take_notes())
    }

    /// 다 받은 날은 예전 값 그대로 — 알림도 없다
    #[test]
    fn 다_받으면_그대로() {
        let (t, notes) = table(&mut hours(&[], &[]), None);
        let v = &t.rows[2].v;
        assert_eq!((v.prev, v.today, round1(v.total)), (294.4, 333.8, 628.2));
        assert_eq!(v.cols, [100.0, 200.0, 33.8]);
        assert_eq!(missing(&t), None);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(top_stations(&t, 1, 3).len(), 3);
    }

    /// 전날 총량을 통째로 못 받으면 전날 · 총계 · 평균이 결측 — 0 으로 더해 333.8 이 되지 않는다. 오늘 칸은 그대로
    #[test]
    fn 전날_총량을_못_받으면_총계도_결측() {
        // 첫 두 번(한 번의 snapshot)만 실패하면 다시 물어 채운다
        let (t, notes) = table(&mut hours(&[("202608170000", 2)], &[]), None);
        assert_eq!(round1(t.rows[2].v.total), 628.2);
        assert!(notes.is_empty(), "{notes:?}");

        let mut f = hours(&[("202608170000", 99)], &[]);
        let (t, notes) = table(&mut f, None);
        let v = &t.rows[2].v;
        assert!(v.prev.is_nan() && v.total.is_nan());
        assert_eq!((v.today, v.known()), (333.8, 333.8));
        assert_eq!(v.cols, [100.0, 200.0, 33.8]);
        assert!(t.avg.total.is_nan() && t.avg.prev.is_nan());
        assert!((t.avg.today - 333.8).abs() < 1e-6);
        assert_eq!(missing(&t).as_deref(), Some("8.16."));
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("8.16."), "{notes:?}");
        assert!(
            top_stations(&t, 1, 3).is_empty(),
            "틀린 합을 순위로 내지 않는다"
        );
        assert_eq!(f.asked["202608170000"], 4, "한 번만 더 묻는다");
    }

    /// 중간 정시가 비거나 앞 몇 줄만 와도 그 칸만 결측 — 앞줄로 온 지점의 값은 쓴다
    #[test]
    fn 정시_하나를_못_받으면_그_칸만_결측() {
        let (t, _) = table(&mut hours(&[("202608170200", 99)], &[]), None);
        assert!(t.rows[0].v.cols[1].is_nan() && t.avg.cols[1].is_nan());
        assert_eq!(
            round1(t.rows[0].v.total),
            628.2,
            "누계는 다른 조각이라 그대로"
        );
        assert_eq!(missing(&t).as_deref(), Some("2시"));

        let (t, _) = table(&mut hours(&[], &[("202608170200", 3)]), None);
        assert_eq!(t.rows[0].v.cols[1], 200.0);
        assert!(t.rows[17].v.cols[1].is_nan());
        assert!(
            t.avg.cols[1].is_nan(),
            "세 곳만의 평균을 도 평균처럼 내지 않는다"
        );
        // 지점 하나가 빠진 것은 예전처럼 0
        let (t, notes) = table(&mut hours(&[], &[("202608170200", 17)]), None);
        assert_eq!(t.rows[17].v.cols[1], 0.0);
        assert!(notes.is_empty(), "{notes:?}");
    }

    /// 최근 N시간 표 — 한 시간이 비면 N시간 누계가 결측, 앞 시간을 묶은 칸도 결측
    #[test]
    fn 최근_시간_표도_결측이_번진다() {
        let (mut t, _) = table(&mut hours(&[("202608170200", 99)], &[]), Some(3));
        assert!(t.rows[0].v.total.is_nan());
        assert_eq!(t.rows[0].v.known(), 333.8, "차례는 받은 것으로");
        fold_hours(&mut t, 1);
        assert!(t.rows[0].v.cols[0].is_nan());
        assert_eq!(t.rows[0].v.cols[1], 33.8);
        let (t, notes) = table(&mut hours(&[], &[]), Some(3));
        assert_eq!(t.rows[0].v.total, 333.8);
        assert!(notes.is_empty(), "{notes:?}");
    }
}
