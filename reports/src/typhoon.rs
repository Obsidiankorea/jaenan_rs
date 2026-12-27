//! 태풍 서식 — 태풍 예상경로보고 · 태풍 대비 상황판단회의. 서버판 `server/typhoon.py`.
//!
//! 자료: 기상청 태풍목록(typ_lst — 이름 · 이름 뜻) · 태풍정보+예측(typ_data — 분석 · 예측 위치, 강도, 반경, 70% 확률반경).
//! 표 · 구역(감시 · 경계 · 비상) 진입 시각은 계산, 진로도는 기상청 지도 서버(typgis WMS) 바탕도 위에 직접 그린다.
//! 진로도 그림 크기(픽셀)는 파이썬 matplotlib 판과 같다(figsize 8.4 × 8.4/비율 인치, 150dpi) — 한글 파일의 그림 크기가 같게.
//! shortcut: 그림 속 글자는 굵게 없이 · 범례 상자는 단순하게(matplotlib 와 똑같은 모양은 아니다).

use crate::climate::{self, Env};
use crate::put::{Pic, PicFit};
use chrono::{Datelike, Duration, NaiveDateTime, Timelike};
use jaenan_core::{Ctx, kma, natural};
use jaenan_hwp::Run;
use std::collections::BTreeMap;
use std::path::Path;

const WD: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];
/// 구역 — 들어선 것으로 보는 조건: 위도 이상 · 경도 이하
pub const ZONES: [(&str, f64, f64); 3] = [
    ("감시", 16.0, 141.5),
    ("경계", 25.0, 135.0),
    ("비상", 28.0, 132.0),
];

fn wd(t: NaiveDateTime) -> &'static str {
    WD[t.weekday().num_days_from_monday() as usize]
}

/// 16방위 → 한글
pub fn dir_ko(d: &str) -> String {
    let m = [
        ("N", "북"),
        ("NNE", "북북동"),
        ("NE", "북동"),
        ("ENE", "동북동"),
        ("E", "동"),
        ("ESE", "동남동"),
        ("SE", "남동"),
        ("SSE", "남남동"),
        ("S", "남"),
        ("SSW", "남남서"),
        ("SW", "남서"),
        ("WSW", "서남서"),
        ("W", "서"),
        ("WNW", "서북서"),
        ("NW", "북서"),
        ("NNW", "북북서"),
    ];
    m.iter()
        .find(|x| x.0 == d)
        .map(|x| x.1.to_string())
        .unwrap_or_else(|| d.to_string())
}

/// 태풍 목록 한 줄
#[derive(Clone, Debug)]
pub struct Typhoon {
    pub yy: i32,
    pub typ: u32,
    /// 진행 중
    pub now: bool,
    pub name: String,
    pub en: String,
    /// 이름 뜻 '제31호 태풍 인파(IN-FA)는 … 의미함.'
    pub rem: String,
}

fn get_lines(ctx: &mut Ctx, q: &str) -> Option<Vec<String>> {
    let url = format!("{}/typ01/url/{q}&authKey=", natural::API);
    let t = (0..3).find_map(|_| kma::get_text(ctx.fetch, &url))?;
    Some(
        t.lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .map(String::from)
            .collect(),
    )
}

/// 그 해 태풍 목록(typ_lst) — 못 받으면 None(빈 목록 = 그 해 태풍 없음)
pub fn list(ctx: &mut Ctx, yy: i32) -> Option<Vec<Typhoon>> {
    let mut out = vec![];
    for l in get_lines(ctx, &format!("typ_lst.php?YY={yy}&disp=0&help=0"))? {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 8 {
            continue;
        }
        let rem = if f.len() > 8 {
            l.split_once(f[7])
                .map(|x| x.1.trim().to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        out.push(Typhoon {
            yy: f[0].parse().unwrap_or(0),
            typ: f[1].parse().unwrap_or(0),
            now: f[2] == "1",
            name: f[6].into(),
            en: f[7].into(),
            rem,
        });
    }
    Some(out)
}
const LIST_FAIL: &str = "태풍 목록을 기상청에서 받지 못했습니다 — 잠시 뒤 다시 만들어 주세요";

/// 보고서에 쓸 태풍 — typ 를 주면 그것(없으면 목록 전체에서), 진행 중인 것 가운데 마지막. 진행 중인 것이 없으면 Err(파이썬 태풍없음).
/// any_state = 진행 여부를 보지 않고 typ 그대로(기준 시험 · 지난 태풍 재현 — 녹화 때 FORCE_TYP 와 같다)
pub fn pick(
    ctx: &mut Ctx,
    t: NaiveDateTime,
    typ: Option<u32>,
    any_state: bool,
) -> Result<Typhoon, String> {
    let mut lst = list(ctx, t.year()).ok_or(LIST_FAIL)?;
    // 해를 넘긴 태풍 — 올해 것이 없거나, 1 · 2월에 올해 목록에 진행 중인 것이 없으면 지난해 목록도(올해 것을 뒤에 — 뒤에서부터 찾는다)
    if lst.is_empty() || (t.month() <= 2 && !lst.iter().any(|x| x.now)) {
        let mut old = list(ctx, t.year() - 1).ok_or(LIST_FAIL)?;
        old.append(&mut lst);
        lst = old;
    }
    if any_state && let Some(n) = typ {
        return lst
            .into_iter()
            .rfind(|x| x.typ == n)
            .ok_or_else(|| format!("제{n}호 태풍이 목록에 없다"));
    }
    if let Some(n) = typ {
        let f: Vec<Typhoon> = lst.iter().filter(|x| x.typ == n).cloned().collect();
        if !f.is_empty() {
            lst = f;
        }
    }
    lst.into_iter()
        .rfind(|x| x.now)
        .ok_or_else(|| "현재 태풍이 없어서 만들 수 없습니다".into())
}

#[cfg(test)]
mod pick_tests {
    use super::*;

    /// 해 → 목록(없으면 못 받음)
    struct Lists(Vec<(i32, &'static str)>, usize);
    impl jaenan_core::Fetch for Lists {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            self.1 += 1;
            self.0
                .iter()
                .find(|(y, _)| url.contains(&format!("YY={y}&")))
                .map(|(_, t)| format!("#START7777\n{t}#7777END\n").into_bytes())
                .ok_or("HTTP 504".into())
        }
    }
    fn at(
        l: Vec<(i32, &'static str)>,
        month: u32,
        typ: Option<u32>,
    ) -> (Result<u32, String>, usize) {
        let now = chrono::NaiveDate::from_ymd_opt(2027, month, 3)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap();
        let mut f = Lists(l, 0);
        let mut ctx = Ctx {
            tm: now.format("%Y%m%d%H%M").to_string(),
            now,
            kind: jaenan_core::Kind::Weather,
            fetch: &mut f,
        };
        let r = pick(&mut ctx, now, typ, false).map(|x| x.typ);
        (r, f.1)
    }
    const OLD: &str = "2026 31 1 3 202612280000 202701050000 인파 IN-FA 불꽃놀이\n";
    const DONE: &str = "2027 1 0 3 202701010000 202701020000 하나 HANA 첫째\n";

    /// 목록을 못 받은 것과 태풍이 없는 것을 가른다
    #[test]
    fn 못_받은_목록은_태풍_없음이_아니다() {
        let none = "현재 태풍이 없어서 만들 수 없습니다";
        assert_eq!(at(vec![], 8, None).0.unwrap_err(), LIST_FAIL);
        assert!(LIST_FAIL.contains("받지 못"));
        assert_eq!(at(vec![(2027, DONE)], 8, None), (Err(none.into()), 1));
        assert_eq!(at(vec![(2027, "")], 8, None).0.unwrap_err(), LIST_FAIL); // 지난해 목록도 못 물었다
        assert_eq!(
            at(vec![(2027, ""), (2026, "")], 8, None).0.unwrap_err(),
            none
        );
    }

    /// 새해 — 올해 첫 태풍이 끝났어도 지난해 끝에 생겨 아직 진행 중인 태풍을 찾는다. 그 밖의 달은 예전처럼 올해 것만
    #[test]
    fn 해를_넘긴_태풍도_찾는다() {
        let both = || vec![(2027, DONE), (2026, OLD)];
        assert_eq!(at(both(), 1, None).0, Ok(31));
        assert_eq!(at(both(), 1, Some(31)).0, Ok(31));
        assert!(at(both(), 3, None).0.is_err());
        let live = "2027 1 1 3 202701010000 202701060000 하나 HANA 첫째\n";
        assert_eq!(
            at(vec![(2027, live)], 1, None),
            (Ok(1), 1),
            "올해 것이 있으면 묻지 않는다"
        );
    }
}

/// typ_data 한 줄
#[derive(Clone, Debug)]
pub struct Row {
    pub ft: i32,
    pub seq: i32,
    /// 분석 시각(KST)
    pub an: NaiveDateTime,
    /// 그 위치 시각(KST)
    pub tm: NaiveDateTime,
    pub lat: f64,
    pub lon: f64,
    pub dir: String,
    pub sp: Option<f64>,
    pub ps: Option<f64>,
    pub ws: Option<f64>,
    pub r15: Option<f64>,
    pub r25: Option<f64>,
    pub rad: Option<f64>,
    pub ed15: String,
    pub er15: Option<f64>,
    pub loc: String,
    pub ed25: String,
    pub er25: Option<f64>,
}

/// 앞에서 n 칸을 띄어쓰기로 떼고 나머지를 통째로(파이썬 split(None, n))
fn split_n(l: &str, n: usize) -> Vec<String> {
    let mut out = vec![];
    let mut rest = l.trim_start();
    while out.len() < n && !rest.is_empty() {
        match rest.find(char::is_whitespace) {
            Some(i) => {
                out.push(rest[..i].to_string());
                rest = rest[i..].trim_start();
            }
            None => {
                out.push(rest.to_string());
                rest = "";
            }
        }
    }
    if !rest.is_empty() {
        out.push(rest.to_string());
    }
    out
}

fn parse_row(l: &str) -> Option<Row> {
    let f: Vec<&str> = l.split_whitespace().collect();
    if f.len() < 19 {
        return None;
    }
    let tail = l
        .trim_end()
        .trim_end_matches(',')
        .split_whitespace()
        .last()
        .unwrap_or("");
    let mut tp = tail.split(',');
    let (ed25, er25) = (
        tp.next().unwrap_or("").to_string(),
        tp.next().unwrap_or("").to_string(),
    );
    let s18 = split_n(l, 18);
    let loc = s18
        .get(18)
        .map(|x| {
            x.rsplit_once(char::is_whitespace)
                .map(|y| y.0)
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    let n = |v: &str| {
        if v == "-999" || v == "-999.0" {
            None
        } else {
            v.parse::<f64>().ok()
        }
    };
    let t = |v: &str| {
        NaiveDateTime::parse_from_str(v, "%Y%m%d%H%M")
            .ok()
            .map(|x| x + Duration::hours(9))
    };
    Some(Row {
        ft: f[0].parse().ok()?,
        seq: f[3].parse().ok()?,
        an: t(f[5])?,
        tm: t(f[6])?,
        lat: f[7].parse().ok()?,
        lon: f[8].parse().ok()?,
        dir: f[9].into(),
        sp: n(f[10]),
        ps: n(f[11]),
        ws: n(f[12]),
        r15: n(f[13]),
        r25: n(f[14]),
        rad: n(f[15]),
        ed15: f[16].into(),
        er15: n(f[17]),
        loc,
        er25: if er25.is_empty() { None } else { n(&er25) },
        ed25,
    })
}

/// (지난 분석, 이번 발표 [현재 + 예측…], 하루 앞 발표 같은 꼴 — 못 받으면 None)
type Data = (Vec<Row>, Vec<Row>, Option<Vec<Row>>);
const DATA_FAIL: &str = "태풍 발표 자료를 기상청에서 받지 못했습니다 — 잠시 뒤 다시 만들어 주세요";

/// t(KST) 이전 마지막 발표. 못 받은 것(Err)과 발표가 없는 것(빈 목록)은 다르다
pub fn data(ctx: &mut Ctx, ty: &Typhoon, t: NaiveDateTime) -> Result<Data, String> {
    let (yy, typ) = (ty.yy, ty.typ);
    let all: Vec<Row> = get_lines(
        ctx,
        &format!("typ_data.php?YY={yy}&typ={typ}&seq=&mode=0&disp=0&help=0"),
    )
    .ok_or(DATA_FAIL)?
    .iter()
    .filter_map(|l| parse_row(l))
    .collect();
    let mut an: Vec<Row> = all.iter().filter(|r| r.an <= t).cloned().collect();
    if an.is_empty() {
        an = all;
    }
    if an.is_empty() {
        return Ok((vec![], vec![], Some(vec![])));
    }
    let mut issue = |seq: i32| -> Option<Vec<Row>> {
        let rows: Vec<Row> = get_lines(
            ctx,
            &format!("typ_data.php?YY={yy}&typ={typ}&seq={seq}&mode=1&disp=0&help=0"),
        )?
        .iter()
        .filter_map(|l| parse_row(l))
        .collect();
        let mut out: Vec<Row> = rows
            .iter()
            .filter(|r| r.seq == seq && r.ft == 0)
            .take(1)
            .cloned()
            .collect();
        let mut fc: Vec<Row> = rows
            .into_iter()
            .filter(|r| r.seq == seq && r.ft == 1)
            .collect();
        fc.sort_by_key(|r| r.tm);
        out.extend(fc);
        Some(out)
    };
    let last = an.last().unwrap().seq;
    let prev = 1.max(last - 4);
    let now = issue(last).ok_or(DATA_FAIL)?;
    let before = if prev < last {
        issue(prev)
    } else {
        Some(vec![])
    };
    Ok((an, now, before))
}

/// 2026 정량 강도 1~5(25 · 33 · 44 · 54 m/s), 17 m/s 미만은 TD
pub fn strength(ws: Option<f64>) -> String {
    match ws {
        None => "-".into(),
        Some(w) if w < 17.0 => "TD".into(),
        Some(w) => (1 + [25.0, 33.0, 44.0, 54.0].iter().filter(|x| w >= **x).count()).to_string(),
    }
}

fn radius(r: Option<f64>, ed: &str, er: Option<f64>) -> String {
    let Some(r) = r else { return String::new() };
    let mut s = format!("{r:.0}");
    if !ed.is_empty()
        && ed != "-"
        && let Some(e) = er.filter(|x| *x != 0.0)
    {
        s += &format!("[{} 약 {e:.0}]", dir_ko(ed));
    }
    s
}

/// 표 칸 r{k}c{0..11}
pub fn table_values(rows: &[Row], n: usize, g: &mut BTreeMap<String, String>) {
    let nz = |v: Option<f64>| v.filter(|x| *x != 0.0);
    for k in 1..=n {
        let Some(r) = rows.get(k - 1) else {
            for c in 0..12 {
                g.insert(format!("r{k}c{c}"), String::new());
            }
            continue;
        };
        let ws = nz(r.ws);
        let v = [
            format!(
                "{:02}일 {:02}시 {}",
                r.tm.day(),
                r.tm.hour(),
                if r.ft == 0 { "현재" } else { "예상" }
            ),
            strength(r.ws),
            ws.map(|w| format!("{w:.0}")).unwrap_or_else(|| "-".into()),
            ws.map(|w| format!("{:.0}", w * 3.6))
                .unwrap_or_else(|| "-".into()),
            nz(r.ps)
                .map(|w| format!("{w:.0}"))
                .unwrap_or_else(|| "-".into()),
            format!("{:.1}", r.lat),
            format!("{:.1}", r.lon),
            dir_ko(&r.dir),
            nz(r.sp)
                .map(|w| format!("{w:.0}"))
                .unwrap_or_else(|| "-".into()),
            radius(r.r15, &r.ed15, r.er15),
            radius(r.r25, &r.ed25, r.er25),
            if r.ft == 0 {
                "-".into()
            } else {
                nz(r.rad)
                    .map(|w| format!("{w:.0}"))
                    .unwrap_or_else(|| "-".into())
            },
        ];
        for (c, s) in v.into_iter().enumerate() {
            g.insert(format!("r{k}c{c}"), s);
        }
    }
}

/// '8.4.(화) 15시'
pub fn time_text(t: NaiveDateTime) -> String {
    format!("{}.{}.({}) {:02}시", t.month(), t.day(), wd(t), t.hour())
}

/// 발표 시각 글 — 분석 + 1시간(03시 분석 → 04시00분 발표)
pub fn issue_text(r: &Row) -> String {
    let t = r.an + Duration::hours(1);
    format!(
        "{}.{}.({}) {:02}시{:02}분",
        t.month(),
        t.day(),
        wd(t),
        t.hour(),
        t.minute()
    )
}

/// 구역마다 (진입 시각, 지났나) — 지난 분석에서 처음 들어선 때, 아니면 예측 진로를 1시간씩 이어 처음 들어설 때
pub fn entries(an: &[Row], fc: &[Row]) -> Vec<(&'static str, Option<(NaiveDateTime, bool)>)> {
    let inside = |lat: f64, lon: f64, la: f64, lo: f64| lat >= la && lon <= lo;
    ZONES
        .iter()
        .map(|&(name, la, lo)| {
            if let Some(r) = an.iter().find(|r| inside(r.lat, r.lon, la, lo)) {
                return (name, Some((r.an, true)));
            }
            for w in fc.windows(2) {
                let (a, b) = (&w[0], &w[1]);
                let n = 1.max((b.tm - a.tm).num_seconds() / 3600);
                for i in 1..=n {
                    let f = i as f64 / n as f64;
                    if inside(
                        a.lat + (b.lat - a.lat) * f,
                        a.lon + (b.lon - a.lon) * f,
                        la,
                        lo,
                    ) {
                        return (name, Some((a.tm + Duration::hours(i), false)));
                    }
                }
            }
            (name, None)
        })
        .collect()
}

pub fn entry_text(v: Option<(NaiveDateTime, bool)>) -> String {
    match v {
        None => "기상청 예상진로상 진입 없음".into(),
        Some((t, past)) => format!(
            "{} 경{}",
            time_text(t),
            if past { " 진입" } else { " 예상" }
        ),
    }
}

// ── 진로도 ──────────────────────────────────────────────────────────────────
// 바탕도 = 기상청 지도 서버(typgis WMS, EPSG:111111 = '+proj=lcc +lat_1=28 +lat_0=28 +lon_0=128.2 +k_0=1 +datum=WGS84')

pub(crate) const WMS: &str = "https://typgis.kma.go.kr/typhoon/typhoon/wms?SERVICE=WMS&VERSION=1.1.0&REQUEST=GetMap&FORMAT=image%2Fpng&TRANSPARENT=false&LAYERS=typhoon%3Atyphoon_kr&STYLES=&SRS=EPSG%3A111111";

pub(crate) struct Lcc {
    e: f64,
    n: f64,
    ff: f64,
    r0: f64,
}
const A: f64 = 6378137.0;
impl Lcc {
    pub(crate) fn new() -> Self {
        let f: f64 = 1.0 / 298.257223563;
        let e = (2.0 * f - f * f).sqrt();
        let lat0 = 28f64.to_radians();
        let mut s = Lcc {
            e,
            n: lat0.sin(),
            ff: 0.0,
            r0: 0.0,
        };
        s.ff = (lat0.cos() / (1.0 - (e * lat0.sin()).powi(2)).sqrt()) / (s.n * s.t(lat0).powf(s.n));
        s.r0 = A * s.ff * s.t(lat0).powf(s.n);
        s
    }
    fn t(&self, p: f64) -> f64 {
        (std::f64::consts::PI / 4.0 - p / 2.0).tan()
            / ((1.0 - self.e * p.sin()) / (1.0 + self.e * p.sin())).powf(self.e / 2.0)
    }
    /// 위경도(도) → 바탕도 좌표(m)
    pub(crate) fn xy(&self, lon: f64, lat: f64) -> (f64, f64) {
        let r = A * self.ff * self.t(lat.to_radians()).powf(self.n);
        let th = self.n * (lon.to_radians() - 128.2f64.to_radians());
        (r * th.sin(), self.r0 - r * th.cos())
    }
}

/// 파이썬 str(float) 꼴 — 정수면 '.0' 을 붙인다
pub(crate) fn pyf(x: f64) -> String {
    let s = format!("{x}");
    if s.contains('.') || s.contains('e') || s.contains("inf") || s.contains("NaN") {
        s
    } else {
        format!("{s}.0")
    }
}

fn hex(s: &str) -> [u8; 3] {
    let h = s.trim_start_matches('#');
    [0, 2, 4].map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0))
}

pub fn strength_color(k: &str) -> [u8; 3] {
    hex(match k {
        "TD" => "#6B6B6B",
        "1" => "#2E7D32",
        "2" => "#1E3A8A",
        "3" => "#A16207",
        "4" => "#E2711D",
        "5" | "L" => "#C62828",
        _ => "#333333",
    })
}

/// 그림판 — 점 단위 크기를 픽셀로(150dpi)
pub(crate) struct Canvas {
    pub(crate) img: image::RgbImage,
    pub(crate) font: Option<ab_glyph::FontVec>,
}
pub(crate) const PT: f64 = 150.0 / 72.0;

impl Canvas {
    pub(crate) fn blend(&mut self, x: i64, y: i64, c: [u8; 3], a: f64) {
        if x < 0 || y < 0 || x >= self.img.width() as i64 || y >= self.img.height() as i64 {
            return;
        }
        let p = self.img.get_pixel_mut(x as u32, y as u32);
        for k in 0..3 {
            p.0[k] = (p.0[k] as f64 * (1.0 - a) + c[k] as f64 * a).round() as u8;
        }
    }
    pub(crate) fn disc(&mut self, cx: f64, cy: f64, r: f64, c: [u8; 3], a: f64) {
        let r2 = r.max(0.5);
        for y in (cy - r2).floor() as i64..=(cy + r2).ceil() as i64 {
            for x in (cx - r2).floor() as i64..=(cx + r2).ceil() as i64 {
                let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
                let cov = (r2 + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, c, a * cov);
                }
            }
        }
    }
    /// 선(굵기 px) — dash = (그을 길이, 띌 길이)
    pub(crate) fn line(
        &mut self,
        pts: &[(f64, f64)],
        w: f64,
        c: [u8; 3],
        dash: Option<(f64, f64)>,
    ) {
        let mut run = 0.0;
        for s in pts.windows(2) {
            let ((x0, y0), (x1, y1)) = (s[0], s[1]);
            let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
            let steps = (len.ceil() as i64).max(1);
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                let on = dash.is_none_or(|(a, b)| (run + len * f) % (a + b) < a);
                if on {
                    self.disc(x0 + (x1 - x0) * f, y0 + (y1 - y0) * f, w / 2.0, c, 1.0);
                }
            }
            run += len;
        }
    }
    pub(crate) fn polygon(&mut self, pts: &[(f64, f64)], fill: [u8; 3], a: f64) {
        let (ymin, ymax) = pts
            .iter()
            .fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        for y in ymin.floor() as i64..=ymax.ceil() as i64 {
            let yc = y as f64 + 0.5;
            let mut xs = vec![];
            for i in 0..pts.len() {
                let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
                if (p.1 <= yc && q.1 > yc) || (q.1 <= yc && p.1 > yc) {
                    xs.push(p.0 + (yc - p.1) / (q.1 - p.1) * (q.0 - p.0));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            for c in xs.chunks(2) {
                if let [a0, b0] = c {
                    for x in a0.round() as i64..b0.round() as i64 {
                        self.blend(x, y, fill, a);
                    }
                }
            }
        }
    }
    pub(crate) fn rect(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: Option<[u8; 3]>,
        edge: Option<[u8; 3]>,
    ) {
        let (x0, y0, x1, y1) = (
            x.round() as i64,
            y.round() as i64,
            (x + w).round() as i64,
            (y + h).round() as i64,
        );
        for yy in y0..=y1 {
            for xx in x0..=x1 {
                let e = xx == x0 || xx == x1 || yy == y0 || yy == y1;
                if let Some(c) = if e { edge.or(fill) } else { fill } {
                    self.blend(xx, yy, c, 1.0);
                }
            }
        }
    }
    pub(crate) fn text_w(&self, s: &str, px: f64) -> f64 {
        use ab_glyph::{Font, ScaleFont};
        let Some(f) = &self.font else { return 0.0 };
        // draw_text 와 같은 크기 — px 는 em(줄 높이 아님)
        let em = f.units_per_em().unwrap_or(1000.0);
        let sf = f.as_scaled(ab_glyph::PxScale::from(
            px as f32 * f.height_unscaled() / em,
        ));
        s.chars().map(|c| sf.h_advance(sf.glyph_id(c)) as f64).sum()
    }
    /// 글 — ha: 'l' · 'c' · 'r', va: 't' · 'c' · 'b'. 크기는 점(pt)
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text(
        &mut self,
        s: &str,
        x: f64,
        y: f64,
        pt: f64,
        c: [u8; 3],
        ha: char,
        va: char,
    ) -> (f64, f64, f64, f64) {
        let px = pt * PT;
        let w = self.text_w(s, px);
        let cx = match ha {
            'l' => x + w / 2.0,
            'r' => x - w / 2.0,
            _ => x,
        };
        let cy = match va {
            't' => y + px / 2.0,
            'b' => y - px / 2.0,
            _ => y,
        };
        if let Some(f) = &self.font {
            climate::draw_text(&mut self.img, f, px as f32, cx as f32, cy as f32, s, c);
        }
        (cx - w / 2.0, cy - px / 2.0, w, px)
    }
    /// 진로 점 — 강도 숫자가 든 색 동그라미 · TD ⊗ · L
    pub(crate) fn mark(&mut self, x: f64, y: f64, k: &str, ms: f64) {
        let r = ms * PT / 2.0;
        match k {
            "TD" => {
                self.disc(x, y, r, hex("#6B6B6B"), 1.0);
                self.disc(x, y, r - 1.2 * PT, [255, 255, 255], 1.0);
                let d = r * 0.6 * 0.7;
                self.line(
                    &[(x - d, y - d), (x + d, y + d)],
                    1.2 * PT,
                    hex("#6B6B6B"),
                    None,
                );
                self.line(
                    &[(x - d, y + d), (x + d, y - d)],
                    1.2 * PT,
                    hex("#6B6B6B"),
                    None,
                );
            }
            "L" => {
                self.text("L", x, y, ms, hex("#C62828"), 'c', 'c');
            }
            _ => {
                self.disc(x, y, r, [255, 255, 255], 1.0);
                self.disc(x, y, r - 0.8 * PT / 2.0, strength_color(k), 1.0);
                self.text(k, x, y, ms * 0.62, [255, 255, 255], 'c', 'c');
            }
        }
    }
}

/// 진로도 PNG — 지난 진로 · 예상 진로 · 70% 확률반경 · 감시/경계/비상구역 선 · 범례(server/typhoon.진로도와 같은 크기)
pub fn track_map(
    ctx: &mut Ctx,
    ty: &Typhoon,
    an: &[Row],
    fc: &[Row],
    ratio: f64,
) -> Result<Vec<u8>, String> {
    let p = Lcc::new();
    let mut pts: Vec<(f64, f64)> = an.iter().chain(fc).map(|r| (r.lon, r.lat)).collect();
    pts.extend([(126.0, 38.5), (131.0, 34.0)]);
    let lo0 = pts.iter().map(|x| x.0).fold(f64::MAX, f64::min) - 4.0;
    let lo1 = pts.iter().map(|x| x.0).fold(f64::MIN, f64::max) + 4.0;
    let la0 = pts.iter().map(|x| x.1).fold(f64::MAX, f64::min) - 3.0;
    let la1 = pts.iter().map(|x| x.1).fold(f64::MIN, f64::max) + 3.0;
    let corners: Vec<(f64, f64)> = [lo0, (lo0 + lo1) / 2.0, lo1]
        .iter()
        .flat_map(|lo| [la0, la1].map(|la| p.xy(*lo, la)))
        .collect();
    let (mut x0, mut x1) = (
        corners.iter().map(|c| c.0).fold(f64::MAX, f64::min),
        corners.iter().map(|c| c.0).fold(f64::MIN, f64::max),
    );
    let (mut y0, mut y1) = (
        corners.iter().map(|c| c.1).fold(f64::MAX, f64::min),
        corners.iter().map(|c| c.1).fold(f64::MIN, f64::max),
    );
    if (x1 - x0) / (y1 - y0) < ratio {
        let d = ((y1 - y0) * ratio - (x1 - x0)) / 2.0;
        (x0, x1) = (x0 - d, x1 + d);
    } else {
        let d = ((x1 - x0) / ratio - (y1 - y0)) / 2.0;
        (y0, y1) = (y0 - d, y1 + d);
    }
    let (w, h) = (1260u32, (8.4 / ratio * 150.0) as u32); // matplotlib Agg = int(figsize × dpi)
    let mut cv = Canvas {
        img: image::RgbImage::from_pixel(w, h, image::Rgb(hex("#EAF4FB"))),
        font: climate::hangul_font(),
    };
    let bw = 1400u32;
    let bh = jaenan_core::short::py_round(bw as f64 * (y1 - y0) / (x1 - x0));
    let url = format!(
        "{WMS}&WIDTH={bw}&HEIGHT={bh}&BBOX={},{},{},{}",
        pyf(x0),
        pyf(y0),
        pyf(x1),
        pyf(y1)
    );
    if let Ok(b) = ctx.fetch.get(&url)
        && let Ok(im) = image::load_from_memory(&b)
    {
        cv.img =
            image::imageops::resize(&im.to_rgb8(), w, h, image::imageops::FilterType::Triangle);
    }
    let to = |lon: f64, lat: f64| {
        let (x, y) = p.xy(lon, lat);
        (
            (x - x0) / (x1 - x0) * w as f64,
            (y1 - y) / (y1 - y0) * h as f64,
        )
    };
    let to_m = |x: f64, y: f64| {
        (
            (x - x0) / (x1 - x0) * w as f64,
            (y1 - y) / (y1 - y0) * h as f64,
        )
    };
    let gray = hex("#666666");
    for la in (0..70).step_by(10) {
        let (x, y) = p.xy(lo1 - 1.0, la as f64);
        if y0 < y && y < y1 {
            let (px, py) = to_m(x.min(x1 - 1.0), y);
            cv.text(&format!("{la}°N"), px, py, 7.0, gray, 'r', 'b');
        }
    }
    for lo in (100..190).step_by(10) {
        let (x, y) = p.xy(lo as f64, la0 + 0.5);
        if x0 < x && x < x1 {
            let (px, py) = to_m(x, y.max(y0));
            cv.text(&format!("{lo}°E"), px, py, 7.0, gray, 'c', 'b');
        }
    }
    for (&(name, la, lo), c) in ZONES.iter().zip(["#1F4FD8", "#F07F17", "#D8261F"]) {
        let c = hex(c);
        let v: Vec<(f64, f64)> = (0..=((75.0 - la) * 2.0) as i64)
            .map(|i| to(lo, la + i as f64 * 0.5))
            .collect();
        cv.line(&v, 2.2 * PT, c, None);
        let hz: Vec<(f64, f64)> = (0..=((lo - 90.0) * 2.0) as i64)
            .map(|i| to(lo - i as f64 * 0.5, la))
            .collect();
        cv.line(&hz, 2.2 * PT, c, None);
        let (px, py) = to(lo - 0.3, la + 0.5);
        let label = format!("{name}구역");
        let tw = cv.text_w(&label, 8.0 * PT);
        let pad = 0.15 * 8.0 * PT;
        cv.rect(
            px - tw - pad,
            py - 8.0 * PT - pad,
            tw + 2.0 * pad,
            8.0 * PT + 2.0 * pad,
            Some(c),
            None,
        );
        cv.text(&label, px, py, 8.0, [255, 255, 255], 'r', 'b');
    }
    if !an.is_empty() {
        let v: Vec<(f64, f64)> = an.iter().map(|r| to(r.lon, r.lat)).collect();
        cv.line(&v, 0.8 * PT, hex("#333333"), None);
        for r in an {
            let (x, y) = to(r.lon, r.lat);
            cv.disc(x, y, 3.0 * PT / 2.0 + 0.3, [255, 255, 255], 1.0);
            cv.disc(x, y, 3.0 * PT / 2.0, strength_color(&strength(r.ws)), 1.0);
        }
    }
    if !fc.is_empty() {
        for r in &fc[1..] {
            if let Some(rad) = r.rad.filter(|x| *x != 0.0) {
                let dl = rad / 111.0;
                let poly: Vec<(f64, f64)> = (0..48)
                    .map(|i| i as f64 * std::f64::consts::PI / 24.0)
                    .map(|a| {
                        to(
                            r.lon + dl / r.lat.to_radians().cos() * a.cos(),
                            r.lat + dl * a.sin(),
                        )
                    })
                    .collect();
                cv.polygon(&poly, hex("#F4A6B8"), 0.45);
                let mut ring = poly.clone();
                ring.push(poly[0]);
                cv.line(&ring, 0.6 * PT, hex("#E0607E"), None);
            }
        }
        let v: Vec<(f64, f64)> = fc.iter().map(|r| to(r.lon, r.lat)).collect();
        cv.line(
            &v,
            1.4 * PT,
            hex("#D8261F"),
            Some((3.7 * 1.4 * PT, 1.6 * 1.4 * PT)),
        );
        for r in fc {
            let (x, y) = to(r.lon, r.lat);
            cv.mark(x, y, &strength(r.ws), 9.0);
            if let Some(ws) = r.ws.filter(|x| *x != 0.0) {
                let s = format!(
                    "{}.{}. {:02}시 강도{} {ws:.0}m/s",
                    r.tm.month(),
                    r.tm.day(),
                    r.tm.hour(),
                    strength(r.ws)
                );
                let (tx, ty) = (x + 7.0 * PT, y + 3.0 * PT);
                let tw = cv.text_w(&s, 6.5 * PT);
                for yy in (ty - 6.5 * PT * 0.8) as i64..=(ty + 6.5 * PT * 0.3) as i64 {
                    for xx in (tx - 1.0) as i64..=(tx + tw + 1.0) as i64 {
                        cv.blend(xx, yy, [255, 255, 255], 0.75);
                    }
                }
                cv.text(&s, tx, ty, 6.5, hex("#222222"), 'l', 'b');
            }
        }
    }
    // 범례(오른쪽 위)
    let items = [
        ("TD", "열대저압부(TD, 17m/s 미만)"),
        ("1", "태풍(강도 1, 17~24m/s)"),
        ("2", "태풍(강도 2, 25~32m/s)"),
        ("3", "태풍(강도 3, 33~43m/s)"),
        ("4", "태풍(강도 4, 44~53m/s)"),
        ("5", "태풍(강도 5, 54m/s 이상)"),
        ("70", "태풍위치 70% 확률반경"),
        ("구역", "감시 · 경계 · 비상구역 선"),
    ];
    let (fw, fh) = (w as f64, h as f64);
    let (lx0, ly0, dy) = (0.775, 0.985, 0.032);
    let n = items.len() as f64;
    cv.rect(
        (lx0 - 0.008) * fw,
        (1.0 - (ly0 + 0.008)) * fh,
        0.225 * fw,
        (dy * n + 0.02) * fh,
        Some([255, 255, 255]),
        Some(hex("#999999")),
    );
    for (i, (k, s)) in items.iter().enumerate() {
        let y = (1.0 - (ly0 - dy * (i as f64 + 0.5))) * fh;
        let x = (lx0 + 0.012) * fw;
        match *k {
            "70" => {
                cv.disc(x, y, 8.0 * PT / 2.0, hex("#E0607E"), 1.0);
                cv.disc(x, y, 8.0 * PT / 2.0 - 1.0, hex("#F4A6B8"), 1.0);
            }
            "구역" => cv.line(
                &[((lx0 + 0.002) * fw, y), ((lx0 + 0.022) * fw, y)],
                2.0 * PT,
                hex("#1F4FD8"),
                None,
            ),
            _ => cv.mark(x, y, k, 8.0),
        }
        cv.text(s, (lx0 + 0.03) * fw, y, 7.0, [0, 0, 0], 'l', 'c');
    }
    let t = fc
        .first()
        .map(|r| r.an)
        .or(an.last().map(|r| r.an))
        .unwrap_or(ctx.now);
    let title = format!(
        "제{}호 태풍 '{}' — {} 분석 · 기상청 자료",
        ty.typ,
        ty.name,
        time_text(t)
    );
    let tw = cv.text_w(&title, 9.0 * PT);
    let pad = 0.3 * 9.0 * PT;
    cv.rect(
        0.01 * fw,
        0.01 * fh,
        tw + 2.0 * pad,
        9.0 * PT + 2.0 * pad,
        Some([255, 255, 255]),
        Some(hex("#999999")),
    );
    cv.text(
        &title,
        0.01 * fw + pad,
        0.01 * fh + pad,
        9.0,
        [0, 0, 0],
        'l',
        't',
    );
    let mut out = vec![];
    cv.img
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

// ── 보고서 ────────────────────────────────────────────────────────────────────

pub struct TyphoonArgs {
    pub title: Option<String>,
    /// 태풍 번호 — 비우면 진행 중인 것 가운데 마지막
    pub typ: Option<u32>,
    /// 진행 여부를 보지 않고 typ 그대로(기준 시험 · 지난 태풍 재현)
    pub any_state: bool,
}

struct Common {
    t: NaiveDateTime,
    ty: Typhoon,
    an: Vec<Row>,
    fc: Vec<Row>,
    g: BTreeMap<String, String>,
    pics: Vec<Pic>,
    /// 못 받은 것을 적을 칸 — 빨간 글
    rich: Vec<(String, Vec<Run>)>,
}

/// 예상경로 · 회의 공통(_공통) — 머리 글 · 표 · 진로도(지금 · 하루 앞)
fn common(
    ctx: &mut Ctx,
    a: &TyphoonArgs,
    rows: usize,
    height: f64,
    ratio: f64,
) -> Result<Common, String> {
    let t = climate::base_time(ctx);
    let ty = pick(ctx, t, a.typ, a.any_state)?;
    let (an, fc, before) = data(ctx, &ty, t)?;
    let mut rich = vec![];
    if before.is_none() {
        jaenan_core::temps::push_note(
            "예상진로 비교 — 하루 앞 발표를 받지 못함, 직접 확인해 주세요".into(),
        );
        let s = "하루 앞 발표 받지 못함"; // 머리 칸 한 줄에 드는 길이
        rich.push(("비교시각1".into(), crate::table::red(s)));
    }
    let before = before.unwrap_or_default();
    if fc.is_empty() {
        return Err(format!("제{}호 태풍 발표 자료가 없다", ty.typ));
    }
    let (n, nm) = (ty.typ, ty.name.clone());
    let mut g = BTreeMap::new();
    g.insert(
        "기준".into(),
        format!(
            "{}. {}. {}.({}) {}",
            t.year(),
            t.month(),
            t.day(),
            wd(t),
            t.format("%H:%M")
        ),
    );
    g.insert(
        "경로머리".into(),
        format!(
            "제{n}호 태풍‘{nm}’예상경로 [{} 기상청 발표]",
            issue_text(&fc[0]).replace('시', ":").replace('분', "")
        ),
    );
    g.insert(
        "이름설명".into(),
        if ty.rem.is_empty() {
            format!("※ 제{n}호 태풍 ‘{nm}’({})", ty.en)
        } else {
            format!("※ {}", ty.rem)
        },
    );
    g.insert("비교제목".into(), format!("(제{n}호 태풍 '{nm}')"));
    g.insert("비교시각2".into(), issue_text(&fc[0]));
    g.insert(
        "비교시각1".into(),
        before.first().map(issue_text).unwrap_or_default(),
    );
    table_values(&fc, rows, &mut g);
    let now_map = track_map(ctx, &ty, &an, &fc, ratio)?;
    let mut pics = vec![
        Pic {
            field: "진로도".into(),
            png: now_map.clone(),
            fit: PicFit::Width(Some(height)),
        },
        Pic {
            field: "한국2".into(),
            png: now_map,
            fit: PicFit::Width(Some(70.0)),
        },
    ];
    if let Some(b0) = before.first() {
        let past: Vec<Row> = an.iter().filter(|r| r.an <= b0.an).cloned().collect();
        pics.push(Pic {
            field: "한국1".into(),
            png: track_map(ctx, &ty, &past, &before, 1.4)?,
            fit: PicFit::Width(Some(70.0)),
        });
    }
    Ok(Common {
        t,
        ty,
        an,
        fc,
        g,
        pics,
        rich,
    })
}

pub fn route_title(ty: &Typhoon) -> String {
    format!("제{}호 태풍 ‘{}’ 예상경로 보고", ty.typ, ty.name)
}
pub fn meeting_title(ty: &Typhoon) -> String {
    format!("제{}호 태풍 ‘{}’ 대비 상황판단회의", ty.typ, ty.name)
}

/// 태풍 예상경로보고 — 태풍 표(현재 + 예측 5줄) · 진로도(구역 선) · 이름 뜻 · 예상진로 비교(기상청 하루 앞 · 지금)
pub fn route(ctx: &mut Ctx, env: &Env, a: &TyphoonArgs, out: &Path) -> Result<(), String> {
    let mut c = common(ctx, a, 6, 110.0, 1.49)?;
    c.g.insert(
        "제목".into(),
        a.title.clone().unwrap_or_else(|| route_title(&c.ty)),
    );
    climate::fill(
        env,
        "template/서버/풍수해/04_태풍예상경로보고.template",
        c.g,
        c.pics,
        c.rich,
        out,
    )
}

/// 태풍 대비 상황판단회의 — 기상상황(통보문) · 태풍 표(현재 + 예측 7줄) · 진로도 · 구역 진입 시각 · 현재/향후 글 · 비교
pub fn meeting(ctx: &mut Ctx, env: &Env, a: &TyphoonArgs, out: &Path) -> Result<(), String> {
    let c = common(ctx, a, 8, 100.0, 1.63)?; // 서식 진로도 칸 168×103mm
    let Common {
        t,
        ty,
        an,
        fc,
        mut g,
        pics,
        mut rich,
    } = c;
    let (n, nm) = (ty.typ, ty.name.clone());
    g.insert(
        "제목".into(),
        a.title.clone().unwrap_or_else(|| meeting_title(&ty)),
    );
    let (sum, days, precip, _) = climate::outlook_parts(ctx, t.date());
    let lost = sum.is_empty() && days.is_empty(); // 통보문을 못 받음
    let head = regex::Regex::new(r"^(\S+), (\d+일)$").unwrap();
    let mut drops = vec![];
    for i in 1..=3usize {
        if let Some((h, b)) = days.get(i - 1) {
            let h = head.replace(h, "$1($2)").to_string();
            let mut runs = vec![];
            if !h.is_empty() {
                runs.push(Run {
                    text: format!("{h} : "),
                    bold: Some(true),
                    ..Default::default()
                });
            }
            runs.push(Run {
                text: b.clone(),
                bold: Some(false),
                ..Default::default()
            });
            rich.push((format!("전망{i}"), runs));
        } else if lost && i == 1 {
            rich.push(("전망1".into(), crate::table::red(jaenan_core::notice::LOST)));
        } else {
            drops.push((format!("전망{i}"), 0, false));
        }
    }
    let precip = precip.replacen("예상강수량", "예상강우량", 1);
    if lost {
        rich.push(("예상강수량".into(), crate::table::red(precip.clone())));
    }
    g.insert("예상강수량".into(), precip);
    let ent = entries(&an, &fc);
    for (k, v) in &ent {
        g.insert(format!("{k}진입"), entry_text(*v));
    }
    g.insert(
        "영향여부".into(),
        if ty.now {
            "기상청 정보 없음(유동적임)".into()
        } else {
            "종료된 태풍".into()
        },
    );
    g.insert(
        "회의일시".into(),
        format!(
            "'{}. {}. {}.({}) {}",
            t.year() % 100,
            t.month(),
            t.day(),
            wd(t),
            t.format("%H:%M")
        ),
    );
    let r0 = &fc[0];
    g.insert(
        "현재글".into(),
        format!(
            "기상청 태풍 통보문({} 발표)에 따르면, 제{n}호 태풍‘{nm}’는 현재 {}에서 {}진중임",
            issue_text(r0).replace('시', ":").replace('분', ""),
            r0.loc,
            dir_ko(&r0.dir)
        ),
    );
    let mut fut: Vec<String> = ent
        .iter()
        .filter_map(|(k, v)| {
            v.map(|(tt, past)| {
                format!(
                    "{} 경 {k}구역에 진입{}",
                    time_text(tt),
                    if past {
                        "함"
                    } else {
                        "할 것으로 예상됨"
                    }
                )
            })
        })
        .collect();
    let last = fc.last().unwrap();
    fut.push(format!(
        "{} 경 {}에 이를 것으로 예상됨",
        time_text(last.tm),
        last.loc
    ));
    g.insert("향후글".into(), fut.join(", "));
    let name_line = g.get("이름설명").cloned().unwrap_or_default();
    climate::fill_with(
        env,
        "template/서버/풍수해/05_태풍상황판단회의.template",
        g,
        pics,
        rich,
        drops,
        |doc, _| {
            // 이름 뜻 줄은 누름틀을 못 심어(rhwp '원시 슬롯' 오류) 견본 글을 그대로 바꾼다
            let _ = doc.replace_all(
                "※ 제30호 태풍 참피(CHAMPI)는 라오스에서 제출한 이름으로 꽃의 한 종류임.",
                &name_line,
            );
        },
        out,
    )
}
