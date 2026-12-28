//! 자연재난과 서식 — 기후재난(한파 · 대설 · 기상전망 · 상세 기상전망) · 풍수해 기상전망 · 강우예상. 서버판 `server/climate.py`.
//!
//! 담당자가 쓰는 칸(피해 · 비상근무 · 공문 …)은 채우지 않는다 — 한글에서 칸 안내문이 보이고 인쇄에는 안 나온다.
//! 차례: 그림 · 조각 글자 먼저 → (표) → 글자 칸(빈 글 · none 은 빈칸 하나).

use crate::put::{self, Pic, PicFit};
use crate::table;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use jaenan_core::{Ctx, SIGUN, kma, natural, temps};
use jaenan_hwp::{Doc, Run};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

const WD: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];
const CAPTION: [&str; 2] = ["기온기준", "분포기준"];

pub struct Env {
    /// 저장소/앱 폴더(template/서버/… · template/logos)
    pub root: PathBuf,
    /// 고른 로고(없으면 [로고] 칸 그대로)
    pub logo: Option<PathBuf>,
}

pub(crate) fn wd(d: NaiveDate) -> &'static str {
    WD[d.weekday().num_days_from_monday() as usize]
}

/// '2026. 1. 2.(금) 06:00 기준'
pub fn basis_text(t: NaiveDateTime) -> String {
    format!(
        "{}. {}. {}.({}) {} 기준",
        t.year(),
        t.month(),
        t.day(),
        wd(t.date()),
        t.format("%H:%M")
    )
}
/// '12.25.(목)'
pub fn day_text(d: NaiveDate) -> String {
    format!("{}.{}.({})", d.month(), d.day(), wd(d))
}
/// 숫자 → '−' 없으면 '-', 소수 자리
fn temp(v: Option<f64>, dec: usize) -> String {
    match v {
        None => "-".into(),
        Some(x) => format!("{x:.dec$}"),
    }
}
/// [값…] → '-9 ~ -4'(작은 것 먼저). 없으면 None
fn range(vs: &[f64]) -> Option<String> {
    if vs.is_empty() {
        return None;
    }
    let lo = vs.iter().cloned().fold(f64::INFINITY, f64::min);
    let hi = vs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    Some(format!("{lo:.0} ~ {hi:.0}"))
}
fn row(prefix: &str, vals: &[Option<f64>], dec: usize, out: &mut BTreeMap<String, String>) {
    for (i, v) in vals.iter().enumerate() {
        out.insert(format!("{prefix}{}", i + 1), temp(*v, dec));
    }
}
/// '12. 25~26.' · 달이 바뀌면 '12.31~1. 3.' · 하루면 '12. 26.'
pub fn title_days(a: NaiveDate, b: NaiveDate) -> String {
    if a == b {
        format!("{}. {}.", b.month(), b.day())
    } else if (a.year(), a.month()) == (b.year(), b.month()) {
        format!("{}. {}~{}.", a.month(), a.day(), b.day())
    } else {
        format!("{}.{}~{}. {}.", a.month(), a.day(), b.month(), b.day())
    }
}

// ── 자료 ──────────────────────────────────────────────────────────────────

/// 단기예보 육상(전국 한 번) + 나흘째부터 중기예보 → {(날짜, 'min'|'max'): {시군: 값}}, 발표 시각. 같은 칸은 최신 발표
pub type Forecast = HashMap<(NaiveDate, &'static str), HashMap<&'static str, f64>>;

pub fn forecast_temps(ctx: &mut Ctx) -> (Forecast, Option<NaiveDateTime>) {
    let sigun_of = |reg: &str| {
        jaenan_core::short::REGS
            .iter()
            .find(|(r, _)| *r == reg)
            .map(|(_, s)| *s)
    };
    let mut best: HashMap<(NaiveDate, &'static str, &'static str), (String, f64)> = HashMap::new();
    let mut out: Forecast = HashMap::new();
    MID_ISSUE.with(|m| m.set(None)); // 지난 작업 것
    let lost = || {
        jaenan_core::temps::push_note(
            "단기예보 기온을 받지 못함 — 보고서에 그렇게 적음, 직접 확인해 주세요".into(),
        );
    };
    let url = format!(
        "{}/typ01/url/fct_afs_dl.php?reg=&tmfc1=&tmfc2=&disp=0&help=0&authKey=",
        natural::API
    );
    let Some(t) = kma::get_text(ctx.fetch, &url) else {
        lost();
        return (out, None);
    };
    for line in t.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 13 || line.starts_with('#') {
            continue;
        }
        let Some(sg) = sigun_of(f[0]) else { continue };
        let hm = f[2].get(8..).unwrap_or("");
        if hm != "0000" && hm != "1200" {
            continue;
        }
        let Some(ta) = f[12].parse::<f64>().ok().filter(|x| *x > -50.0) else {
            continue;
        };
        let Ok(d) = NaiveDate::parse_from_str(&f[2][..8], "%Y%m%d") else {
            continue;
        };
        let k = (d, if hm == "0000" { "min" } else { "max" }, sg);
        if best.get(&k).is_none_or(|b| f[1] > b.0.as_str()) {
            best.insert(k, (f[1].to_string(), ta));
        }
    }
    for ((d, mm, sg), (_, ta)) in &best {
        out.entry((*d, *mm)).or_default().insert(sg, *ta);
    }
    let issue = best
        .values()
        .map(|v| v.0.clone())
        .max()
        .and_then(|s| NaiveDateTime::parse_from_str(&s, "%Y%m%d%H%M").ok());
    if issue.is_none() {
        lost();
    }
    // ⚠️ tmfc1 · tmfc2 없이 부르면 머리줄만 온다(2026-11-27) — 발표 여럿은 아래에서 늦은 것만 쓴다
    // 18시 전에는 '오늘 18시까지' 범위에 기상청이 표 없이 한 줄만 준다 — mid_text 가 지금 정시로 다시 묻는다
    let pre = format!(
        "{}/typ01/url/fct_afs_wc.php?reg=&disp=0&help=0",
        natural::API
    );
    let mid_t = jaenan_core::mid::mid_text(ctx, base_time(ctx).date(), &pre);
    MID_ISSUE.with(|m| m.set(mid_t.as_deref().and_then(jaenan_core::mid::text_issue)));
    if let Some(t) = mid_t {
        let mut mid: HashMap<(NaiveDate, &'static str, &'static str), (String, f64)> =
            HashMap::new();
        for line in t.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() < 8 || line.starts_with('#') {
                continue;
            }
            let Some(sg) = sigun_of(f[0]) else { continue };
            let Ok(d) = NaiveDate::parse_from_str(f[2].get(..8).unwrap_or(""), "%Y%m%d") else {
                continue;
            };
            for (mm, i) in [("min", 6), ("max", 7)] {
                if let Some(v) = f[i].parse::<f64>().ok().filter(|x| *x > -50.0) {
                    let k = (d, mm, sg);
                    if mid.get(&k).is_none_or(|b| f[1] > b.0.as_str()) {
                        mid.insert(k, (f[1].to_string(), v));
                    }
                }
            }
        }
        for ((d, mm, sg), (_, v)) in mid {
            out.entry((d, mm)).or_default().entry(sg).or_insert(v);
        }
    }
    (out, issue)
}

/// 경남 발효 특보 {(특보, 수준): (가장 이른 발효, 이름들)} — 조회 실패면 None(알림 한 줄)
pub type Status = Vec<((String, String), (Option<NaiveDateTime>, Vec<String>))>;
pub fn alert_status(ctx: &mut Ctx, t: NaiveDateTime) -> Option<Status> {
    let Some(rows) = natural::status(ctx, &t.format("%Y%m%d%H%M").to_string()) else {
        jaenan_core::temps::push_note(crate::WRN_FAIL.into());
        return None;
    };
    let mut out: Status = vec![];
    for r in rows {
        let key = (r.wrn.clone(), r.lvl.clone());
        let i = match out.iter().position(|x| x.0 == key) {
            Some(i) => i,
            None => {
                out.push((key, (None, vec![])));
                out.len() - 1
            }
        };
        let ef = natural::parse_time(&r.tm_ef);
        let m = &mut out[i].1;
        if let Some(e) = ef
            && m.0.is_none_or(|x| e < x)
        {
            m.0 = Some(e);
        }
        m.1.push(r.name);
    }
    Some(out)
}

pub(crate) fn sigun_count(names: &[String]) -> usize {
    names
        .iter()
        .filter_map(|n| n.chars().take(2).collect::<String>().into())
        .filter(|n: &String| SIGUN.contains(&n.as_str()))
        .collect::<std::collections::HashSet<_>>()
        .len()
}

fn now_min(ctx: &Ctx, t: NaiveDateTime) -> NaiveDateTime {
    t.min(ctx.now)
}

// ── 그림 ──────────────────────────────────────────────────────────────────

/// 전국 특보 지도(nph-wrn7, 발효기준 · 600px) — kp.download_weather_image
pub fn alert_map(ctx: &mut Ctx, t: NaiveDateTime) -> Option<Vec<u8>> {
    alert_map_at(ctx, t, "127.7", "36.1", 300, 0)
}
/// 특보 지도 — 중심 · 반경(km) · 시군 경계(city=1) 를 정해서(경남 = 128.25, 35.4, 95, 1)
pub fn alert_map_at(
    ctx: &mut Ctx,
    t: NaiveDateTime,
    lon: &str,
    lat: &str,
    range: u32,
    city: u8,
) -> Option<Vec<u8>> {
    let url = format!(
        "{}/typ03/cgi/wrn/nph-wrn7?out=0&tmef=0&city={city}&name=0&tm={}&lon={lon}&lat={lat}&range={range}&size=600&wrn=W,R,C,D,O,N,V,T,S,Y,H,F,K&authKey=",
        natural::API,
        t.format("%Y%m%d%H%M")
    );
    ctx.fetch
        .get(&url)
        .ok()
        .filter(|b| natural::is_image(b) || b.len() >= 1000)
}

/// AWS 객관분석 분포도(nph-sfc_obs_img) — obs=ta 기온 · sd_day 신적설. 정시로 내려 세 번까지 당겨 묻는다
pub fn obs_map(ctx: &mut Ctx, t: NaiveDateTime, obs: &str) -> Option<Vec<u8>> {
    obs_map_at(ctx, t, obs).map(|x| x.0)
}
/// [`obs_map`] + 받은 그림의 정시
fn obs_map_at(ctx: &mut Ctx, t: NaiveDateTime, obs: &str) -> Option<(Vec<u8>, NaiveDateTime)> {
    let mut s = now_min(ctx, t).with_minute(0)?.with_second(0)?;
    for _ in 0..3 {
        let url = format!(
            "{}/typ01/cgi-bin/aws/nph-sfc_obs_img?tm={}&obs={obs}&val=1&stn=1&obj=mq&map=HD&lon=127.8&lat=35.9&zoom=2&size=600&legend=1&title=1&lonlat=0&typ=0&wv=0&gov=KMA&authKey=",
            natural::API,
            s.format("%Y%m%d%H%M")
        );
        if let Some(b) = natural::fetch_image(ctx, &url, 3000) {
            return Some((b, s));
        }
        s -= Duration::hours(1);
    }
    None
}

/// 레이더 그림 — 기준 시각 자료가 아직 없으면 5분씩 당겨 일곱 번까지(_natural_report._레이더)
pub fn radar(ctx: &mut Ctx, t: NaiveDateTime, query: &str, zoom: &str) -> Option<Vec<u8>> {
    let base = now_min(ctx, t);
    let mut s = base.with_minute(base.minute() / 5 * 5)?.with_second(0)?;
    for _ in 0..7 {
        let url = natural::radar_url(&s.format("%Y%m%d%H%M").to_string(), query, zoom);
        if let Some(b) = natural::fetch_image(ctx, &url, 3000) {
            return Some(b);
        }
        s -= Duration::minutes(5);
    }
    None
}

/// 천리안 2A 적외(IR105) 한반도 — t 이전 가장 늦은 것, 700px 안으로 줄여서. 못 받으면 레이더
pub fn satellite(ctx: &mut Ctx, t: NaiveDateTime) -> Option<Vec<u8>> {
    let u = now_min(ctx, t) - Duration::hours(9);
    let re = regex::Regex::new(r"_ko020lc_(\d{12})\.srv\.png").unwrap();
    let mut days = vec![u.format("%Y%m%d").to_string()];
    let d2 = (u - Duration::hours(1)).format("%Y%m%d").to_string();
    if d2 != days[0] {
        days.push(d2);
    }
    let mut times = vec![];
    for d in days {
        let url = format!(
            "{}/typ01/url/sat_file_data_list.php?type=img&lvl=l1b&chn=ir105&area=ko&tm={d}&authKey=",
            natural::API
        );
        if let Some(txt) = kma::get_text(ctx.fetch, &url) {
            times.extend(re.captures_iter(&txt).map(|c| c[1].to_string()));
        }
    }
    let cut = u.format("%Y%m%d%H%M").to_string();
    times.retain(|x| *x <= cut);
    times.sort();
    if let Some(tm) = times.last() {
        let url = format!(
            "{}/typ01/url/sat_file_img_down.php?lvl=l1b&chn=ir105&area=ko&tm={tm}&authKey=",
            natural::API
        );
        if let Ok(b) = ctx.fetch.get(&url)
            && b.starts_with(b"\x89PNG")
            && let Ok(small) = put::thumbnail(&b, 700)
        {
            return Some(small);
        }
    }
    radar(ctx, t, "cmp=HSR&qcd=HSLP&obs=ECHD&acc=", natural::RADAR_ALL)
}

// ── 채우기 ────────────────────────────────────────────────────────────────

/// 칸 폭 꽉 · 높이 h mm(기본 50 — climate._그림), 그림을 칸 비율로 가운데 잘라
/// 그림 칸 하나에 넣을 그림 — 특보 지도 · 기온 분포 · 신적설 분포 · 위성 · 레이더 · 강수 예측(초단기 1시간) · 넣지 않음(none)
pub const SLOT_KINDS: [&str; 7] = ["alert", "ta", "sd", "sat", "radar", "qpf", "none"];
pub fn slot_png(ctx: &mut Ctx, t: NaiveDateTime, kind: &str) -> Option<Vec<u8>> {
    match kind {
        "alert" => alert_map(ctx, t),
        "ta" => obs_map(ctx, t, "ta"),
        "sd" => obs_map(ctx, t, "sd_day"),
        "sat" => satellite(ctx, t),
        "radar" => radar(ctx, t, "cmp=HSR&qcd=HSLP&obs=ECHD&acc=", natural::RADAR_ALL),
        "qpf" => crate::quick::vsrt_next_png(ctx, t.min(ctx.now)),
        // 풍수해보고 · 기상상황 보고의 고정 그림 셋 + 3시간 분포도 칸 — [범위] 창 견본(그림 칸 고르기에는 없다)
        "n_alert" => alert_map_at(ctx, t, "128.25", "35.4", 95, 1),
        "acc" => acc_rain_map(
            ctx,
            t - Duration::hours(24),
            t,
            &ViewArgs::default().acc_view,
        ),
        "n_radar" => radar(
            ctx,
            t,
            "cmp=HSR&qcd=HSLP&obs=ECHD&acc=",
            &radar_zoom(&ViewArgs::default().radar_view),
        ),
        "dist3h" => {
            dist_cells(ctx, t, "R06", "3", 2); // 칸들이 받은 것(자르기 전)을 견본으로
            let r = RAW.lock().unwrap();
            r.iter()
                .find(|(k, _)| k == "dist3h")
                .map(|(_, p)| p.clone())
        }
        _ => None,
    }
}
/// 그림 종류 → 자를 범위 [x0, y0, x1, y1](그림 폭 · 높이에 대한 0~1). 종류가 같으면 어느 보고서 · 어느 칸이든 같다
pub type Boxes = std::collections::HashMap<String, [f64; 4]>;

/// 범위대로 자른 PNG. 범위가 이상하면(너무 작거나 거꾸로) 그대로
pub fn crop_frac(png: Vec<u8>, b: [f64; 4]) -> Vec<u8> {
    let [x0, y0, x1, y1] = b.map(|v| v.clamp(0.0, 1.0));
    if x1 - x0 < 0.05 || y1 - y0 < 0.05 {
        return png;
    }
    let Ok(im) = image::load_from_memory(&png) else {
        return png;
    };
    let (w, h) = (im.width() as f64, im.height() as f64);
    let c = im.crop_imm(
        (x0 * w) as u32,
        (y0 * h) as u32,
        ((x1 - x0) * w).max(1.0) as u32,
        ((y1 - y0) * h).max(1.0) as u32,
    );
    let mut buf = std::io::Cursor::new(vec![]);
    if c.write_to(&mut buf, image::ImageFormat::Png).is_err() {
        return png;
    }
    buf.into_inner()
}

/// 범위 — 보고서마다 넘기지 않는 그림(풍수해 그림 셋 · 3시간 분포도)이 쓰는 한 벌. 앱 · 서버가 만들기 전에 `set_boxes`
static BOXES: std::sync::Mutex<Vec<(String, [f64; 4])>> = std::sync::Mutex::new(Vec::new());
pub fn set_boxes(b: &Boxes) {
    *BOXES.lock().unwrap() = b.iter().map(|(k, v)| (k.clone(), *v)).collect();
}
pub fn box_of(kind: &str) -> Option<[f64; 4]> {
    BOXES
        .lock()
        .unwrap()
        .iter()
        .find(|(k, _)| k == kind)
        .map(|(_, b)| *b)
}
/// 받은 그림을 견본으로 남기고(종류마다 하나) 그 종류 범위로 자른다
pub fn boxed(kind: &str, png: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let p = png?;
    keep_raw(kind, &p);
    Some(match box_of(kind) {
        Some(b) => crop_frac(p, b),
        None => p,
    })
}
fn keep_raw(kind: &str, p: &[u8]) {
    let mut r = RAW.lock().unwrap();
    r.retain(|(k, _)| k != kind); // 종류마다 마지막 것 하나 — 꺼내 가지 않아도 늘지 않는다
    r.push((kind.to_string(), p.to_vec()));
}

/// 보고서가 받은 그림(자르기 전) — 앱이 [범위] 창 견본으로 둔다(`take_raw`). 범위 고를 때 다시 받지 않게
static RAW: std::sync::Mutex<Vec<(String, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());
pub fn take_raw() -> Vec<(String, Vec<u8>)> {
    std::mem::take(&mut *RAW.lock().unwrap())
}

/// 그림1~3 — 고른 것(빈 칸 · 모르는 키는 보고서 기본 dflt), 그 종류의 범위로 잘라
pub(crate) fn slots(
    ctx: &mut Ctx,
    t: NaiveDateTime,
    pick: &[String],
    dflt: [&str; 3],
    boxes: &Boxes,
    rich: &mut Vec<(String, Vec<Run>)>,
) -> Vec<Pic> {
    let mut lost = vec![];
    let pics = (0..3)
        .flat_map(|i| {
            let k = pick
                .get(i)
                .map(String::as_str)
                .filter(|k| SLOT_KINDS.contains(k))
                .unwrap_or(dflt[i]);
            let png = slot_png(ctx, t, k);
            match &png {
                Some(p) => keep_raw(k, p),
                None if k != "none" => lost.push((format!("그림{}", i + 1), slot_name(k))),
                None => {} // 고른 '넣지 않음'
            }
            let png = png.map(|p| match boxes.get(k).copied().or_else(|| box_of(k)) {
                Some(b) => crop_frac(p, b),
                None => p,
            });
            cover(&format!("그림{}", i + 1), png)
        })
        .collect();
    lost_pics(lost, rich);
    pics
}

fn slot_name(kind: &str) -> &'static str {
    match kind {
        "alert" => "특보 지도",
        "ta" => "기온 분포도",
        "sd" => "신적설 분포도",
        "sat" => "위성영상",
        "radar" => "레이더 영상",
        _ => "강수 예측 그림",
    }
}

/// 못 받은 그림 칸(칸 이름, 그림 이름) — 그 칸에 빨간 글, 알림은 이름을 모아 한 줄
pub(crate) fn lost_pics(lost: Vec<(String, &'static str)>, rich: &mut Vec<(String, Vec<Run>)>) {
    if lost.is_empty() {
        return;
    }
    let mut names: Vec<&str> = lost.iter().map(|x| x.1).collect();
    names.dedup();
    jaenan_core::temps::push_note(format!(
        "그림을 받지 못함({}) — 그 칸에 적음, 직접 확인해 주세요",
        names.join(" · ")
    ));
    for (field, name) in lost {
        // 받침에 맞춰 — '영상을' · '지도를'
        let tail = name.chars().last().map_or(0, |c| c as u32);
        let josa = if tail >= 0xAC00 && !(tail - 0xAC00).is_multiple_of(28) {
            "을"
        } else {
            "를"
        };
        let mut run = red_run(format!("{name}{josa} 받지 못함 — 직접 확인"));
        run[0].pt = Some(10.0);
        rich.push((field, run));
    }
}

fn cover(field: &str, png: Option<Vec<u8>>) -> Vec<Pic> {
    pic(field, png, PicFit::Cover(Some(50.0)))
}
fn pic(field: &str, png: Option<Vec<u8>>, fit: PicFit) -> Vec<Pic> {
    png.map(|p| {
        vec![Pic {
            field: field.into(),
            png: p,
            fit,
        }]
    })
    .unwrap_or_default()
}

/// 서식 사본에 그림 · 조각 글자 먼저 → 글자 칸(climate._채우기). 표 칸(강우예상)은 부르는 쪽이 먼저 넣는다
pub fn fill(
    env: &Env,
    template: &str,
    text: BTreeMap<String, String>,
    pics: Vec<Pic>,
    rich: Vec<(String, Vec<Run>)>,
    out: &Path,
) -> Result<(), String> {
    fill_with(env, template, text, pics, rich, vec![], |_, _| {}, out)
}

/// 문단 지우기(drop: 칸 · 앞 문단 수 · 표 칸이면 그 표 문단) · 표(누름틀 자리에 새로 — 부르는 쪽 closure)까지
#[allow(clippy::too_many_arguments)]
pub fn fill_with(
    env: &Env,
    template: &str,
    mut text: BTreeMap<String, String>,
    mut pics: Vec<Pic>,
    mut rich: Vec<(String, Vec<Run>)>,
    drops: Vec<(String, usize, bool)>,
    tables: impl FnOnce(&mut Doc, &mut BTreeMap<String, String>),
    out: &Path,
) -> Result<(), String> {
    let mut doc = Doc::open_path(crate::tpl(&env.root, template))?;
    if let Some(l) = &env.logo {
        pics.push(Pic {
            field: "로고".into(),
            png: std::fs::read(l).map_err(|e| e.to_string())?,
            fit: PicFit::Height(7.0),
        });
    }
    for k in CAPTION {
        if let Some(v) = text.remove(k).filter(|v| !v.is_empty()) {
            rich.push((
                k.into(),
                vec![Run {
                    text: v,
                    pt: Some(10.0),
                    ..Default::default()
                }],
            )); // 표 위 '○○ 기준' 줄 — 캡션처럼 10pt
        }
    }
    let names = doc.field_names();
    let (placed, _skipped) = put::place(
        &mut doc,
        &pics
            .into_iter()
            .filter(|p| names.contains(&p.field))
            .collect::<Vec<_>>(),
    );
    for p in placed {
        text.remove(&p);
    }
    for (f, t) in RED.with(|r| std::mem::take(&mut *r.borrow_mut())) {
        rich.push((
            f,
            vec![Run {
                text: t,
                color: Some("#ff0000".into()),
                ..Default::default()
            }],
        ));
    }
    for (f, runs) in rich {
        if doc.rich(&f, &runs).unwrap_or(0) > 0 {
            text.remove(&f);
        }
    }
    for (f, before, host) in drops {
        let _ = doc.drop_paras(&f, before, host);
    }
    tables(&mut doc, &mut text);
    let names = doc.field_names();
    for (k, v) in &text {
        if names.contains(k) {
            let v = if v.is_empty() || v.trim().eq_ignore_ascii_case("none") {
                " "
            } else {
                v.as_str()
            };
            doc.fill(k, &v.replace("\r\n", "\n"))?;
        }
    }
    std::fs::write(out, doc.export_hwpx()?).map_err(|e| e.to_string())
}

/// 'YYYYMMDDHHMM' → 시각
// ── 제목 기본값 — 보고서와 옵션 창 미리 채우기(`crate::defaults`)가 같이 쓴다 ─────────────
pub fn first_of(st: &Option<Status>, kind: &str, t: NaiveDateTime) -> NaiveDateTime {
    st.iter()
        .flatten()
        .filter(|x| x.0.0 == kind)
        .filter_map(|x| x.1.0)
        .min()
        .unwrap_or(t)
}
pub fn title_cold(st: &Option<Status>, t: NaiveDateTime) -> String {
    range_title("cold", first_of(st, "한파", t).date(), t.date()).unwrap_or_default()
}
pub fn title_snow(st: &Option<Status>, t: NaiveDateTime) -> String {
    range_title("snow", first_of(st, "대설", t).date(), t.date()).unwrap_or_default()
}
/// 그제부터 오늘까지(2026-11-27 사용자 — 서버판 파이썬은 오늘~모레)
pub fn title_winter(t: NaiveDateTime) -> String {
    range_title("winter", t.date() - Duration::days(2), t.date()).unwrap_or_default()
}
/// 내일부터 닷새 가운데 단기예보가 있는 마지막 날까지(없으면 사흘)
pub fn title_winter5(fc: &Forecast, t: NaiveDateTime) -> String {
    let (a, b) = winter5_range(fc, t);
    range_title("winter5", a, b).unwrap_or_default()
}
/// 상세기상전망 제목 기간 — 내일 ~ 단기예보가 있는 마지막 날(없으면 사흘째)
pub fn winter5_range(fc: &Forecast, t: NaiveDateTime) -> (NaiveDate, NaiveDate) {
    let dates: Vec<NaiveDate> = (1..=5).map(|i| t.date() + Duration::days(i)).collect();
    let have = |d: &NaiveDate| {
        fc.get(&(*d, "min")).is_some_and(|m| !m.is_empty())
            || fc.get(&(*d, "max")).is_some_and(|m| !m.is_empty())
    };
    let last = dates.iter().copied().rfind(have).unwrap_or(dates[2]);
    (dates[0], last)
}
/// 기후재난 보고서 제목 — 기간(a ~ b) 꼴. 옵션 창 달력으로 고른 기간도 이것으로(사용자 2026-12-14)
pub fn range_title(job: &str, a: NaiveDate, b: NaiveDate) -> Option<String> {
    Some(match job {
        "cold" => format!("{} 한파 대처상황 보고", title_days(a, b)),
        "snow" => format!(
            "{}일 대설 대처 상황 보고",
            title_days(a, b).trim_end_matches('.')
        )
        .replace(". ", "."),
        "winter" | "winter5" => format!("{} 기상 전망 보고", title_days(a, b)),
        _ => return None,
    })
}
pub fn title_outlook(t: NaiveDateTime) -> String {
    format!("{}.{}.({}) 기상 전망보고", t.month(), t.day(), wd(t.date()))
}
pub fn title_rainfc(end: NaiveDateTime) -> String {
    format!("{}.{}. 기상상황 및 강우예상 보고", end.month(), end.day())
}

pub fn base_time(ctx: &Ctx) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(ctx.tm.get(..12).unwrap_or(""), "%Y%m%d%H%M").unwrap_or(ctx.now)
}

// ── 한파 대처상황 보고 ─────────────────────────────────────────────────────

#[derive(Default)]
pub struct ColdArgs {
    pub title: Option<String>,
    pub stage: Option<String>,
    /// 그림 칸 셋에 넣을 것(⚙ pic1~3 — `slot_png` 의 키). 비면 보고서 기본
    pub pics: Vec<String>,
    /// 그림 종류마다 자를 범위(⚙ 범위)
    pub boxes: Boxes,
}

/// 한파 — 특보 표 · 기상상황(예보 기온 범위) · 현재기온 + 내일 · 모레 최저 · 그림 셋(특보 · 기온 분포 · 위성)
/// 돌려주는 것: 쓴 자료의 시각(현재기온 · 단기예보 기온 — climate.한파 `_기준`)
pub fn cold(
    ctx: &mut Ctx,
    env: &Env,
    a: &ColdArgs,
    out: &Path,
) -> Result<Vec<crate::Basis>, String> {
    let t = base_time(ctx);
    let st = alert_status(ctx, t);
    let (fc, issue) = forecast_temps(ctx);
    let mut rich = vec![];
    let cold: Vec<_> = st
        .as_ref()
        .map(|s| s.iter().filter(|x| x.0.0 == "한파").cloned().collect())
        .unwrap_or_default();
    let mut g: BTreeMap<String, String> = BTreeMap::new();
    g.insert(
        "제목".into(),
        a.title.clone().unwrap_or_else(|| title_cold(&st, t)),
    );
    g.insert("기준".into(), basis_text(t));
    if st.is_none() {
        rich.push(("특보1".into(), red_run("조회 실패")));
        rich.push(("특보4".into(), red_run(crate::WRN_FAIL)));
    } else if cold.is_empty() {
        for (k, v) in [
            ("특보1", "한파"),
            ("특보2", "-"),
            ("특보3", "-"),
            ("특보4", "발효 중인 한파특보 없음"),
            ("지역머리", "해당지역"),
        ] {
            g.insert(k.into(), v.into());
        }
    } else {
        let mut rows = cold.clone();
        rows.sort_by_key(|x| x.0.1 != "경보"); // 경보 먼저
        g.insert("특보1".into(), "한파".into());
        g.insert(
            "특보2".into(),
            rows.iter()
                .map(|x| x.0.1.clone())
                .collect::<Vec<_>>()
                .join("\r\n"),
        );
        g.insert(
            "특보3".into(),
            rows.iter()
                .map(|x| {
                    x.1.0
                        .map(|e| format!("{} {}", day_text(e.date()), e.format("%H:%M")))
                        .unwrap_or_else(|| "-".into())
                })
                .collect::<Vec<_>>()
                .join("\r\n"),
        );
        g.insert(
            "특보4".into(),
            rows.iter()
                .map(|x| natural::runs_plain(&natural::region_runs(&x.1.1, ", ")))
                .collect::<Vec<_>>()
                .join("\r\n"),
        );
        g.insert(
            "지역머리".into(),
            format!(
                "해당지역({})",
                rows.iter().map(|x| sigun_count(&x.1.1)).sum::<usize>()
            ),
        );
    }
    if let Some(s) = &a.stage {
        g.insert("특보5".into(), s.clone());
    }
    let (d1, d2) = (t.date() + Duration::days(1), t.date() + Duration::days(2));
    let text = temp_range_text(&fc, &[t.date(), d1], t);
    put_text(&mut g, &mut rich, "기상상황", text);
    let (_, used) = now_temps(ctx, t, &mut g, &mut rich);
    for (k, d) in [("날1", d1), ("날2", d2)] {
        g.insert(k.into(), format!("{}일({})", d.day(), wd(d)));
    }
    let mins = |d: NaiveDate| -> Vec<Option<f64>> {
        SIGUN
            .iter()
            .map(|s| fc.get(&(d, "min")).and_then(|m| m.get(s).copied()))
            .collect()
    };
    for (n, d) in [("가", d1), ("나", d2)] {
        let v = mins(d);
        row(n, &v, 0, &mut g);
        if issue.is_none() {
            unknown_cells(n, &v, &mut rich);
        }
    }
    let pics = slots(ctx, t, &a.pics, ["alert", "ta", "sat"], &a.boxes, &mut rich);
    fill(
        env,
        "template/서버/기후재난/03_한파대처상황보고.template",
        g,
        pics,
        rich,
        out,
    )?;
    Ok(vec![temp_basis(&used), fc_basis(issue), mid_basis()])
}

/// 현재기온 가장 낮은 값 → 도로결빙 위험 말
pub fn icing_risk(lo: f64) -> &'static str {
    if lo >= 3.0 {
        "낮음"
    } else if lo >= 0.0 {
        "있음(주의)"
    } else {
        "높음"
    }
}

/// '12.14(월)~15(화)' · 하루면 '12.15(화)' · 달이 바뀌면 '12.31(목)~1.1(금)'
pub fn icing_days(a: NaiveDate, b: NaiveDate) -> String {
    let one = |d: NaiveDate| format!("{}.{}({})", d.month(), d.day(), wd(d));
    if a >= b {
        one(b)
    } else if a.month() == b.month() {
        format!("{}~{}({})", one(a), b.day(), wd(b))
    } else {
        format!("{}~{}", one(a), one(b))
    }
}

/// 통보문 예상 강수량 글 → '※ 예상강수량 : 16~17일 도내 5~30mm'
pub fn icing_precip(pr: &str) -> String {
    let mut head = String::new();
    let mut items = vec![];
    for l in pr.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if l.starts_with('*') {
            if let (Some(a), Some(b)) = (l.find('('), l.find(')')) {
                head = l[a + 1..b].to_string();
            }
            let rest = l[l.find(')').map(|i| i + 1).unwrap_or(l.len())..]
                .trim_start_matches(['-', ' '])
                .trim();
            if !rest.is_empty() {
                items.push(rest.replace(": ", " ").replace(':', " "));
            }
        } else {
            items.push(
                l.trim_start_matches(['-', ' '])
                    .replace(": ", " ")
                    .replace(':', " "),
            );
        }
    }
    if items.is_empty() {
        return String::new();
    }
    let body = items.join(", ");
    if head.is_empty() {
        format!("※ 예상강수량 : {body}")
    } else {
        format!("※ 예상강수량 : {head} {body}")
    }
}

/// 현재기온 기준 — '현재기온(기상청 AWS)' · '11.26. 09시 정시'(바꿔 넣은 값이면 스방 · 기상서버)
pub(crate) fn temp_basis(used: &Option<String>) -> crate::Basis {
    let src = if TEMP_OVERRIDE.with(|t| t.borrow().is_some()) {
        "스방 · 기상서버"
    } else {
        "기상청 AWS"
    };
    crate::Basis::new(
        format!("현재기온({src})"),
        match used.as_deref().filter(|u| u.len() >= 10) {
            Some(u) => format!("{}.{}. {}시 정시", &u[4..6], &u[6..8], &u[8..10]),
            None => "못 받음".into(),
        },
    )
}

thread_local! {
    /// 마지막 [`forecast_temps`] 가 쓴 디지털중기예보 발표 — 자료 기준 줄
    static MID_ISSUE: std::cell::Cell<Option<NaiveDateTime>> = const { std::cell::Cell::new(None) };
}

/// 디지털중기예보(2026-12 부터 매일 18시 한 번) 발표 — 나흘째부터 기온
fn mid_basis() -> crate::Basis {
    crate::Basis::new(
        "디지털중기예보",
        MID_ISSUE.with(|m| m.get()).map_or_else(
            || "못 받음".into(),
            |t| t.format("%m.%d. %H시 발표").to_string(),
        ),
    )
}

/// 단기예보 기온 발표
pub(crate) fn fc_basis(issue: Option<NaiveDateTime>) -> crate::Basis {
    crate::Basis::new(
        "단기예보 기온",
        issue.map_or_else(
            || "못 받음".into(),
            |t| t.format("%m.%d. %H:%M 발표").to_string(),
        ),
    )
}

/// '오늘(26일) 낮 최고기온은 -1~4℃, 내일(27일) 아침 최저기온은 -9~-4℃, 낮 최고기온은 5~7℃의 범위를 보이겠음'
pub fn temp_range_text(fc: &Forecast, days: &[NaiveDate], end: NaiveDateTime) -> String {
    let word = |n: i64| match n {
        0 => "오늘".to_string(),
        1 => "내일".into(),
        2 => "모레".into(),
        3 => "글피".into(),
        4 => "그글피".into(),
        _ => String::new(),
    };
    let mut parts = vec![];
    for d in days {
        let n = (*d - end.date()).num_days();
        let w = {
            let x = word(n);
            if x.is_empty() {
                format!("{}.{}.", d.month(), d.day())
            } else {
                x
            }
        };
        let vals = |mm: &'static str| -> Vec<f64> {
            fc.get(&(*d, mm))
                .map(|m| m.values().copied().collect())
                .unwrap_or_default()
        };
        let mut lo = range(&vals("min"));
        let hi = range(&vals("max"));
        if *d == end.date() && end.hour() >= 9 {
            lo = None; // 아침이 지났으면 오늘 최저는 빼고 낮 최고만
        }
        let mut says = vec![];
        if let Some(x) = lo {
            says.push(format!("아침 최저기온은 {}℃", x.replace(' ', "")));
        }
        if let Some(x) = hi {
            says.push(format!("낮 최고기온은 {}℃", x.replace(' ', "")));
        }
        if !says.is_empty() {
            parts.push(format!("{w}({}일) {}", d.day(), says.join(", ")));
        }
    }
    if parts.is_empty() {
        "단기예보 기온을 받지 못함 — 직접 확인".into()
    } else {
        format!("{}의 범위를 보이겠음", parts.join(", "))
    }
}

// ── 대설 대처 상황 보고 ────────────────────────────────────────────────────

/// '(특보현황)' 한 줄 — '해당없음' · '한파주의보(밀양, 양산), 대설주의보 11.27. 03:00 발효 예정(산청)' · 조회 실패(climate.특보한줄)
pub fn alert_line(st: &Option<Status>, end: NaiveDateTime) -> String {
    let Some(st) = st else {
        return crate::WRN_FAIL.into();
    };
    if st.is_empty() {
        return "해당없음".into();
    }
    let mut v: Vec<_> = st.iter().collect();
    v.sort_by_key(|x| {
        natural::ORDER
            .iter()
            .position(|o| *o == x.0.0)
            .unwrap_or(99)
    });
    v.iter()
        .map(|((wrn, lvl), (ef, names))| {
            let reg = natural::runs_plain(&natural::region_runs(names, ", "));
            match ef {
                Some(e) if *e > end => {
                    format!("{wrn}{lvl} {} 발효 예정({reg})", natural::short_time(*e))
                }
                _ => format!("{wrn}{lvl}({reg})"),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 경남 AWS 지점 → 시군(template/aws_stations.json — emergency.rain.load_stations)
pub fn station_sigun(root: &Path) -> HashMap<String, String> {
    let mut m = HashMap::new();
    if let Ok(b) = std::fs::read(root.join("template/aws_stations.json"))
        && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&b)
    {
        for s in v["stations"].as_array().into_iter().flatten() {
            if let (Some(a), Some(b)) = (s["stn"].as_str(), s["sigun"].as_str()) {
                m.insert(a.to_string(), b.to_string());
            }
        }
    }
    if m.is_empty() {
        for (c, s) in SIGUN.iter().zip(jaenan_core::REP_STN) {
            m.insert(s.to_string(), c.to_string());
        }
    }
    m
}

/// 최근 24시간 신적설 — 보고서 표의 '24h신적설'·적설량 칸(대설특보 기준과 같은 셈)
pub const SNOW_24H: &str = "24h";
/// 오늘 0시부터의 신적설 — 자정 전에 온 눈은 빠진다. 전에는 표의 24시간 칸에도 이것을 썼다(사용자 2026-12-28 에 고침)
pub const SNOW_TODAY: &str = "day";

/// {시군: (cm, 지점)} — 시군에서 신적설이 가장 많은 지점(0 은 뺀다). `span` 은 [`SNOW_24H`] · [`SNOW_TODAY`].
/// 조회 실패면 None(climate.신적설 — 504 가 잦아 세 번)
pub fn new_snow(
    ctx: &mut Ctx,
    root: &Path,
    t: NaiveDateTime,
    span: &str,
) -> Option<HashMap<String, (f64, String)>> {
    let of = station_sigun(root);
    let url = format!(
        "{}/typ01/url/kma_snow1.php?sd={span}&tm={}00&help=0&authKey=",
        natural::API,
        t.format("%Y%m%d%H")
    );
    let text = (0..3).find_map(|_| kma::get_text(ctx.fetch, &url))?;
    let mut out: HashMap<String, (f64, String)> = HashMap::new();
    for line in text.lines() {
        let v: Vec<&str> = line
            .trim_end_matches('=')
            .split(',')
            .map(str::trim)
            .collect();
        if v.len() < 7 || line.starts_with('#') {
            continue;
        }
        let Some(sg) = of.get(v[1]) else { continue };
        let Some(sd) = v[6].parse::<f64>().ok().filter(|x| *x > 0.0) else {
            continue;
        };
        if out.get(sg).is_none_or(|x| sd > x.0) {
            out.insert(sg.clone(), (sd, v[2].to_string()));
        }
    }
    Some(out)
}

/// 칸을 비우고 적는 빨간 글(서식 글자 크기 그대로)
pub(crate) fn red_run(t: impl Into<String>) -> Vec<Run> {
    vec![Run {
        text: t.into(),
        color: Some("#ff0000".into()),
        ..Default::default()
    }]
}
/// 시군 칸(좁다)의 빨간 '미확인' — 서식 글씨 크기로는 두 줄로 꺾인다
pub(crate) fn unknown_run() -> Vec<Run> {
    let mut r = red_run(crate::UNKNOWN);
    r[0].pt = Some(6.5);
    r
}
/// 자료를 못 받아 빈 칸 — '-'(없음) 대신 빨간 '미확인'
pub(crate) fn unknown_cells(
    prefix: &str,
    vals: &[Option<f64>],
    rich: &mut Vec<(String, Vec<Run>)>,
) {
    for (i, _) in vals.iter().enumerate().filter(|(_, v)| v.is_none()) {
        rich.push((format!("{prefix}{}", i + 1), unknown_run()));
    }
}
/// 글 칸 — 못 받았다는 글이면 빨갛게
fn put_text(
    g: &mut BTreeMap<String, String>,
    rich: &mut Vec<(String, Vec<Run>)>,
    key: &str,
    text: String,
) {
    if text.contains("받지 못") || text.contains("조회 실패") {
        rich.push((key.into(), red_run(text)));
    } else {
        g.insert(key.into(), text);
    }
}
pub(crate) const DIST_FAIL: &str = "분포도를 받지 못함 — 방재기상플랫폼에서 직접 확인";

/// 단기예보 3시간 분포도 한 장 · 발표 시각 — 앞으로의 칸을 하나도 못 받았으면 그림 없이 None(부르는 쪽이 칸에 `DIST_FAIL` 을 적는다),
/// 일부면 그 칸에 '받지 못함' 을 찍는다. 알림도 여기서 한 줄. data1 = R06(강수량) · PTY(강수형태)
pub fn dist_map(
    ctx: &mut Ctx,
    t: NaiveDateTime,
    data1: &str,
    acc: &str,
    days: i64,
) -> (Option<Vec<u8>>, NaiveDateTime) {
    let (cells, past, issue) = dist_cells(ctx, t, data1, acc, days);
    let ahead = cells.len() - past;
    let lost = cells[past..].iter().filter(|c| c.1.is_none()).count();
    let what = if data1 == "PTY" {
        "강수형태"
    } else {
        "강수량"
    };
    if lost > 0 {
        jaenan_core::temps::push_note(if lost == ahead {
            format!("3시간 {what} 분포도를 한 칸도 받지 못함 — 방재기상플랫폼에서 직접 확인")
        } else {
            format!(
                "3시간 {what} 분포도 {ahead}칸 중 {lost}칸을 받지 못함 — 그 칸에 적음. 방재기상플랫폼에서 직접 확인"
            )
        });
        if lost == ahead {
            return (None, issue);
        }
    }
    (grid_image(&cells, past, 8, 150, None).ok(), issue)
}

/// 단기예보 분포도 3시간 칸 — 오늘 00~03시부터 days×8칸 [(제목, 그림|None)] · 앞에서부터 지난 칸 수(그림 없음) · 발표 시각
#[allow(clippy::type_complexity)]
pub fn dist_cells(
    ctx: &mut Ctx,
    t: NaiveDateTime,
    data1: &str,
    acc: &str,
    days: i64,
) -> (Vec<(String, Option<Vec<u8>>)>, usize, NaiveDateTime) {
    let now = now_min(ctx, t);
    let issue = natural::latest_short_issue(now);
    let fc = (issue - Duration::hours(9))
        .format("%Y%m%d%H%M")
        .to_string();
    let first = now.date().and_hms_opt(3, 0, 0).unwrap();
    let hour = now.with_minute(0).unwrap().with_second(0).unwrap();
    let mut cells = vec![];
    let mut past = 0;
    for i in 0..days * 8 {
        let end = first + Duration::hours(3 * i);
        let png = if end <= hour {
            past += 1;
            None
        } else {
            let url = format!(
                "{}/typ03/cgi/dfs/nph-dfs_shrt_ana_5d?data0=GEMD&data1={data1}{}&tm_fc={fc}&tm_ef={}00&dtm=H0&map=G1&mask=M&color=E&size=600&effect=NTL&overlay=S&zoom_rate=2&zoom_level=2&zoom_x=6600000&zoom_y=1700000&move=1&auto_man=m&mode=I&interval=1&rand=1412&authKey=",
                natural::API,
                if acc.is_empty() {
                    String::new()
                } else {
                    format!("&acc={acc}")
                },
                end.format("%Y%m%d%H")
            );
            boxed("dist3h", natural::fetch_image(ctx, &url, 3000))
        };
        cells.push((natural::three_hour_title(end), png));
    }
    (cells, past, issue)
}

/// 한글 글꼴(fonts.경로) — 윈도 맑은 고딕 · 맥 Apple SD 고딕 · 리눅스 나눔고딕
pub fn hangul_font() -> Option<ab_glyph::FontVec> {
    for p in [
        r"C:\Windows\Fonts\malgun.ttf",
        "/System/Library/Fonts/AppleSDGothicNeo.ttc",
        "/usr/share/fonts/truetype/nanum/NanumGothic.ttf",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    ] {
        if let Ok(b) = std::fs::read(p)
            && let Ok(f) = ab_glyph::FontVec::try_from_vec_and_index(b, 0)
        {
            return Some(f);
        }
    }
    None
}

/// 글 한 줄을 (cx, cy) 가운데에 — PIL text(anchor='mm')
pub fn draw_text(
    img: &mut image::RgbImage,
    font: &ab_glyph::FontVec,
    px: f32,
    cx: f32,
    cy: f32,
    text: &str,
    rgb: [u8; 3],
) {
    use ab_glyph::{Font, ScaleFont};
    // PIL truetype(size) 의 size 는 em — ab_glyph 의 PxScale 은 줄 높이(ascent - descent)라 바꿔 준다
    let em = font.units_per_em().unwrap_or(1000.0);
    let sf = font.as_scaled(ab_glyph::PxScale::from(px * font.height_unscaled() / em));
    let w: f32 = text.chars().map(|c| sf.h_advance(sf.glyph_id(c))).sum();
    let mut x = cx - w / 2.0;
    let base = cy + (sf.ascent() + sf.descent()) / 2.0;
    for c in text.chars() {
        let g = sf.scaled_glyph(c);
        let adv = sf.h_advance(g.id);
        let g = ab_glyph::Glyph {
            position: ab_glyph::point(x, base),
            ..g
        };
        if let Some(o) = font.outline_glyph(g) {
            let b = o.px_bounds();
            o.draw(|gx, gy, a| {
                let (px_, py_) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if px_ >= 0 && py_ >= 0 && (px_ as u32) < img.width() && (py_ as u32) < img.height()
                {
                    let p = img.get_pixel_mut(px_ as u32, py_ as u32);
                    for k in 0..3 {
                        p.0[k] = (p.0[k] as f32 * (1.0 - a) + rgb[k] as f32 * a) as u8;
                    }
                }
            });
        }
        x += adv;
    }
}

fn rect(
    img: &mut image::RgbImage,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    fill: Option<[u8; 3]>,
    line: Option<[u8; 3]>,
) {
    let (x1, y1) = (x1.min(img.width() - 1), y1.min(img.height() - 1));
    for y in y0..=y1 {
        for x in x0..=x1 {
            let edge = x == x0 || x == x1 || y == y0 || y == y1;
            if let Some(c) = if edge { line.or(fill) } else { fill } {
                img.put_pixel(x, y, image::Rgb(c));
            }
        }
    }
}

/// [(제목, 그림|None)] → 한 장(cols 개씩 줄, 칸 위에 노란 제목). 빈 칸은 회색 — 앞에서부터 past 칸(지난 칸)은 회색만, 그 뒤는 못 받은 칸이라
/// '받지 못함' 을 찍는다. 분포도(600×1034)는 경남 둘레만 잘라(climate.격자그림)
pub fn grid_image(
    cells: &[(String, Option<Vec<u8>>)],
    past: usize,
    cols: usize,
    w: u32,
    legend: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    use image::imageops::FilterType;
    let crop = (0u32, 250u32, 600u32, 990u32);
    let std_ar = |im: &image::DynamicImage| {
        (im.width(), im.height()) == (600, 1034)
            || (im.width() as f64 / im.height() as f64 - 600.0 / 1034.0).abs() < 0.02
    };
    // 칸 높이 — 기본 분포도는 경남 띠(crop), [범위]로 자른 칸이면 그 비율대로
    let first = cells
        .iter()
        .find_map(|(_, p)| p.as_ref().and_then(|b| image::load_from_memory(b).ok()));
    let h = match &first {
        Some(im) if !std_ar(im) => (w as f64 * im.height() as f64 / im.width().max(1) as f64)
            .round()
            .clamp(20.0, w as f64 * 3.0) as u32,
        _ => (w as f64 * (crop.3 - crop.1) as f64 / 600.0) as u32,
    };
    let head = 18u32;
    let rows = cells.len().div_ceil(cols) as u32;
    let leg = legend
        .and_then(|b| image::load_from_memory(b).ok())
        .map(|im| {
            let lw = w * cols as u32;
            let lh = 16f64.max((im.height() as f64 * lw as f64 / im.width() as f64).round()) as u32;
            im.to_rgb8().pipe_resize(lw, lh)
        });
    let total_h = (h + head) * rows + 1 + leg.as_ref().map(|l| l.height() + 4).unwrap_or(0);
    let mut img =
        image::RgbImage::from_pixel(w * cols as u32 + 1, total_h, image::Rgb([255, 255, 255]));
    if let Some(l) = &leg {
        image::imageops::replace(&mut img, l, 0, ((h + head) * rows + 4) as i64);
    }
    let font = hangul_font();
    let (yellow, gray, line) = ([0xFF, 0xF6, 0xC9], [0xE6, 0xE6, 0xE6], [0x99, 0x99, 0x99]);
    for (i, (title, png)) in cells.iter().enumerate() {
        let (x, y) = ((i % cols) as u32 * w, (i / cols) as u32 * (h + head));
        rect(&mut img, x, y, x + w, y + head, Some(yellow), Some(line));
        if let Some(f) = &font {
            draw_text(
                &mut img,
                f,
                11.0,
                x as f32 + w as f32 / 2.0,
                y as f32 + head as f32 / 2.0,
                title,
                [0, 0, 0],
            );
        }
        match png.as_ref().and_then(|b| image::load_from_memory(b).ok()) {
            Some(im) => {
                let is_std = std_ar(&im);
                let mut im = im.to_rgb8();
                if is_std {
                    let k = im.width() as f64 / 600.0;
                    let r = |v: u32| (v as f64 * k).round() as u32;
                    im = image::imageops::crop_imm(
                        &im,
                        r(crop.0),
                        r(crop.1),
                        r(crop.2) - r(crop.0),
                        r(crop.3) - r(crop.1),
                    )
                    .to_image();
                }
                let im = image::imageops::resize(&im, w, h, FilterType::CatmullRom);
                image::imageops::replace(&mut img, &im, x as i64, (y + head) as i64);
            }
            None => {
                rect(&mut img, x, y + head, x + w, y + head + h, Some(gray), None);
                if let Some(f) = font.as_ref().filter(|_| i >= past) {
                    let (cx, cy) = (
                        x as f32 + w as f32 / 2.0,
                        (y + head) as f32 + h as f32 / 2.0,
                    );
                    draw_text(&mut img, f, 15.0, cx, cy, "받지 못함", [0xD6, 0x28, 0x28]);
                }
            }
        }
        rect(&mut img, x, y + head, x + w, y + head + h, None, Some(line));
    }
    let mut out = vec![];
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

trait PipeResize {
    fn pipe_resize(self, w: u32, h: u32) -> image::RgbImage;
}
impl PipeResize for image::RgbImage {
    fn pipe_resize(self, w: u32, h: u32) -> image::RgbImage {
        image::imageops::resize(&self, w, h, image::imageops::FilterType::CatmullRom)
    }
}

/// 현재기온을 하나도 못 받았을 때의 알림
pub(crate) fn note_temps_lost() {
    jaenan_core::temps::push_note(
        "현재기온을 받지 못함 — 칸은 '미확인', 직접 확인해 주세요".into(),
    );
}

/// 신적설을 못 받았을 때의 알림
pub(crate) fn note_snow_lost() {
    jaenan_core::temps::push_note(
        "신적설을 받지 못함 — 적설량 칸은 '미확인', 직접 확인해 주세요".into(),
    );
}

/// 현재기온 18칸 + '기온기준'(공용) — 하나도 못 받았으면 칸은 '미확인', 기준 시각도 적지 않는다
/// → (값 있는 시군 기온, 쓴 정시 'YYYYMMDDHHMM')
fn now_temps(
    ctx: &mut Ctx,
    t: NaiveDateTime,
    g: &mut BTreeMap<String, String>,
    rich: &mut Vec<(String, Vec<Run>)>,
) -> (Vec<f64>, Option<String>) {
    let tm = t.format("%Y%m%d%H%M").to_string();
    let (now_t, used) = current_temps(ctx);
    let cur: Vec<Option<f64>> = SIGUN
        .iter()
        .map(|s| now_t.iter().find(|x| x.0 == *s).map(|x| x.1))
        .collect();
    row("현재", &cur, 1, g);
    if now_t.is_empty() {
        note_temps_lost();
        unknown_cells("현재", &cur, rich);
        g.insert("기온기준".into(), "현재기온 받지 못함".into());
        return (vec![], None);
    }
    g.insert(
        "기온기준".into(),
        format!(
            "{}.{}.({}) {}시 기준",
            t.month(),
            t.day(),
            wd(t.date()),
            used.as_deref().unwrap_or(&tm).get(8..10).unwrap_or("")
        ),
    );
    (cur.into_iter().flatten().collect(), used)
}

#[derive(Default)]
pub struct TitleArgs {
    pub title: Option<String>,
    /// 그림 칸 셋(한파 · 대설 · 기상전망) — ColdArgs.pics 와 같다
    pub pics: Vec<String>,
    pub boxes: Boxes,
    /// 상세기상전망 기온 분포도 — ""·"auto": 날씨해설 그림(예전 글까지) → 없으면 6칸 합성, "cmt": 해설 그림만, "six": 6칸 합성만
    pub dist: String,
}

/// 대설 — 특보 한 줄 · 기상상황 · 현재기온 + 24시간 신적설 · 그림 셋(특보 · 신적설 분포 · 위성) · 붙임 강수형태 분포도(이틀 16칸)
/// 돌려주는 것: 쓴 자료의 시각(현재기온 · 강수형태 분포도 발표)
pub fn snow(
    ctx: &mut Ctx,
    env: &Env,
    a: &TitleArgs,
    out: &Path,
) -> Result<Vec<crate::Basis>, String> {
    let t = base_time(ctx);
    let st = alert_status(ctx, t);
    let (fc, _) = forecast_temps(ctx);
    let mut g: BTreeMap<String, String> = BTreeMap::new();
    let mut rich = vec![];
    let (_, used) = now_temps(ctx, t, &mut g, &mut rich);
    let snow = new_snow(ctx, &env.root, t, SNOW_24H);
    if snow.is_none() {
        note_snow_lost();
    }
    // '현재 강설 지역' 문장은 오늘 온 눈만 — 24시간으로 세면 어제 그친 곳까지 '현재'가 된다
    let today = snow
        .is_some()
        .then(|| new_snow(ctx, &env.root, t, SNOW_TODAY))
        .flatten();
    let title = a.title.clone().unwrap_or_else(|| title_snow(&st, t));
    g.insert("제목".into(), title);
    g.insert("기준".into(), basis_text(t));
    put_text(&mut g, &mut rich, "특보현황", alert_line(&st, t));
    let text = temp_range_text(&fc, &[t.date(), t.date() + Duration::days(1)], t);
    put_text(&mut g, &mut rich, "기상상황", text);
    let when = format!(
        "{}.{}({}) {}",
        t.month(),
        t.day(),
        wd(t.date()),
        t.format("%H:%M")
    );
    put_text(
        &mut g,
        &mut rich,
        "강설지역",
        match &today {
            None => "신적설을 받지 못함 — 직접 확인".into(),
            Some(m) if m.is_empty() => format!("{when} 현재 강설 지역 없음"),
            Some(m) => format!(
                "{when} 현재 강설 지역 {}개 시군({})",
                m.len(),
                SIGUN
                    .iter()
                    .filter(|s| m.contains_key(**s))
                    .copied()
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        },
    );
    for (i, s) in SIGUN.iter().enumerate() {
        let v = snow
            .as_ref()
            .and_then(|m| m.get(*s))
            .map(|(cm, at)| format!("{cm:.1}\r\n({at})"))
            .unwrap_or_else(|| "-".into());
        g.insert(format!("적설{}", i + 1), v);
    }
    if snow.is_none() {
        unknown_cells("적설", &[None; 18], &mut rich);
    }
    let (dist, issue) = dist_map(ctx, t, "PTY", "", 2);
    let mut pics = slots(ctx, t, &a.pics, ["alert", "sd", "sat"], &a.boxes, &mut rich);
    let mut dist_at = issue.format("%m.%d. %H시 발표").to_string();
    if dist.is_none() {
        rich.push(("분포도".into(), red_run(DIST_FAIL)));
        dist_at = "받지 못함".into();
    }
    pics.extend(pic("분포도", dist, PicFit::Height(57.0)));
    fill(
        env,
        "template/서버/기후재난/04_대설대처상황보고.template",
        g,
        pics,
        rich,
        out,
    )?;
    Ok(vec![
        temp_basis(&used),
        crate::Basis::new("단기예보 강수형태 분포도", dist_at),
    ])
}

// ── 기상 전망 보고 · 상세 기상 전망 보고 ──────────────────────────────────

/// 통보문 → (종합 글, [(머리, 본문)…날 줄], 예상강수량 글, 발표)(climate._전망)
pub fn outlook_parts(
    ctx: &mut Ctx,
    base: NaiveDate,
) -> (String, Vec<(String, String)>, String, Option<NaiveDateTime>) {
    let o = jaenan_core::notice::outlook(ctx, base);
    let re = regex::Regex::new(r"^\(([^)]*)\)\s*(.*)$").unwrap();
    let (mut sum, mut days) = (String::new(), vec![]);
    for l in &o.lines {
        match re.captures(l) {
            Some(c) if c[1].replace(' ', "") == "종합" => sum = c[2].to_string(),
            Some(c) => days.push((c[1].to_string(), c[2].to_string())),
            None => days.push((String::new(), l.clone())),
        }
    }
    (
        sum,
        days,
        jaenan_core::notice::precip_text(&o),
        natural::parse_time(&o.issue),
    )
}

/// 강수 자료를 못 받은 칸 — '강우 없음'(받은 값이 모두 0) 과 다르게
pub const LOST_RAIN: &str = "강수 자료를 받지 못함 — 직접 확인";

/// [기상요약] · [예상강수량] 칸 — 통보문을 못 받았으면 둘 다 빨간 글로 그렇게 적는다(통보문은 왔는데 종합만 없으면 '통보문 종합 없음')
fn outlook_summary(
    sum: String,
    days: &[(String, String)],
    precip: &str,
    g: &mut BTreeMap<String, String>,
    rich: &mut Vec<(String, Vec<Run>)>,
) {
    let precip = precip.replacen("예상강수량", "예상 강수량", 1);
    if sum.is_empty() && days.is_empty() {
        rich.push(("기상요약".into(), table::red(jaenan_core::notice::LOST)));
        rich.push(("예상강수량".into(), table::red(precip)));
        return;
    }
    g.insert(
        "기상요약".into(),
        if sum.is_empty() {
            "통보문 종합 없음".into()
        } else {
            sum
        },
    );
    g.insert("예상강수량".into(), precip);
}

fn outlook_text(sum: &str, days: &[(String, String)]) -> String {
    if !sum.is_empty() {
        sum.to_string()
    } else {
        days.first()
            .map(|x| x.1.clone())
            .unwrap_or_else(|| jaenan_core::notice::LOST.into())
    }
}

/// 날마다 최저 · 최고 18칸 — '가저1' · '가고1' …, 머리 '날1' = '3일\r\n(토)'(climate._날표).
/// lost = 예보를 못 받았다 — 빈 칸이 '-'(발표에 아직 없는 날) 가 아니라 '미확인'
fn day_table(
    g: &mut BTreeMap<String, String>,
    rich: &mut Vec<(String, Vec<Run>)>,
    fc: &Forecast,
    days: &[NaiveDate],
    names: &[&str],
    lost: bool,
) {
    for (k, (d, n)) in days.iter().zip(names).enumerate() {
        g.insert(
            format!("날{}", k + 1),
            format!("{}일\r\n({})", d.day(), wd(*d)),
        );
        for (mm, s) in [("min", "저"), ("max", "고")] {
            let v: Vec<Option<f64>> = SIGUN
                .iter()
                .map(|sg| fc.get(&(*d, mm)).and_then(|m| m.get(sg).copied()))
                .collect();
            row(&format!("{n}{s}"), &v, 0, g);
            if lost {
                unknown_cells(&format!("{n}{s}"), &v, rich);
            }
        }
    }
}

fn day_range(fc: &Forecast, d: NaiveDate, mm: &'static str) -> Option<String> {
    range(
        &fc.get(&(d, mm))
            .map(|m| m.values().copied().collect::<Vec<_>>())
            .unwrap_or_default(),
    )
}

/// 기상 전망 보고(기후재난) — 통보문 종합 · 특보 · 그림 셋 · 현재기온 + 내일 · 모레 최저/최고
/// 돌려주는 것: 쓴 자료의 시각(현재기온 · 단기예보 기온 · 통보문)
pub fn winter(
    ctx: &mut Ctx,
    env: &Env,
    a: &TitleArgs,
    out: &Path,
) -> Result<Vec<crate::Basis>, String> {
    let t = base_time(ctx);
    let st = alert_status(ctx, t);
    let (fc, fc_issue) = forecast_temps(ctx);
    let mut g: BTreeMap<String, String> = BTreeMap::new();
    let mut rich = vec![];
    let (cur, used) = now_temps(ctx, t, &mut g, &mut rich);
    g.remove("기온기준");
    let (sum, days, _, notice_at) = outlook_parts(ctx, t.date());
    let (d1, d2) = (t.date() + Duration::days(1), t.date() + Duration::days(2));
    g.insert(
        "제목".into(),
        a.title.clone().unwrap_or_else(|| title_winter(t)),
    );
    g.insert("기준".into(), basis_text(t));
    put_text(&mut g, &mut rich, "기상전망", outlook_text(&sum, &days));
    put_text(&mut g, &mut rich, "특보현황", alert_line(&st, t));
    let mut parts = vec![];
    if let Some(r) = range(&cur) {
        parts.push(format!("현재 {r}℃"));
    }
    for d in [d1, d2] {
        if let Some(r) = day_range(&fc, d, "min") {
            parts.push(format!("{}일 {r}℃", d.day()));
        }
    }
    put_text(
        &mut g,
        &mut rich,
        "기온현황",
        if parts.is_empty() {
            "기온 자료를 받지 못함 — 직접 확인".into()
        } else {
            parts.join(", ")
        },
    );
    g.insert("날0".into(), format!("{}일\r\n({})", t.day(), wd(t.date())));
    let lost = fc_issue.is_none();
    day_table(&mut g, &mut rich, &fc, &[d1, d2], &["가", "나"], lost);
    let pics = slots(ctx, t, &a.pics, ["alert", "ta", "sat"], &a.boxes, &mut rich);
    fill(
        env,
        "template/서버/기후재난/01_기후기상전망보고.template",
        g,
        pics,
        rich,
        out,
    )?;
    Ok(vec![
        temp_basis(&used),
        fc_basis(fc_issue),
        mid_basis(),
        crate::Basis::new(
            "동네예보 통보문",
            notice_at.map_or_else(
                || "못 받음".into(),
                |t| t.format("%m.%d. %H:%M 발표").to_string(),
            ),
        ),
    ])
}

/// 날씨해설 맨 위 그림에서 '기온 분포도' 마디만 잘라 낸다.
/// 그 그림은 여러 분포도를 남색 머리띠로 위아래 붙인 한 장이고(겨울: '모레 예상 강수지역 분포도 및 내일~모레 예상 기온 분포도'),
/// 차례는 그림 설명(alt)의 '및' 차례다(글마다 다르다). 설명이 없으면(목록에 안 보인 앞 글) 가르지 않는다.
/// 기온 마디를 못 찾으면 None — 강수 그림을 대신 넣지 않는다
pub fn commentary_temp(png: &[u8], alt: Option<&str>) -> Option<Vec<u8>> {
    let secs = match put::header_sections(png) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("상세기상전망 해설 그림을 못 읽음: {e}");
            return None;
        }
    };
    let idx = match alt {
        Some(a) => {
            let parts: Vec<&str> = a.split(" 및 ").collect();
            let Some(i) = parts.iter().position(|p| p.contains("기온")) else {
                eprintln!("상세기상전망 해설 그림에 기온 분포도가 없다: {a}");
                return None;
            };
            if parts.len() == 1 && secs.len() <= 1 {
                return Some(png.to_vec()); // 기온 분포도 한 장
            }
            if parts.len() != secs.len() {
                eprintln!(
                    "상세기상전망 해설 그림 마디 {}개 ≠ 설명 {}개({a}) — 기온 분포도를 못 가름",
                    secs.len(),
                    parts.len()
                );
                return None;
            }
            i
        }
        // 차례가 글마다 다르다(새벽: '오늘~모레 예상 기온 및 내일 예상 강수지역', 오후: '모레 예상 강수지역 및 내일~모레 예상 기온')
        None => {
            eprintln!(
                "상세기상전망 해설 그림 설명이 없다(마디 {}개) — 기온 분포도를 못 가름",
                secs.len()
            );
            return None;
        }
    };
    let (y0, y1) = secs[idx];
    put::crop_rows(png, y0, y1)
        .inspect_err(|e| eprintln!("상세기상전망 기온 분포도 자르기 실패: {e}"))
        .ok()
}

/// 날씨누리 날씨해설(단기 전망) 맨 위 그림에서 부산청 '예상 기온 분포도' 마디. (그림, 발표)(climate.해설그림)
pub fn commentary_map(
    ctx: &mut Ctx,
    t: NaiveDateTime,
    stn: u32,
) -> Option<(Vec<u8>, NaiveDateTime)> {
    commentary_map_with(ctx, t, stn, false)
}

/// whole = 기온 마디를 못 가르면 가장 새 단기 전망 맨 위 그림을 통째로(옵션 '날씨해설 그림' — 사용자 2026-12-14:
/// 한파가 아니면 기온 그림이 없는 날이 많다. 무엇이든 최신 그림을 넣는다)
pub fn commentary_map_with(
    ctx: &mut Ctx,
    t: NaiveDateTime,
    stn: u32,
    whole: bool,
) -> Option<(Vec<u8>, NaiveDateTime)> {
    let h = kma::get_text(
        ctx.fetch,
        &format!("https://www.weather.go.kr/w/special-report/list.do?stn={stn}&kind=cmt"),
    )?;
    let re = regex::Regex::new(r#"cmt:(\d{12}):(\d+)"[^>]*>[^<]*/ 단기 전망"#).unwrap();
    // 가장 새 글에서 기온 마디를 못 가르면 그 앞 글로(36시간 안, 넷까지) — 사용자 2026-12-14
    let mut tries = 0;
    let mut first: Option<(Vec<u8>, NaiveDateTime)> = None;
    for c in re.captures_iter(&h) {
        let Ok(at) = NaiveDateTime::parse_from_str(&c[1], "%Y%m%d%H%M") else {
            continue;
        };
        if at > t {
            continue;
        }
        if at < t - Duration::hours(36) || tries >= 4 {
            break;
        }
        tries += 1;
        let name = format!("fax_wcmt_{}_{stn}_{}_1.png", &c[1], &c[2]);
        let url = format!("https://www.weather.go.kr/w/repositary/image/wrn_img/{name}");
        let alt = regex::Regex::new(&format!(r#"{}"\s*alt="([^"]*)""#, regex::escape(&name)))
            .ok()
            .and_then(|r| r.captures(&h).map(|m| m[1].to_string()));
        if let Some(b) = natural::fetch_image(ctx, &url, 3000) {
            if let Some(p) = commentary_temp(&b, alt.as_deref()) {
                return Some((p, at));
            }
            if first.is_none() {
                first = Some((b, at));
            }
        }
    }
    if whole { first } else { None }
}

/// 6칸 — 오늘 · 내일 · 모레의 (날, 요소, 효력 시각, 칸 제목). 최저 TMN 은 06시, 최고 TMX 는 15시 칸에 있다
pub fn temp6_cells(d0: NaiveDate) -> Vec<(NaiveDate, &'static str, NaiveDateTime, String)> {
    let mut v = vec![];
    for i in 0..3 {
        let d = d0 + Duration::days(i);
        for (code, hh, name) in [("TMN", 6, "최저기온"), ("TMX", 15, "최고기온")] {
            v.push((
                d,
                code,
                d.and_hms_opt(hh, 0, 0).unwrap(),
                format!("{}일 {name}", d.day()),
            ));
        }
    }
    v
}

/// 칸 하나에 물어볼 단기예보 발표들 — 가장 새 것, 그다음 그날 02시 · 전날 23시(지난 최저 · 최고는 새 발표에 없다)
pub fn temp6_issues(latest: NaiveDateTime, d: NaiveDate) -> Vec<NaiveDateTime> {
    let mut v = vec![latest];
    for x in [
        d.and_hms_opt(2, 0, 0).unwrap(),
        (d - Duration::days(1)).and_hms_opt(23, 0, 0).unwrap(),
    ] {
        if x < latest && !v.contains(&x) {
            v.push(x);
        }
    }
    v
}

/// 오늘 ~ 모레 예상 기온 분포도 6칸(단기예보 분포도 최저 · 최고) + 위 머리띠 + 아래 범례 한 장. (그림, 가장 새 발표)
/// 한 칸도 못 받으면 None
pub fn temp6(ctx: &mut Ctx, t: NaiveDateTime) -> Option<(Vec<u8>, NaiveDateTime)> {
    let now = now_min(ctx, t);
    let latest = natural::latest_short_issue(now);
    let mut cells: Vec<(String, Option<Vec<u8>>)> = vec![];
    for (d, code, ef, title) in temp6_cells(now.date()) {
        let mut got = None;
        for issue in temp6_issues(latest, d) {
            if ef <= issue {
                continue; // 발표 뒤 효력만 있다
            }
            let fc = (issue - Duration::hours(9)).format("%Y%m%d%H%M");
            let url = format!(
                "{}/typ03/cgi/dfs/nph-dfs_shrt_ana_5d?data0=GEMD&data1={code}&tm_fc={fc}&tm_ef={}00&dtm=H0&map=G1&mask=M&color=E&size=600&effect=NTL&overlay=S&zoom_rate=2&zoom_level=2&zoom_x=6600000&zoom_y=1700000&move=1&auto_man=m&mode=I&interval=1&rand=1412&authKey=",
                natural::API,
                ef.format("%Y%m%d%H")
            );
            if let Some(b) = natural::fetch_image(ctx, &url, 3000) {
                got = Some(b);
                break;
            }
        }
        cells.push((title, got));
    }
    let lost: Vec<&str> = cells
        .iter()
        .filter(|c| c.1.is_none())
        .map(|c| c.0.as_str())
        .collect();
    if lost.len() == cells.len() {
        return None;
    }
    if !lost.is_empty() {
        jaenan_core::temps::push_note(format!(
            "예상 기온 분포도 {}칸 중 {}칸을 받지 못함({}) — 그 칸에 적음. 방재기상플랫폼에서 직접 확인",
            cells.len(),
            lost.len(),
            lost.join(" · ")
        ));
    }
    let head = format!(
        "오늘({}일) ~ 모레({}일) 예상 기온 분포도 ({}시 발표)",
        now.day(),
        (now.date() + Duration::days(2)).day(),
        latest.format("%H")
    );
    temp6_image(&cells, &head).ok().map(|p| (p, latest))
}

/// 6칸 그림을 한 장으로 — 남색 머리띠(글) · 칸 6개(grid_image) · 범례(분포도 아래 띠)
pub fn temp6_image(cells: &[(String, Option<Vec<u8>>)], head: &str) -> Result<Vec<u8>, String> {
    // 범례 — 표준 분포도(600×1034) 맨 아래 띠(경남 자르기 990 밑)
    let legend = cells
        .iter()
        .find_map(|(_, p)| p.as_ref().and_then(|b| image::load_from_memory(b).ok()))
        // 크기가 조금 달라도(비율 2% 안) 같은 자리를 비율로 — 딱 600×1034 만 받다 범례가 빠졌다(사용자 2026-12-14)
        .filter(|im| (im.width() as f64 / im.height().max(1) as f64 - 600.0 / 1034.0).abs() < 0.02)
        .map(|im| {
            let (w, h) = (im.width(), im.height() as f64);
            let mut out = vec![];
            let _ = im
                .crop_imm(
                    0,
                    (992.0 * h / 1034.0) as u32,
                    w,
                    ((42.0 * h / 1034.0) as u32).max(1),
                )
                .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png);
            out
        });
    let grid = grid_image(cells, 0, 6, 160, legend.as_deref())?;
    let g = image::load_from_memory(&grid)
        .map_err(|e| e.to_string())?
        .to_rgb8();
    let bar = 26u32;
    let mut img =
        image::RgbImage::from_pixel(g.width(), g.height() + bar, image::Rgb([255, 255, 255]));
    rect(
        &mut img,
        0,
        0,
        g.width() - 1,
        bar - 1,
        Some([0x1F, 0x2A, 0x5C]),
        None,
    );
    if let Some(f) = hangul_font() {
        draw_text(
            &mut img,
            &f,
            14.0,
            g.width() as f32 / 2.0,
            bar as f32 / 2.0,
            head,
            [255, 255, 255],
        );
    }
    image::imageops::replace(&mut img, &g, 0, bar as i64);
    let mut out = vec![];
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// 상세 기상 전망 보고 — 통보문 종합 · 특보 · 기온 분포도 · 내일부터 닷새 최저/최고(단기예보에 없는 날은 '-')
pub fn winter5(ctx: &mut Ctx, env: &Env, a: &TitleArgs, out: &Path) -> Result<(), String> {
    let t = base_time(ctx);
    let st = alert_status(ctx, t);
    let (fc, issue) = forecast_temps(ctx);
    let mid_lost = issue.is_some() && MID_ISSUE.with(|m| m.get()).is_none();
    let (sum, days, _, _) = outlook_parts(ctx, t.date());
    let dates: Vec<NaiveDate> = (1..=5).map(|i| t.date() + Duration::days(i)).collect();
    let have: Vec<NaiveDate> = dates
        .iter()
        .copied()
        .filter(|d| {
            fc.get(&(*d, "min")).is_some_and(|m| !m.is_empty())
                || fc.get(&(*d, "max")).is_some_and(|m| !m.is_empty())
        })
        .collect();
    let mut g: BTreeMap<String, String> = BTreeMap::new();
    g.insert(
        "제목".into(),
        a.title.clone().unwrap_or_else(|| title_winter5(&fc, t)),
    );
    let mut rich = vec![];
    g.insert("기준".into(), basis_text(t));
    put_text(&mut g, &mut rich, "기상전망", outlook_text(&sum, &days));
    put_text(&mut g, &mut rich, "특보현황", alert_line(&st, t));
    g.insert(
        "분포기준".into(),
        format!("{} {} 기준", day_text(t.date()), t.format("%H:%M")),
    );
    let tr: Vec<String> = have
        .iter()
        .filter_map(|d| day_range(&fc, *d, "min").map(|r| format!("{}일 {r}℃", d.day())))
        .collect();
    let gone: Vec<String> = dates
        .iter()
        .filter(|d| !have.contains(d))
        .map(|d| format!("{}일", d.day()))
        .collect();
    if tr.is_empty() {
        let t = "단기예보 기온을 받지 못함 — 직접 확인";
        rich.push(("기온전망".into(), red_run(t)));
    } else if mid_lost && !gone.is_empty() {
        // 단기예보 뒤의 날은 중기예보 몫 — 받은 날만 적고 끝내면 '닷새 예보' 로 읽힌다
        let t = format!("{} 중기예보 기온을 받지 못함", gone.join(" · "));
        jaenan_core::temps::push_note(format!("{t} — 보고서에 그렇게 적음, 직접 확인해 주세요"));
        let mut runs = vec![Run {
            text: format!("{}, ", tr.join(", ")),
            ..Default::default()
        }];
        runs.extend(red_run(format!("{t} — 직접 확인")));
        rich.push(("기온전망".into(), runs));
    } else {
        g.insert("기온전망".into(), tr.join(", "));
    }
    day_table(
        &mut g,
        &mut rich,
        &fc,
        &dates,
        &["가", "나", "다", "라", "마"],
        issue.is_none() || mid_lost,
    );
    // 기온 분포도 — 자동: 날씨해설 그림(예전 글까지) → 6칸 합성 → 현재기온 분포도. 옵션으로 하나만 고를 수 있다(사용자 2026-12-14)
    let mode = a.dist.as_str();
    let mut got = None;
    if mode != "six" {
        got = commentary_map_with(ctx, t, 159, mode == "cmt");
    }
    if got.is_none() && mode != "cmt" {
        got = temp6(ctx, t);
    }
    let png = match got {
        Some((b, at)) => {
            g.insert(
                "분포기준".into(),
                format!("{} {} 발표", day_text(at.date()), at.format("%H:%M")),
            );
            Some(b)
        }
        None => {
            // 현재기온 분포도(기온이다 — 강수 그림은 대신 넣지 않는다). 서식 제목이 '예상 기온 분포도' 라 바꿔 넣은 것을 '분포기준' 칸에 적는다
            g.remove("분포기준");
            let (png, why, note) = match obs_map_at(ctx, t, "ta") {
                Some((b, at)) => (
                    Some(b),
                    format!(
                        "현재 기온 {}.{}. {} 관측(예상 그림을 받지 못함)",
                        at.month(),
                        at.day(),
                        at.format("%H:%M")
                    ),
                    "예상 기온 분포도를 받지 못함 — 현재 기온 분포도로 대신 넣음. 직접 확인",
                ),
                None => (
                    None,
                    "받지 못함 — 직접 확인".to_string(),
                    "예상 기온 분포도를 받지 못함 — 그림 칸을 비움. 직접 확인",
                ),
            };
            jaenan_core::temps::push_note(note.into());
            let mut run = red_run(why);
            run[0].pt = Some(10.0); // `CAPTION` 과 같은 크기
            rich.push(("분포기준".into(), run));
            png
        }
    };
    // 칸 안에 비율대로(자르지 않는다) — 칸은 약 170×47mm, 해설 기온 마디는 가로로 길다
    let pics = pic("분포도", png, PicFit::Fit);
    fill(
        env,
        "template/서버/기후재난/02_상세기상전망보고.template",
        g,
        pics,
        rich,
        out,
    )
}

// ── 풍수해 기상 전망보고 ───────────────────────────────────────────────────

/// 날 줄 넷 — 넷째 칸에 나머지를 잇는다. 머리 굵게, 본문은 굵게 끄기(칸이 굵은 머리 자리에 있다). 없는 칸은 문단째 지운다
fn day_lines(
    days: &[(String, String)],
    rich: &mut Vec<(String, Vec<Run>)>,
    drops: &mut Vec<(String, usize, bool)>,
) {
    for i in 1..=4usize {
        if i <= days.len() {
            let (h, b) = if i < 4 || days.len() <= 4 {
                days[i - 1].clone()
            } else {
                (
                    days[3].0.clone(),
                    days[3..]
                        .iter()
                        .map(|x| x.1.as_str())
                        .collect::<Vec<_>>()
                        .join(" "),
                )
            };
            let mut runs = vec![];
            if !h.is_empty() {
                runs.push(Run {
                    text: format!("({h}) "),
                    bold: Some(true),
                    ..Default::default()
                });
            }
            runs.push(Run {
                text: b,
                bold: Some(false),
                ..Default::default()
            });
            rich.push((format!("전망{i}"), runs));
        } else {
            drops.push((format!("전망{i}"), 0, false));
        }
    }
}

/// 풍수해 기상 전망보고 — 통보문 종합 · 날마다 한 줄(머리 굵게) · 예상 강수량 · 3시간 강수량 분포도(사흘, 24칸)
pub fn outlook(ctx: &mut Ctx, env: &Env, a: &TitleArgs, out: &Path) -> Result<(), String> {
    let t = base_time(ctx);
    let (sum, days, precip, _) = outlook_parts(ctx, t.date());
    let mut g: BTreeMap<String, String> = BTreeMap::new();
    g.insert(
        "제목".into(),
        a.title.clone().unwrap_or_else(|| title_outlook(t)),
    );
    g.insert("기준".into(), basis_text(t));
    let (mut rich, mut drops) = (vec![], vec![]);
    day_lines(&days, &mut rich, &mut drops);
    outlook_summary(sum, &days, &precip, &mut g, &mut rich);
    let (dist, _) = dist_map(ctx, t, "R06", "3", 3);
    if dist.is_none() {
        rich.push(("분포도".into(), red_run(DIST_FAIL)));
    }
    let pics = pic("분포도", dist, PicFit::Width(None));
    fill_with(
        env,
        "template/서버/풍수해/03_풍수해기상전망보고.template",
        g,
        pics,
        rich,
        drops,
        |_, _| {},
        out,
    )
}

// ── 기상상황 및 강우예상 보고 ──────────────────────────────────────────────

/// 그림 범위(⚙ nature_acc_view · nature_radar_view) — 기본 '127.8,35.9,2' · '2,43,32'
pub struct ViewArgs {
    pub acc_view: String,
    pub radar_view: String,
}
impl Default for ViewArgs {
    fn default() -> Self {
        Self {
            acc_view: "127.8,35.9,2".into(),
            radar_view: "2,43,32".into(),
        }
    }
}

fn g_fmt(x: f64) -> String {
    let s = format!("{x}");
    s.strip_suffix(".0").map(String::from).unwrap_or(s)
}

/// '127.8,35.9,2' → (경도, 위도, 확대). 못 읽거나 한반도 밖이면 기본값(누적범위)
pub fn acc_range(v: &str) -> (f64, f64, f64) {
    let p: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    match p[..] {
        [lon, lat, z]
            if (120.0..=135.0).contains(&lon)
                && (30.0..=42.0).contains(&lat)
                && (0.5..=20.0).contains(&z) =>
        {
            (lon, lat, z)
        }
        _ => (127.8, 35.9, 2.0),
    }
}
/// '2,43,32' → 'zoom_level=2&zoom_x=4300000&zoom_y=3200000'(레이더확대)
pub fn radar_zoom(v: &str) -> String {
    let p: Vec<&str> = v.split(',').map(str::trim).collect();
    let ok = p.len() == 3
        && p[0].parse::<usize>().is_ok_and(|n| {
            n <= 7
                && p[1].len() == n
                && p[2].len() == n
                && (n == 0
                    || format!("{}{}", p[1], p[2])
                        .chars()
                        .all(|c| c.is_ascii_digit()))
        });
    let (n, x, y) = if ok {
        (p[0].to_string(), p[1].to_string(), p[2].to_string())
    } else {
        ("2".into(), "43".into(), "32".into())
    };
    format!("zoom_level={n}&zoom_x={x:0<7}&zoom_y={y:0<7}")
}

/// 기간 누적 강수 분포도(AWS 객관분석 rn_acc) — 못 받으면 레이더 누적(PCPH)(_natural_report.그림모으기 누적)
pub fn acc_rain_map(
    ctx: &mut Ctx,
    start: NaiveDateTime,
    end: NaiveDateTime,
    view: &str,
) -> Option<Vec<u8>> {
    let t = now_min(ctx, end).with_second(0)?;
    let acc = 1.max(((t - start).num_seconds() as f64 / 60.0).round() as i64);
    let (lon, lat, z) = acc_range(view);
    let url = format!(
        "{}/typ01/cgi-bin/aws/nph-sfc_obs_img?tm={}&obs=rn_acc&acc={acc}&val=1&stn=1&obj=mq&map=HD&lon={}&lat={}&zoom={}&size=600&legend=1&title=1&lonlat=0&typ=0&wv=0&gov=KMA&authKey=",
        natural::API,
        t.format("%Y%m%d%H%M"),
        g_fmt(lon),
        g_fmt(lat),
        g_fmt(z)
    );
    natural::fetch_image(ctx, &url, 3000).or_else(|| {
        let acc = 60.max(((end - start).num_seconds() as f64 / 3600.0).ceil() as i64 * 60);
        radar(
            ctx,
            end,
            &format!("cmp=PCPH&qcd=MSK&obs=ECHO&acc={acc}"),
            natural::RADAR_ALL,
        )
    })
}

/// 강수 표 — 시작이 자정이면 'N일', 아니면 '최근 N시간'(앞 칸 묶기)(_natural_report.강수표)
pub fn rain_table(
    ctx: &mut Ctx,
    root: &Path,
    start: NaiveDateTime,
    end: NaiveDateTime,
) -> Option<jaenan_core::rtable::Table> {
    use jaenan_core::rtable;
    let base_dt = (ctx.now - end > Duration::days(2)).then_some(end);
    let (days, hours) = if (start.hour(), start.minute()) == (0, 0) {
        let d = ((end - Duration::minutes(1)).date() - start.date()).num_days() + 1;
        (if end.hour() == 0 { 1.max(d - 1) } else { d }, None)
    } else {
        (
            2,
            Some(1.max(((end - start).num_seconds() as f64 / 3600.0).ceil() as u32)),
        )
    };
    let st = rtable::load_stations(root);
    let mut t = rtable::build(ctx, &st, base_dt, days, hours, true)?;
    if hours.is_some() {
        rtable::fold_hours(&mut t, 5);
    }
    Some(t)
}

/// 시군 18곳의 기간 누적강수
pub struct SigunRain {
    /// 값 글('0.0') — 못 받은 곳은 'none'
    pub vals: Vec<String>,
    /// 실제로 쓴 끝 시각 — 마지막 정시 자료가 아직이면 앞 시각
    pub end: NaiveDateTime,
}
impl SigunRain {
    pub fn nums(&self) -> Vec<Option<f64>> {
        self.vals.iter().map(|x| x.parse().ok()).collect()
    }
    /// 못 받은 시군
    pub fn lost(&self) -> Vec<&'static str> {
        let n = self.nums();
        SIGUN
            .iter()
            .zip(n)
            .filter(|(_, v)| v.is_none())
            .map(|(s, _)| *s)
            .collect()
    }
    /// 도 평균 글 — '28.4㎜ (… 기준)', 일부만 받았으면 괄호 안에 '(…, 16곳 기준)'(괄호가 둘이면 두 줄로 꺾인다), 하나도 없으면 None(부르는 쪽이 받지 못했다고 적는다)
    pub fn avg_text(&self, start: NaiveDateTime) -> Option<String> {
        let v: Vec<f64> = self.nums().into_iter().flatten().collect();
        if v.is_empty() {
            return None;
        }
        let avg = v.iter().sum::<f64>() / v.len() as f64;
        Some(if v.len() == SIGUN.len() {
            avg_text(Some(jaenan_core::rtable::round1(avg)), start, self.end)
        } else {
            avg_text(Some(avg), start, self.end).replacen(
                " 기준)",
                &format!(", {}곳 기준)", v.len()),
                1,
            )
        })
    }
    /// '누적 평균강우량' 칸 — 하나도 못 받았으면 '-' 가 아니라 빨간 글
    pub(crate) fn put_avg(
        &self,
        key: &str,
        start: NaiveDateTime,
        g: &mut BTreeMap<String, String>,
        rich: &mut Vec<(String, Vec<Run>)>,
    ) {
        match self.avg_text(start) {
            Some(t) => {
                g.insert(key.into(), t);
            }
            None => rich.push((key.into(), red_run(LOST_RAIN))),
        }
    }
    /// 빠진 시군 알림 — 많으면 팝업, 두어 곳이면 로그로만(문서에는 적혀 있다)
    pub fn note(&self) {
        let lost = self.lost();
        jaenan_core::temps::push_lost(
            lost.len(),
            if lost.len() == SIGUN.len() {
                "시군별 강우량을 하나도 받지 못함 — 강우 현황을 직접 확인해 주세요".into()
            } else {
                format!(
                    "시군별 강우량 {}곳을 받지 못함({}) — 평균 · 순위는 받은 곳만, 직접 확인해 주세요",
                    lost.len(),
                    lost.join(" · ")
                )
            },
        );
    }
}

/// 시군 18곳 기간 누적 — 기상청 AWS 대표지점(일일상황보고 1강~18강과 같은 셈). 받아 둔 것(스방 기간누적)이 있으면 그것으로(`given`)
pub fn sigun_rain(
    ctx: &mut Ctx,
    start: NaiveDateTime,
    end: NaiveDateTime,
    given: Option<&jaenan_core::rain::Given>,
) -> SigunRain {
    use jaenan_core::rain;
    let none = || vec!["none".to_string(); SIGUN.len()];
    match given {
        Some(rain::Given::Blank) => return SigunRain { vals: none(), end },
        Some(rain::Given::Avg(m)) if !m.is_empty() => {
            let v = |s: &&str| rain::find(m, s).map_or("none".into(), |x| format!("{x:.1}"));
            return SigunRain {
                vals: SIGUN.iter().map(v).collect(),
                end,
            };
        }
        _ => {}
    }
    let (tm, st) = (
        end.format("%Y%m%d%H00").to_string(),
        start.format("%Y%m%d%H00").to_string(),
    );
    let Some((st, en)) = rain::period(&tm, Some(&st)).map(|p| rain::clamp_hour(p, ctx.now)) else {
        return SigunRain { vals: none(), end };
    };
    let (got, used) = rain::sums_upto(ctx, st, en, &jaenan_core::REP_STN);
    let v = |s: &u32| got.get(s).map_or("none".into(), |x| format!("{x:.1}"));
    SigunRain {
        vals: jaenan_core::REP_STN.iter().map(v).collect(),
        end: used,
    }
}

/// '28.4㎜ (10.18. 00:00 ~ 10.19. 02:00 기준)'
pub fn avg_text(avg: Option<f64>, start: NaiveDateTime, end: NaiveDateTime) -> String {
    match avg {
        None => "-".into(),
        Some(a) => format!(
            "{a:.1}㎜ ({} ~ {} 기준)",
            natural::short_time(start.with_minute(0).unwrap()),
            natural::short_time(end.with_minute(0).unwrap())
        ),
    }
}

pub fn sigun_full(s: &str) -> String {
    let i = SIGUN.iter().position(|x| *x == s).unwrap_or(99);
    if i == 99 {
        s.to_string()
    } else {
        format!("{s}{}", if i < 8 { "시" } else { "군" })
    }
}

pub struct RainFcArgs {
    pub title: Option<String>,
    pub start: Option<NaiveDateTime>,
    pub end: Option<NaiveDateTime>,
    pub view: ViewArgs,
}

/// (풍수해) 기상상황 및 강우예상 보고 — 기상전망 · 강우량 현황 · 그림 셋 · 시군별 시간대 강우량 표 · 3시간 강수형태 분포도(사흘)
pub fn rainfc(ctx: &mut Ctx, env: &Env, a: &RainFcArgs, out: &Path) -> Result<(), String> {
    let end = a.end.unwrap_or_else(|| base_time(ctx));
    let start = a
        .start
        .unwrap_or_else(|| end.date().and_hms_opt(0, 0, 0).unwrap());
    let rain = sigun_rain(ctx, start, end, None);
    let tb = rain_table(ctx, &env.root, start, end);
    let basis = now_min(ctx, end);
    let pic_alert = boxed("n_alert", alert_map_at(ctx, basis, "128.25", "35.4", 95, 1));
    let pic_acc = boxed("acc", acc_rain_map(ctx, start, end, &a.view.acc_view));
    let pic_radar = boxed(
        "n_radar",
        radar(
            ctx,
            end,
            "cmp=HSR&qcd=HSLP&obs=ECHD&acc=",
            &radar_zoom(&a.view.radar_view),
        ),
    );
    let (sum, days, precip, _) = outlook_parts(ctx, end.date());
    let st = alert_status(ctx, end);
    let (dist, issue) = dist_map(ctx, end, "PTY", "", 3);
    let mut g: BTreeMap<String, String> = BTreeMap::new();
    g.insert(
        "제목".into(),
        a.title.clone().unwrap_or_else(|| title_rainfc(end)),
    );
    g.insert("기준".into(), basis_text(end));
    let (mut rich, mut drops) = (vec![], vec![]);
    put_text(&mut g, &mut rich, "특보현황", alert_line(&st, end));
    rain.put_avg("누적평균강우량", start, &mut g, &mut rich);
    g.insert("분포기준".into(), natural::short_time(basis));
    day_lines(&days, &mut rich, &mut drops);
    outlook_summary(sum, &days, &precip, &mut g, &mut rich);
    let mut nums: Vec<(f64, String)> = vec![];
    for (i, s) in SIGUN.iter().enumerate() {
        let v = &rain.vals[i];
        let v = if ["", "none", "None"].contains(&v.as_str()) {
            "-".to_string()
        } else {
            v.clone()
        };
        g.insert(
            format!("강우{}{}", if i < 9 { "가" } else { "나" }, i % 9 + 1),
            v.clone(),
        );
        if let Ok(x) = v.parse::<f64>() {
            nums.push((x, sigun_full(s)));
        }
    }
    rain.note();
    let mut sorted = nums.clone();
    sorted.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let top: Vec<String> = sorted
        .iter()
        .take(3)
        .filter(|x| x.0 > 0.0)
        .map(|(v, n)| format!("{n} {v:.1} ㎜"))
        .collect();
    if nums.is_empty() {
        rich.push((
            "강우순위".into(),
            table::red(format!("※ 강우 순위 : {LOST_RAIN}")),
        ));
    } else {
        g.insert(
            "강우순위".into(),
            format!(
                "※ 강우 순위 : {}",
                if top.is_empty() {
                    "강우 없음".into()
                } else {
                    top.join(", ")
                }
            ),
        );
    }
    let picked = tb
        .as_ref()
        .map(|t| jaenan_core::rtable::top_stations(t, 1, 3))
        .unwrap_or_default();
    let dw: Vec<String> = picked
        .iter()
        .map(|(v, sg, at)| {
            format!(
                "{}({at}) {v:.1}mm",
                sigun_full(&sg.chars().take(2).collect::<String>())
            )
        })
        .collect();
    if tb.as_ref().is_none_or(|t| t.avg.total.is_nan()) {
        rich.push((
            "다우시군".into(),
            table::red(format!("다우 시군 : {LOST_RAIN}")),
        ));
    } else {
        g.insert(
            "다우시군".into(),
            format!(
                "다우 시군 : {}",
                if dw.is_empty() {
                    "강우 없음".into()
                } else {
                    dw.join(", ")
                }
            ),
        );
    }
    let mut pics = vec![];
    let mut lost = vec![];
    for (f, name, p) in [
        ("특보", "특보 지도", pic_alert),
        ("누적강수", "누적강수 분포도", pic_acc),
        ("레이더", "레이더 영상", pic_radar),
    ] {
        if p.is_none() {
            lost.push((f.to_string(), name));
        }
        pics.extend(pic(f, p, PicFit::Cover(None)));
    }
    lost_pics(lost, &mut rich);
    if dist.is_some() {
        let h = dist
            .as_ref()
            .and_then(|b| jaenan_hwp::png_size(b).ok())
            .map(|(w, h)| 170f64.min((272.0 * h as f64 / w as f64).round()))
            .unwrap_or(130.0);
        pics.extend(pic("분포도", dist, PicFit::Width(Some(h))));
        rich.push((
            "분포도기준".into(),
            vec![Run {
                text: format!("단기예보 {} 발표 기준", issue.format("%m.%d. %H시")),
                pt: Some(10.0),
                font: Some("맑은 고딕".into()),
                ..Default::default()
            }],
        ));
    } else {
        rich.push(("분포도".into(), red_run(DIST_FAIL)));
        g.insert("분포도기준".into(), " ".into());
    }
    let grid = tb.as_ref().map(|t| table::Grid {
        fill_mm: Some(212.0),
        pt: Some(11.0),
        ..table::rain_grid(t)
    });
    if grid.is_none() {
        rich.push(("표_강수량".into(), table::red(LOST_RAIN)));
    }
    fill_with(
        env,
        "template/서버/풍수해/06_기상상황및강우예상보고.template",
        g,
        pics,
        rich,
        drops,
        |doc, text| {
            if let Some(gr) = &grid {
                match table::make(doc, "표_강수량", gr) {
                    Ok(()) => text.insert("표_강수량".into(), String::new()),
                    Err(_) => text.insert("표_강수량".into(), "표를 만들지 못했습니다".into()),
                };
            }
        },
        out,
    )
}

// ── 현재기온 출처(스방) ──────────────────────────────────────────────────

/// 스방 현재기온 덮어쓰기 — ({시군: ℃}, 쓴 정시)
type TempOverride = Option<(Vec<(&'static str, f64)>, String)>;

thread_local! {
    static TEMP_OVERRIDE: std::cell::RefCell<TempOverride> = const { std::cell::RefCell::new(None) };
}

/// 스방 [보고서 › 기온] 현재기온({시군: ℃}, 쓴 정시 'YYYYMMDDHHMM') — 18개 시군이 다 있을 때만 쓴다(climate.현재기온).
/// 앱이 보고서를 부르기 전에 같은 스레드에서 넣고, 끝나면 None 으로 지운다. 없으면 기상청 AWS 대표지점
pub fn set_temp_override(v: Option<(HashMap<String, f64>, String)>) -> bool {
    let v = v.and_then(|(m, used)| {
        let all: Option<Vec<(&'static str, f64)>> =
            SIGUN.iter().map(|s| m.get(*s).map(|x| (*s, *x))).collect();
        all.map(|a| (a, used))
    });
    let ok = v.is_some();
    TEMP_OVERRIDE.with(|t| *t.borrow_mut() = v);
    ok
}

thread_local! {
    /// 이번 보고서에서 빨간 글씨로 넣을 칸(현재기온을 대신 채운 시군 — '현재{n}') — `fill_with` 가 꺼내 쓴다
    static RED: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// 대신 채운 현재기온 칸(빨간 글씨) — 꺼내 간다([`crate::respond`] 는 모은 자료에 두고 채울 때마다 쓴다)
pub(crate) fn take_red() -> Vec<(String, String)> {
    RED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

pub(crate) fn current_temps(ctx: &mut Ctx) -> (Vec<(&'static str, f64)>, Option<String>) {
    if let Some((v, used)) = TEMP_OVERRIDE.with(|t| t.borrow().clone()) {
        return (v, Some(used));
    }
    let (out, used, subs) = temps::collect_full(ctx);
    RED.with(|r| {
        let mut r = r.borrow_mut();
        r.clear(); // 지난 작업(같은 일꾼 스레드)이 남긴 것
        for s in &subs {
            if let Some(i) = SIGUN.iter().position(|c| *c == s.sigun) {
                r.push((format!("현재{}", i + 1), s.cell(1)));
            }
        }
    });
    (out, used)
}
