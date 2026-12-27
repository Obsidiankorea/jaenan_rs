//! 특보 지도 모자이크 — 서버판 `server/jobs.특보지도` → `main.run_alert_image_task`(+ `_alert_region_lines` · `_prelim_lines` · `_gn_*`).
//!
//! - 특보 종류마다 nph-wrn7 경남 지도(400px, 풍랑은 전국 뷰) → 2x2 · 가로 나열 모자이크, 칸 위 제목 · 칸 아래 경남 지역 목록(스타일 조각)
//! - 지역 목록: 발효 중(검정, `<N개시군>` 집계는 이것만) · 발효 예정(파란 `*발효예정` + 연한 파랑) · 세부구역 윗첨자 · 축약('전 시군 (제외 : …)')
//! - 예비특보는 nph-wrn7 에 없다 — 날씨누리 예비특보 지도 타일(지금 것만) 또는 맨 아래 파란 목록
//! - 글꼴: PIL truetype(크기 = em 픽셀)과 같게 em 기준으로 잰다. 윈도 맑은 고딕 · 맥 Apple SD 고딕 · 리눅스 나눔고딕

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use chrono::{Duration, NaiveDateTime};
use image::{Rgb, RgbImage};
use jaenan_core::{Ctx, SIGUN, alerts, kma, natural};
use std::collections::{BTreeMap, BTreeSet};

/// 특보 종류 코드 → 이름(main.ALERT_CODE_NAME)
pub const CODE_NAME: [(&str, &str); 13] = [
    ("W", "강풍"),
    ("R", "호우"),
    ("C", "한파"),
    ("D", "건조"),
    ("O", "해일"),
    ("N", "지진해일"),
    ("V", "풍랑"),
    ("T", "태풍"),
    ("S", "대설"),
    ("Y", "황사"),
    ("H", "폭염"),
    ("F", "안개"),
    ("K", "열대야"),
];
pub fn code_name(c: &str) -> String {
    CODE_NAME
        .iter()
        .find(|x| x.0 == c)
        .map(|x| x.1.to_string())
        .unwrap_or_else(|| c.to_string())
}

const SEA: [&str; 5] = ["바다", "해상", "연안", "근해", "먼바다"];
/// 세분화 시군(wrg.SUBZONES)
const SUBZONES: [(&str, &[&str]); 5] = [
    ("합천", &["합천서북부", "합천중부", "합천남부"]),
    ("산청", &["산청북부", "산청서남부", "산청동남부"]),
    ("함양", &["함양중부", "함양서북부"]),
    ("거창", &["거창북부", "거창남부"]),
    ("하동", &["하동북부", "하동남부"]),
];

/// 옵션 — 서버판 특보이미지 기본값 + 전역 특보 설정(alert_valid_only · alert_soon_hours · alert_show_places)
#[derive(Clone, Debug)]
pub struct AlertImgArgs {
    /// 특보 종류 코드(W · R …) — 비우면 전부
    pub wrn: Vec<String>,
    /// 기준시각 유효 특보만 → 지도 발효기준(tmef=0), 끄면 발표기준(1)
    pub valid_only: bool,
    /// '곧 발효' 시간(이 시간 안에 발효하는 것은 발효 중으로)
    pub soon_hours: i64,
    /// 'N개시군 M개소' 의 개소
    pub show_places: bool,
    pub show_pending: bool,
    pub compact: bool,
    pub compact_threshold: usize,
    /// 발효 중인 특보 종류만 그린다(없으면 파일 없음)
    pub only_active: bool,
    /// 날씨누리 예비특보 지도 타일(지금 그릴 때만)
    pub prelim: bool,
    /// 지난 시각 재현(그 시각 특보로). None = 지금
    pub base: Option<NaiveDateTime>,
}
impl Default for AlertImgArgs {
    fn default() -> Self {
        Self {
            wrn: "W,R,C,D,O,N,V,T,S,Y,H,F,K"
                .split(',')
                .map(String::from)
                .collect(),
            valid_only: true,
            soon_hours: 0,
            show_places: true,
            show_pending: true,
            compact: false,
            compact_threshold: 5,
            only_active: true,
            prelim: true,
            base: None,
        }
    }
}

// ── 특보 모으기(wrg.get_weather_alerts) ───────────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct Meta {
    pub tm_fc: String,
    pub tm_ef: String,
    pub cmd: String,
}
#[derive(Clone, Debug, Default)]
pub struct Alert {
    pub regions: BTreeSet<String>,
    pub detail: BTreeSet<String>,
    pub meta: BTreeMap<String, Meta>,
}
/// {특보키('호우경보' · '호우주의' · '호우예비'): 자료} — 나온 차례
pub type Alerts = Vec<(String, Alert)>;

/// 경남 특보 — 상향 예고로 사라진 행 되살리기 포함. 조회 실패면 None
pub fn gather(ctx: &mut Ctx, tm: &str) -> Option<Alerts> {
    let url = |t: &str| {
        format!(
            "{}/typ01/url/wrn_now_data.php?fe=f&tm={t}&disp=0&help=0&authKey=",
            natural::API
        )
    };
    let text = kma::get_text(ctx.fetch, &url(tm))?;
    let mut lines = alerts::data_lines(&text);
    let base = if tm.is_empty() {
        ctx.now.format("%Y%m%d%H%M").to_string()
    } else {
        tm.to_string()
    };
    for (before, keys) in alerts::pending(&lines, &base) {
        if let Some(t) = kma::get_text(ctx.fetch, &url(&before)) {
            lines.extend(alerts::restore(&alerts::data_lines(&t), &keys, &base));
        }
    }
    let mut out: Alerts = vec![];
    for l in lines {
        let v: Vec<String> = l
            .trim_end_matches('=')
            .split(',')
            .map(|x| x.trim().to_string())
            .collect();
        if v.len() < 10 || !alerts::is_gn(&v[1], &v[3]) {
            continue;
        }
        let key = format!("{}{}", v[6], v[7]);
        let i = match out.iter().position(|x| x.0 == key) {
            Some(i) => i,
            None => {
                out.push((key, Alert::default()));
                out.len() - 1
            }
        };
        let det = natural::detail_name(&v[1], &v[3]);
        let a = &mut out[i].1;
        a.regions.insert(alerts::sigun_of(&v[1], &v[3]));
        a.detail.insert(det.clone());
        a.meta.insert(
            det,
            Meta {
                tm_fc: v[4].clone(),
                tm_ef: v[5].clone(),
                cmd: v[8].clone(),
            },
        );
    }
    Some(out)
}

// ── 특보 이름 · 시각 글(wrg) ───────────────────────────────────────────────

const LVL_SUFFIXES: [&str; 6] = ["중대경보", "주의보", "경보", "중대", "주의", "경"];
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
/// '폭염중대경보' → ('폭염', '중대경보') · '호우주의' → ('호우', '주의보')
pub fn parse_type(a: &str) -> (String, String) {
    for suf in LVL_SUFFIXES {
        if let Some(b) = a.strip_suffix(suf) {
            return (b.to_string(), canon_level(suf));
        }
    }
    (a.to_string(), String::new())
}
fn level_rank(a: &str) -> u8 {
    match parse_type(a).1.as_str() {
        "중대경보" => 0,
        "경보" => 1,
        "주의보" => 2,
        _ => 3,
    }
}
fn prelim_period(raw: &str) -> Option<&'static str> {
    Some(match raw.get(8..12)? {
        "0259" => "새벽(00~03시)",
        "0559" => "새벽(03~06시)",
        "0859" => "아침(06~09시)",
        "1159" => "오전(09~12시)",
        "1459" => "낮(12~15시)",
        "1759" => "늦은 오후(15~18시)",
        "2059" => "저녁(18~21시)",
        "2359" => "밤(21~24시)",
        "1158" => "오전(06~12시)",
        "1758" | "1458" => "오후(12~18시)",
        "0558" => "새벽(00~06시)",
        "2358" => "밤(18~24시)",
        _ => return None,
    })
}
/// '202602091400' → '2/9 14시' · 분이 있으면 '2/9 21:20' · 예비 시간대 코드는 '8/6 새벽(00~06시)'(wrg._format_alert_time)
pub fn fmt_time(raw: &str) -> String {
    let raw = raw.trim();
    if raw.chars().count() < 10 {
        return String::new();
    }
    let n = |a: usize, b: usize| raw.get(a..b).and_then(|x| x.parse::<u32>().ok());
    let (Some(m), Some(d)) = (n(4, 6), n(6, 8)) else {
        return String::new();
    };
    if let Some(p) = prelim_period(raw) {
        return format!("{m}/{d} {p}");
    }
    let Some(h) = n(8, 10) else {
        return String::new();
    };
    let mi = if raw.len() >= 12 {
        n(10, 12).unwrap_or(0)
    } else {
        0
    };
    if mi == 0 {
        format!("{m}/{d} {h}시")
    } else {
        format!("{m}/{d} {h}:{mi:02}")
    }
}
fn count_label(n_sigun: usize, n: usize, sea: bool, show_places: bool) -> String {
    if sea || n_sigun == 0 {
        format!("{n}개소")
    } else if n_sigun == n || !show_places {
        format!("{n_sigun}개시군")
    } else {
        format!("{n_sigun}개시군 {n}개소")
    }
}

fn is_sea(r: &str) -> bool {
    SEA.iter().any(|k| r.contains(k))
}
/// 구역명 → 시군(해상이면 None)(_gn_sigun_of)
fn sigun_of(r: &str) -> Option<&'static str> {
    if is_sea(r) {
        return None;
    }
    SIGUN.iter().copied().find(|c| r == *c || r.starts_with(c))
}
/// 관제순(육상 먼저, 해상 뒤)(_gn_sort_key)
fn sort_key(r: &str) -> (u8, usize, String) {
    if is_sea(r) {
        return (2, 999, r.to_string());
    }
    match SIGUN.iter().position(|c| r == *c || r.starts_with(c)) {
        Some(i) => (0, i, r.to_string()),
        None => (1, 999, r.to_string()),
    }
}
/// 경남 육상 특보구역 전체(세분화 반영 25곳)
fn land_universe() -> Vec<String> {
    let mut u = vec![];
    for c in SIGUN {
        match SUBZONES.iter().find(|x| x.0 == c) {
            Some((_, subs)) => u.extend(subs.iter().map(|s| s.to_string())),
            None => u.push(c.to_string()),
        }
    }
    u
}

// ── 스타일 조각 ────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Label,
    Time,
    Count,
    Region,
    Sup,
    Plain,
    PendMark,
    Pending,
    SupPending,
    PreHead,
    PreLabel,
    PreTime,
    PreCount,
    PreRegion,
    PreSup,
    /// 받지 못한 것(빨강)
    Miss,
}
pub type Line = Vec<(String, Style)>;

/// 같은 시군의 세부지역을 시군명 한 번 + 윗첨자로(_gn_grouped_runs)
fn grouped_runs(regs: &[String], base: Style, sup: Style, sep: Style) -> Line {
    let mut sorted: Vec<&String> = regs.iter().collect();
    sorted.sort_by_key(|r| sort_key(r));
    let mut order: Vec<String> = vec![];
    let mut buckets: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for r in sorted {
        let sg = sigun_of(r);
        let key = sg.map(String::from).unwrap_or_else(|| r.clone());
        let sub = sg.map(|s| r[s.len()..].to_string()).unwrap_or_default();
        if !buckets.contains_key(&key) {
            buckets.insert(key.clone(), vec![]);
            order.push(key.clone());
        }
        if !sub.is_empty() {
            buckets.get_mut(&key).unwrap().push(sub);
        }
    }
    let mut out = vec![];
    for (i, k) in order.iter().enumerate() {
        if i > 0 {
            out.push((", ".into(), sep));
        }
        out.push((k.clone(), base));
        let f = alerts::fold_subs_for_pub(k, &buckets[k]);
        if !f.is_empty() {
            out.push((f, sup));
        }
    }
    out
}

fn head_of(regs: &[String], show_places: bool) -> String {
    let siguns: BTreeSet<&str> = regs.iter().filter_map(|r| sigun_of(r)).collect();
    let sea = regs.iter().all(|r| sigun_of(r).is_none());
    count_label(siguns.len(), regs.len(), sea, show_places)
}

/// 그 종류의 경남 지역 목록 줄들(_alert_region_lines)
pub fn region_lines(code: &str, al: &Alerts, a: &AlertImgArgs, base_tm: &str) -> Vec<Line> {
    let name = code_name(code);
    let cutoff = NaiveDateTime::parse_from_str(base_tm, "%Y%m%d%H%M")
        .map(|t| {
            (t + Duration::hours(a.soon_hours))
                .format("%Y%m%d%H%M")
                .to_string()
        })
        .unwrap_or_else(|_| base_tm.to_string());
    let active_at = |ef: &str| {
        let ef: String = ef.trim().chars().take(12).collect();
        ef.is_empty() || !ef.chars().all(|c| c.is_ascii_digit()) || ef <= cutoff
    };
    let universe = land_universe();
    let grouped = |regs: &[String], base: Style| {
        if base == Style::Pending {
            grouped_runs(regs, base, Style::SupPending, Style::Pending)
        } else {
            grouped_runs(regs, base, Style::Sup, Style::Plain)
        }
    };
    let time_text = |fc: &str, ef: &str| {
        let mut bits = vec![];
        let (x, y) = (fmt_time(fc), fmt_time(ef));
        if !x.is_empty() {
            bits.push(format!("발표 {x}"));
        }
        if !y.is_empty() {
            bits.push(format!("발효 {y}"));
        }
        if bits.is_empty() {
            String::new()
        } else {
            format!("({})", bits.join(" / "))
        }
    };
    let mut keys: Vec<&(String, Alert)> = al.iter().collect();
    keys.sort_by_key(|x| level_rank(&x.0)); // 안정 정렬 — 같은 순위는 나온 차례
    let mut lines: Vec<Line> = vec![];
    for (atype, data) in keys {
        let (base, level) = parse_type(atype);
        if base != name {
            continue;
        }
        let detail: Vec<String> = if data.detail.is_empty() {
            data.regions.iter().cloned().collect()
        } else {
            data.detail.iter().cloned().collect()
        };
        let level = if level.is_empty() {
            "주의보".to_string()
        } else {
            level
        };
        let meta = |r: &str| data.meta.get(r).cloned().unwrap_or_default();
        let (mut active, mut pending): (Vec<String>, Vec<String>) = (vec![], vec![]);
        for r in &detail {
            if active_at(&meta(r).tm_ef) {
                active.push(r.clone())
            } else {
                pending.push(r.clone())
            }
        }
        if !a.show_pending {
            pending.clear();
        }
        let sea = !active.is_empty() && active.iter().all(|r| sigun_of(r).is_none());
        let mut sorted = active.clone();
        sorted.sort_by_key(|r| sort_key(r));
        let pending_lines = || -> Vec<Line> {
            let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for r in &pending {
                by.entry(meta(r).tm_ef).or_default().push(r.clone());
            }
            by.into_iter()
                .map(|(ef, rs)| {
                    let t = fmt_time(&ef);
                    let mut runs: Line = vec![("*발효예정".into(), Style::PendMark)];
                    if t.is_empty() {
                        runs.push((" ".into(), Style::Pending))
                    } else {
                        runs.push((format!(" {t}~ "), Style::PendMark))
                    }
                    runs.extend(grouped(&rs, Style::Pending));
                    runs
                })
                .collect()
        };
        if a.compact && !sea && !active.is_empty() {
            let excluded: Vec<String> = universe
                .iter()
                .filter(|u| !active.contains(u))
                .cloned()
                .collect();
            if excluded.len() <= a.compact_threshold {
                lines.push(vec![(format!("[{level}]"), Style::Label)]);
                let mut runs: Line = vec![
                    (
                        format!("<{}>", head_of(&active, a.show_places)),
                        Style::Count,
                    ),
                    (" ".into(), Style::Plain),
                    ("전 시군".into(), Style::Plain),
                ];
                if !excluded.is_empty() {
                    runs.push((" (제외 : ".into(), Style::Plain));
                    runs.extend(grouped(&excluded, Style::Region));
                    runs.push((")".into(), Style::Plain));
                }
                lines.push(runs);
                lines.extend(pending_lines());
                continue;
            }
        }
        let src: Vec<String> = if !sorted.is_empty() {
            sorted.clone()
        } else {
            let mut p = pending.clone();
            p.sort_by_key(|r| sort_key(r));
            p
        };
        // 시각 — 발표시각이 가장 늦은 구역(같으면 앞 것)
        let m = src
            .iter()
            .map(|r| meta(r))
            .fold(None::<Meta>, |best, x| match best {
                Some(b) if x.tm_fc <= b.tm_fc => Some(b),
                _ => Some(x),
            });
        let m = m.unwrap_or_default();
        lines.push(vec![
            (format!("[{level}]"), Style::Label),
            (" ".into(), Style::Plain),
            (time_text(&m.tm_fc, &m.tm_ef), Style::Time),
        ]);
        if !sorted.is_empty() {
            let mut runs: Line = vec![
                (
                    format!("<{}>", head_of(&sorted, a.show_places)),
                    Style::Count,
                ),
                (" ".into(), Style::Plain),
            ];
            runs.extend(grouped(&sorted, Style::Region));
            lines.push(runs);
        } else {
            lines.push(vec![("(발효 중 없음)".into(), Style::Plain)]);
        }
        lines.extend(pending_lines());
    }
    if lines.is_empty() {
        lines.push(vec![("(경남 발효 특보 없음)".into(), Style::Plain)]);
    }
    lines
}

/// 예비특보 줄들(_prelim_lines). header=false 면 '■ 예비특보' 머리줄 없이
pub fn prelim_lines(al: &Alerts, header: bool, show_places: bool) -> Vec<Line> {
    let mut pre: Vec<&(String, Alert)> = al.iter().filter(|x| x.0.ends_with("예비")).collect();
    if pre.is_empty() {
        return vec![];
    }
    pre.sort_by_key(|x| sort_key(&x.0));
    let mut lines: Vec<Line> = if header {
        vec![vec![("■ 예비특보".into(), Style::PreHead)]]
    } else {
        vec![]
    };
    for (atype, data) in pre {
        let regs: Vec<String> = if data.detail.is_empty() {
            data.regions.iter().cloned().collect()
        } else {
            data.detail.iter().cloned().collect()
        };
        if regs.is_empty() {
            continue;
        }
        let mut by: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        for r in regs {
            let m = data.meta.get(&r).cloned().unwrap_or_default();
            by.entry((m.tm_fc, m.tm_ef)).or_default().push(r);
        }
        let name = format!("{} 예비특보", atype.trim_end_matches("예비"));
        for ((fc, ef), rs) in by {
            let mut runs: Line = vec![(format!("{name} "), Style::PreLabel)];
            let mut bits = vec![];
            let f = fmt_time(&fc);
            if !f.is_empty() {
                bits.push(format!("발표 {f}"));
            }
            match prelim_period(&ef) {
                Some(b) => bits.push(format!("예상 {b}")),
                None => {
                    let e = fmt_time(&ef);
                    if !e.is_empty() {
                        bits.push(format!("예상 {e}"));
                    }
                }
            }
            if !bits.is_empty() {
                runs.push((format!("({}) ", bits.join(" / ")), Style::PreTime));
            }
            let sea = rs.iter().all(|r| sigun_of(r).is_none());
            let siguns: BTreeSet<&str> = rs.iter().filter_map(|r| sigun_of(r)).collect();
            runs.push((
                count_label(siguns.len(), rs.len(), sea, show_places) + " ",
                Style::PreCount,
            ));
            runs.extend(grouped_runs(
                &rs,
                Style::PreRegion,
                Style::PreSup,
                Style::PreRegion,
            ));
            lines.push(runs);
        }
    }
    lines
}

// ── 글꼴 · 그리기 ──────────────────────────────────────────────────────────

/// 한글 글꼴 한 벌(보통 · 굵게) — fonts.경로
pub fn font_pair() -> Option<(FontVec, FontVec)> {
    let load = |cands: &[(&str, u32)]| {
        cands.iter().find_map(|(p, i)| {
            std::fs::read(p)
                .ok()
                .and_then(|b| FontVec::try_from_vec_and_index(b, *i).ok())
        })
    };
    let reg = load(&[
        (r"C:\Windows\Fonts\malgun.ttf", 0),
        ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0),
        ("/usr/share/fonts/truetype/nanum/NanumGothic.ttf", 0),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
    ])?;
    let bold = load(&[
        (r"C:\Windows\Fonts\malgunbd.ttf", 0),
        ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 6),
        ("/usr/share/fonts/truetype/nanum/NanumGothicBold.ttf", 0),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 0),
    ])
    .or_else(|| {
        load(&[
            (r"C:\Windows\Fonts\malgun.ttf", 0),
            ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0),
            ("/usr/share/fonts/truetype/nanum/NanumGothic.ttf", 0),
        ])
    })?;
    Some((reg, bold))
}

/// 글꼴 + 크기(PIL truetype 크기 = em 픽셀)
pub struct Pen<'a> {
    pub font: &'a FontVec,
    pub em: f32,
}
impl Pen<'_> {
    fn scale(&self) -> PxScale {
        let upem = self.font.units_per_em().unwrap_or(1000.0);
        PxScale::from(self.em * self.font.height_unscaled() / upem)
    }
    /// 글 폭(PIL textlength)
    pub fn width(&self, t: &str) -> f32 {
        let sf = self.font.as_scaled(self.scale());
        t.chars().map(|c| sf.h_advance(sf.glyph_id(c))).sum()
    }
    /// (x, y) = 글 왼쪽 위(PIL text 기본 'la' — y 는 어센더 위)
    pub fn draw(&self, img: &mut RgbImage, x: f32, y: f32, t: &str, rgb: [u8; 3]) {
        let sf = self.font.as_scaled(self.scale());
        let base = y + sf.ascent();
        let mut cx = x;
        for c in t.chars() {
            let g = sf.scaled_glyph(c);
            let adv = sf.h_advance(g.id);
            let g = ab_glyph::Glyph {
                position: ab_glyph::point(cx, base),
                ..g
            };
            if let Some(o) = self.font.outline_glyph(g) {
                let b = o.px_bounds();
                o.draw(|gx, gy, cov| {
                    let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                    if px >= 0 && py >= 0 && (px as u32) < img.width() && (py as u32) < img.height()
                    {
                        let p = img.get_pixel_mut(px as u32, py as u32);
                        for k in 0..3 {
                            p.0[k] =
                                (p.0[k] as f32 * (1.0 - cov) + rgb[k] as f32 * cov).round() as u8;
                        }
                    }
                });
            }
            cx += adv;
        }
    }
}

const BLUE: [u8; 3] = [0, 90, 200];
const BLUE_LT: [u8; 3] = [95, 150, 220];
const RED: [u8; 3] = [214, 40, 40];

/// 스타일 → (굵게, 크기, 글자색, 위로)
fn style(s: Style) -> (bool, f32, [u8; 3], f32) {
    use Style::*;
    match s {
        Label => (true, 15.0, [0, 0, 0], 0.0),
        Time => (false, 15.0, [150, 150, 150], 0.0),
        Count => (false, 15.0, [0, 0, 0], 0.0),
        Region | Plain => (false, 15.0, [34, 34, 34], 0.0),
        Sup => (false, 10.0, [34, 34, 34], -3.0),
        PendMark => (true, 15.0, BLUE, 0.0),
        Pending => (false, 15.0, BLUE_LT, 0.0),
        SupPending => (false, 10.0, BLUE_LT, -3.0),
        PreHead | PreLabel | PreCount => (true, 15.0, BLUE, 0.0),
        PreTime => (false, 15.0, [110, 140, 190], 0.0),
        PreRegion => (false, 15.0, BLUE, 0.0),
        PreSup => (false, 10.0, BLUE, -3.0),
        Miss => (false, 15.0, RED, 0.0),
    }
}

struct Fonts {
    reg: FontVec,
    bold: FontVec,
}
impl Fonts {
    fn pen(&self, s: Style) -> (Pen<'_>, [u8; 3], f32) {
        let (b, em, c, dy) = style(s);
        (
            Pen {
                font: if b { &self.bold } else { &self.reg },
                em,
            },
            c,
            dy,
        )
    }
    fn width(&self, t: &str, s: Style) -> f32 {
        self.pen(s).0.width(t)
    }
}

/// 조각 줄을 폭에 맞춰 물리 줄로(wrap_runs)
fn wrap(f: &Fonts, runs: &Line, text_w: f32) -> Vec<Line> {
    let mut phys = vec![];
    let mut cur: Line = vec![];
    let mut cur_w = 0.0f32;
    for (t, s) in runs {
        let w = f.width(t, *s);
        if !cur.is_empty() && cur_w + w > text_w && !t.trim().is_empty() {
            phys.push(std::mem::take(&mut cur));
            cur_w = 0.0;
            if t.trim() == "," || t == ", " {
                continue;
            }
        }
        cur.push((t.clone(), *s));
        cur_w += w;
    }
    if !cur.is_empty() {
        phys.push(cur);
    }
    phys
}

fn draw_line(img: &mut RgbImage, f: &Fonts, x0: f32, y0: f32, line: &Line) {
    let mut cx = x0;
    for (t, s) in line {
        let (pen, c, dy) = f.pen(*s);
        pen.draw(img, cx, y0 + dy, t, c);
        cx += pen.width(t);
    }
}

/// (열, 행) — 1~3 가로, 4 = 2x2, 그 위는 정사각형에 가깝게
pub fn layout(n: usize) -> (usize, usize) {
    if n <= 3 {
        return (n, 1);
    }
    let cols = (n as f64).sqrt().ceil() as usize;
    (cols, n.div_ceil(cols))
}

/// 날씨누리 예비특보 지도(지금 것) — nuri_images.download('예비특보')
pub fn nuri_prelim(ctx: &mut Ctx) -> Option<Vec<u8>> {
    let html = kma::get_text(
        ctx.fetch,
        "https://www.weather.go.kr/w/wnuri-fct2021/weather/warning.do",
    )?;
    let img = regex::Regex::new(r#"<img[^>]+>"#).unwrap();
    let src = regex::Regex::new(r#"src="([^"]*wrn/img/[^"]+\.png)"#).unwrap();
    let pat = regex::Regex::new(r"wrn/img/KTKO50_\d+_\d+_\d+b\.png$").unwrap();
    let path = img.find_iter(&html).find_map(|t| {
        let m = src.captures(t.as_str())?;
        let p = m[1]
            .split(';')
            .next()
            .unwrap_or("")
            .rsplit("/w/repositary/image/")
            .next()
            .unwrap_or("")
            .trim_start_matches('/')
            .to_string();
        pat.is_match(&p).then_some(p)
    })?;
    ctx.fetch
        .get(&format!(
            "https://www.weather.go.kr/w/repositary/image/{path}"
        ))
        .ok()
        .filter(|b| natural::is_image(b))
}

/// 종류 하나의 지도(nph-wrn7) — 풍랑은 전국 뷰, 나머지는 경남(128.3, 35.3, 90km), 400px
fn map_of(ctx: &mut Ctx, tm: &str, code: &str, tmef: u8) -> Option<Vec<u8>> {
    let loc = if code == "V" {
        "lon=127.7&lat=36.1&range=300&size=400"
    } else {
        "lon=128.3&lat=35.3&range=90&size=400"
    };
    let url = format!(
        "{}/typ03/cgi/wrn/nph-wrn7?out=0&tmef={tmef}&city=1&name=0&tm={tm}&{loc}&wrn={code}&authKey=",
        natural::API
    );
    ctx.fetch
        .get(&url)
        .ok()
        .filter(|b| natural::is_image(b) || b.len() >= 1000)
}

/// 특보 지도 모자이크 PNG. 발효 중인 것만(only_active)인데 하나도 없으면 Ok(None). 로그 줄은 log 에
/// 만든 그림 — PNG 와 서버판과 같은 파일 이름(weather_mosaic_{기준}_{코드들}.png)
pub struct Mosaic {
    pub png: Vec<u8>,
    pub name: String,
}

pub fn make(
    ctx: &mut Ctx,
    a: &AlertImgArgs,
    log: &mut Vec<String>,
) -> Result<Option<Mosaic>, String> {
    let mut codes: Vec<String> = if a.wrn.is_empty() {
        AlertImgArgs::default().wrn
    } else {
        a.wrn.iter().filter(|c| !c.is_empty()).cloned().collect()
    };
    let (now_tm, soon) = match a.base {
        Some(b) => {
            log.push(format!(
                "[특보이미지] 재현 — {} 기준 특보로 그린다",
                b.format("%Y%m%d%H%M")
            ));
            (b.format("%Y%m%d%H%M").to_string(), 0)
        }
        None => (
            (ctx.now + Duration::hours(a.soon_hours))
                .format("%Y%m%d%H%M")
                .to_string(),
            a.soon_hours,
        ),
    };
    let args = AlertImgArgs {
        soon_hours: soon,
        ..a.clone()
    };
    if a.only_active {
        match gather(ctx, if a.base.is_some() { &now_tm } else { "" }) {
            Some(al) => {
                let act: BTreeSet<String> = al.iter().map(|x| parse_type(&x.0).0).collect();
                let before = codes.clone();
                codes.retain(|c| act.contains(&code_name(c)));
                let skipped: Vec<String> = before
                    .iter()
                    .filter(|c| !codes.contains(c))
                    .map(|c| code_name(c))
                    .collect();
                if !skipped.is_empty() {
                    log.push(format!(
                        "[특보이미지] 발효 없음 → 제외: {}",
                        skipped.join(", ")
                    ));
                }
                if codes.is_empty() {
                    log.push("[특보이미지] 현재 발효 중인 특보가 없습니다. (옵션 '현재 발효 특보만'을 끄면 전체를 그립니다)".into());
                    return Ok(None);
                }
            }
            None => log.push("[특보이미지] 발효 특보 조회 실패(전체 출력으로 진행)".into()),
        }
    }
    let tmef = if a.valid_only { 0 } else { 1 };
    let mut tiles: Vec<(String, image::RgbImage)> = vec![];
    let mut lost: Vec<String> = vec![]; // 지도를 못 받은 특보 종류
    for c in &codes {
        match map_of(ctx, &now_tm, c, tmef).and_then(|b| image::load_from_memory(&b).ok()) {
            Some(im) => tiles.push((c.clone(), im.to_rgb8())),
            None => lost.push(code_name(c)),
        }
    }
    if a.prelim && a.base.is_none() {
        match nuri_prelim(ctx).and_then(|b| image::load_from_memory(&b).ok()) {
            Some(im) => tiles.push(("PRE".into(), im.to_rgb8())),
            None => log.push("[특보이미지] 예비특보 지도를 받지 못해 목록만 표시합니다.".into()),
        }
    }
    if tiles.is_empty() {
        return Err("특보 지도를 한 장도 받지 못했습니다".into());
    }
    let tw = tiles.iter().map(|t| t.1.width()).max().unwrap();
    let th = tiles.iter().map(|t| t.1.height()).max().unwrap();
    let cap_h = 30u32;
    let (reg, bold) = font_pair().ok_or("한글 글꼴을 찾지 못했습니다")?;
    let fonts = Fonts { reg, bold };
    // 지역 목록을 못 받은 것(None)과 특보가 없는 것(빈 목록)은 다르다 — 못 받았으면 '없음' 이라고 쓰지 않는다
    let al = gather(ctx, &now_tm);
    if al.is_none() {
        log.push("[모자이크] 특보 지역목록 수집 실패".into());
        jaenan_core::temps::push_note(
            "특보 지역 목록을 받지 못함 — 특보 지도 아래에 그렇게 적음. 날씨누리에서 직접 확인"
                .into(),
        );
    }
    if !lost.is_empty() {
        log.push(format!("[모자이크] 못 받은 지도: {}", lost.join(", ")));
        jaenan_core::temps::push_note(format!(
            "특보 지도를 받지 못함({}) — 그림에서 빠짐. 날씨누리에서 직접 확인",
            lost.join(" · ")
        ));
    }
    let pad = 6u32;
    let line_h = 20u32;
    let text_w = (tw - 2 * pad) as f32;
    let tile_lines: Vec<Vec<Line>> = tiles
        .iter()
        .map(|(code, _)| {
            let src = match &al {
                None => vec![vec![(
                    "(지역 목록을 받지 못함 — 직접 확인)".into(),
                    Style::Miss,
                )]],
                Some(al) if code == "PRE" => prelim_lines(al, false, a.show_places),
                Some(al) => region_lines(code, al, &args, &now_tm),
            };
            src.iter().flat_map(|r| wrap(&fonts, r, text_w)).collect()
        })
        .collect();
    let max_lines = tile_lines.iter().map(|x| x.len()).max().unwrap_or(0) as u32;
    let text_h = max_lines * line_h + pad;
    let (cell_w, cell_h) = (tw, cap_h + th + text_h);
    let (cols, rows) = layout(tiles.len());
    let canvas_w = cols as u32 * cell_w;
    let pre: Vec<Line> = if tiles.iter().any(|t| t.0 == "PRE") {
        vec![]
    } else {
        prelim_lines(al.as_ref().unwrap_or(&vec![]), true, a.show_places)
            .iter()
            .flat_map(|r| wrap(&fonts, r, (canvas_w - 2 * pad) as f32))
            .collect()
    };
    let pre_h = if pre.is_empty() {
        0
    } else {
        pre.len() as u32 * line_h + 2 * pad
    };
    // 못 받은 지도 — 빠진 것이 있을 때만 맨 아래에 한 줄(그 특보가 없는 것처럼 보이지 않게)
    let miss: Vec<Line> = if lost.is_empty() {
        vec![]
    } else {
        let mut l: Line = vec![("받지 못한 지도: ".into(), Style::Miss)];
        for (i, n) in lost.iter().enumerate() {
            l.push((
                format!("{}{n}", if i > 0 { " · " } else { "" }),
                Style::Miss,
            ));
        }
        l.push((" — 날씨누리에서 직접 확인".into(), Style::Miss));
        wrap(&fonts, &l, (canvas_w - 2 * pad) as f32)
    };
    let miss_h = if miss.is_empty() {
        0
    } else {
        miss.len() as u32 * line_h + 2 * pad
    };
    let mut img = RgbImage::from_pixel(
        canvas_w,
        rows as u32 * cell_h + pre_h + miss_h,
        Rgb([255, 255, 255]),
    );
    let title = Pen {
        font: &fonts.reg,
        em: 20.0,
    };
    for (i, (code, im)) in tiles.iter().enumerate() {
        let (r, c) = (i / cols, i % cols);
        let (x, y) = (c as u32 * cell_w, r as u32 * cell_h);
        let (t, col) = if code == "PRE" {
            ("예비특보".to_string(), BLUE)
        } else {
            (format!("{}특보", code_name(code)), [0, 0, 0])
        };
        title.draw(&mut img, (x + pad) as f32, (y + 5) as f32, &t, col);
        image::imageops::replace(
            &mut img,
            im,
            (x + (cell_w - im.width()) / 2) as i64,
            (y + cap_h) as i64,
        );
        let mut ty = y + cap_h + th + 2;
        for l in &tile_lines[i] {
            draw_line(&mut img, &fonts, (x + pad) as f32, ty as f32, l);
            ty += line_h;
        }
    }
    if !pre.is_empty() {
        let y0 = rows as u32 * cell_h;
        for xx in pad..=(canvas_w - pad) {
            img.put_pixel(xx, y0 + 2, Rgb([200, 215, 235]));
        }
        let mut ty = y0 + pad;
        for l in &pre {
            draw_line(&mut img, &fonts, pad as f32, ty as f32, l);
            ty += line_h;
        }
    }
    for (i, l) in miss.iter().enumerate() {
        let y = rows as u32 * cell_h + pre_h + pad + i as u32 * line_h;
        draw_line(&mut img, &fonts, pad as f32, y as f32, l);
    }
    log.push(format!("특보 모자이크 이미지 저장 완료 ({cols}x{rows})"));
    let mut out = vec![];
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(Some(Mosaic {
        png: out,
        name: format!("weather_mosaic_{now_tm}_{}.png", codes.concat()),
    }))
}
