//! 긴급보고서 빠른 단추 그림(4단계) — 서버판 `emergency/dialog.run_quick_*` · `images.render_*` · `rain_gif` · `combo_*`.
//!
//! - 실측(rain): 시군별 강수량 표 PNG — matplotlib 표(`images._draw_table`)와 같은 크기 · 칸 · 색
//! - 예측(forecast): 앞으로 3 · 6시간 읍면동 누적 순위 표 PNG
//! - 종합(combo): 휴대폰 화면 한 장(1080×2340, light) — 지금까지 · 최근 1시간 · 앞으로 6시간 · 특보
//! - 움짤(gif): 초단기예보 분포도 + 읍면동 예측 표, 6장
//!
//! 그림은 픽셀까지 같게가 아니라 **크기 · 칸 · 숫자 · 색이 같게**(4단계 기준). 글꼴은 kakao::Fonts.

use crate::emergency::{self, Forecast};
use crate::kakao::{Canvas, H, V, hex};
use crate::table::{hr_rgb, ramp};
use chrono::{Datelike, Duration, NaiveDateTime, Timelike};
use jaenan_core::Ctx;
use jaenan_core::rtable::{self, Table};
use std::path::Path;

/// 긴급보고서 설정(emergency_prefs.json) — 종합 · 움짤 · 실측 · 예측이 같이 읽는다. 빠진 값은 파이썬 기본값
pub type Prefs = serde_json::Map<String, serde_json::Value>;
pub fn pf(p: &Prefs, k: &str, d: f64) -> f64 {
    p.get(k)
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        })
        .unwrap_or(d)
}
pub fn ps(p: &Prefs, k: &str, d: &str) -> String {
    p.get(k)
        .and_then(|v| {
            v.as_str()
                .map(String::from)
                .or_else(|| v.as_f64().map(|x| x.to_string()))
        })
        .unwrap_or_else(|| d.to_string())
}
pub fn pb(p: &Prefs, k: &str, d: bool) -> bool {
    p.get(k).and_then(|v| v.as_bool()).unwrap_or(d)
}

type Rgb = [u8; 3];
const DPI: f32 = 220.0;
const RAMP_TOTAL: (Rgb, Rgb) = ([255, 248, 214], [191, 144, 0]);
const RAMP_GREEN: (Rgb, Rgb) = ([229, 245, 224], [0, 100, 40]);
const RAMP_DAWV: (Rgb, Rgb) = ([214, 240, 243], [0, 105, 148]);
const RAMP_HRSUM: (Rgb, Rgb) = ([228, 228, 248], [67, 56, 160]);
const RAMP_FC_TOTAL: (Rgb, Rgb) = ([238, 230, 248], [85, 26, 139]);
const WHITE: Rgb = [255, 255, 255];
const WD: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];

fn pt(p: f32) -> f32 {
    p * DPI / 72.0
}

/// 한 칸 — 글(윗첨자 머리 sup + 본문) · 바탕
#[derive(Clone)]
struct Cell {
    sup: String,
    text: String,
    bg: Rgb,
    /// 한 칸에 (윗첨자, 본문) 을 더 — 다우지점 축약(`지점명ˢᵘᵖ값  지점명ˢᵘᵖ값`)
    more: Vec<(String, String)>,
}
fn cell(t: impl Into<String>, bg: Rgb) -> Cell {
    Cell {
        sup: String::new(),
        text: t.into(),
        bg,
        more: vec![],
    }
}

/// matplotlib 표 한 장(`images._draw_table` + figsize · bbox_inches='tight' · dpi 220).
/// 표는 축 가운데 · 축 폭 꽉(칸 폭 같게), 줄 높이 = 9pt 글 × 1.35, 테두리 #AAB4BE 1pt, 머리 굵게 #D9D9D9.
fn mpl_table(
    title: &str,
    head: &[String],
    rows: &[Vec<Cell>],
    figw: f32,
    figh: f32,
    white_from: usize,
) -> Result<Vec<u8>, String> {
    mpl_table_w(title, head, rows, figw, figh, white_from, None)
}

/// mpl_table + 열 너비 비율(`_draw_table(col_ratio=)` — 합이 축 폭)
fn mpl_table_w(
    title: &str,
    head: &[String],
    rows: &[Vec<Cell>],
    figw: f32,
    figh: f32,
    white_from: usize,
    ratio: Option<&[f32]>,
) -> Result<Vec<u8>, String> {
    let ncol = head.len();
    let aw = 0.775 * figw * DPI;
    let ah = 0.77 * figh * DPI;
    let probe = Canvas::new(1, 1);
    let tsz = pt(13.0);
    let title_w = probe.width(title, tsz, true);
    let w = ((aw + 44.0).floor()).max((22.0 + title_w + 24.0).ceil()) as u32;
    let h = (ah + 100.0).floor() as u32;
    let mut c = Canvas::new(w, h);
    let (x0, top) = (22.0f32, h as f32 - 22.0 - ah);
    let pitch = pt(9.0) * 1.8; // 49.5px(실측 — 9pt 표 줄 높이 × scale 1.35)
    let n = rows.len() + 1;
    let y0 = top + (ah - n as f32 * pitch) / 2.0;
    let ws: Vec<f32> = match ratio {
        Some(r) if r.len() == ncol => r.iter().map(|x| aw * x / r.iter().sum::<f32>()).collect(),
        _ => vec![aw / ncol as f32; ncol],
    };
    let xs: Vec<f32> = (0..=ncol)
        .map(|k| x0 + ws[..k].iter().sum::<f32>())
        .collect();
    // 제목 — 축 위 8pt, 왼쪽 끝(loc='left'), 굵게 13pt
    let base = top - pt(8.0);
    c.text(
        title,
        x0 + 2.0,
        base - asc(&c, tsz, true),
        tsz,
        true,
        [0, 0, 0],
        H::Left,
        V::Top,
    );
    let fs = pt(9.0);
    for r in 0..n {
        for k in 0..ncol {
            let (xa, ya, cw) = (xs[k], y0 + r as f32 * pitch, ws[k]);
            let (txt, bg, sup, more) = if r == 0 {
                (head[k].clone(), [217, 217, 217], String::new(), &[][..])
            } else {
                let ce = &rows[r - 1][k];
                (ce.text.clone(), ce.bg, ce.sup.clone(), &ce.more[..])
            };
            c.fill(xa, ya, xa + cw, ya + pitch, bg, 1.0);
            let lum = 0.299 * bg[0] as f32 + 0.587 * bg[1] as f32 + 0.114 * bg[2] as f32;
            let col = if r > 0 && k >= white_from && lum < 0.55 * 255.0 {
                WHITE
            } else {
                [0, 0, 0]
            };
            let (cx, cy) = (xa + cw / 2.0, ya + pitch / 2.0);
            if sup.is_empty() {
                c.text(&txt, cx, cy, fs, r == 0, col, H::Center, V::Center);
            } else {
                // mathtext '$^{\mathregular{창원}}$대산' — 시군 두 글자 작게 위로 + 지점명
                // 축약 칸은 조각 여럿을 두 칸 띄어 잇는다
                let ss = fs * 0.7;
                let segs: Vec<(&str, &str)> = std::iter::once((sup.as_str(), txt.as_str()))
                    .chain(more.iter().map(|(a, b)| (a.as_str(), b.as_str())))
                    .collect();
                let gap = c.width("  ", fs, false);
                let wid: Vec<(f32, f32)> = segs
                    .iter()
                    .map(|(a, b)| (c.width(a, ss, false), c.width(b, fs, false)))
                    .collect();
                let mut xl = cx
                    - (wid.iter().map(|(a, b)| a + b).sum::<f32>() + gap * (segs.len() - 1) as f32)
                        / 2.0;
                for ((a, b), (wa, wb)) in segs.iter().zip(&wid) {
                    c.text(a, xl, cy - fs * 0.32, ss, false, col, H::Left, V::Center);
                    c.text(b, xl + wa, cy, fs, false, col, H::Left, V::Center);
                    xl += wa + wb + gap;
                }
            }
        }
    }
    let line: Rgb = [0xAA, 0xB4, 0xBE];
    let lw = pt(1.0) / 2.0;
    for r in 0..=n {
        let y = y0 + r as f32 * pitch;
        c.fill(x0 - lw, y - lw, x0 + aw + lw, y + lw, line, 1.0);
    }
    for &x in &xs {
        c.fill(
            x - lw,
            y0 - lw,
            x + lw,
            y0 + n as f32 * pitch + lw,
            line,
            1.0,
        );
    }
    c.png()
}

/// 글꼴 윗선 높이(px) — 제목을 기준선(baseline)에 앉히려고
fn asc(c: &Canvas, ppem: f32, bold: bool) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let Some(fs) = c.fonts.as_ref() else {
        return ppem * 0.8;
    };
    let f = if bold { &fs.bold } else { &fs.regular };
    let upm = f.units_per_em().unwrap_or(1000.0);
    f.as_scaled(ab_glyph::PxScale::from(ppem * f.height_unscaled() / upm))
        .ascent()
}

/// 0 · 없음은 '-', 그 밖은 소수 한 자리(_fmt_mm)
fn mm(v: f64) -> String {
    if v.is_nan() {
        crate::table::LOST_MM.into() // 못 받은 조각(rtable) — 비가 안 온 '-' 와 다르게
    } else if v != 0.0 {
        format!("{v:.1}")
    } else {
        "-".into()
    }
}
/// 예측 값 — 반올림 정수, 0 은 '-'(_fmt_mm_int)
fn mm_int(v: f64) -> String {
    let n = jaenan_core::short::py_round(v);
    if n != 0 { n.to_string() } else { "-".into() }
}
fn col_max(vs: impl Iterator<Item = f64>) -> f64 {
    vs.filter(|v| *v != 0.0).fold(0.0, f64::max)
}
fn or_white(c: Option<Rgb>) -> Rgb {
    c.unwrap_or(WHITE)
}

// ── 실측 ──────────────────────────────────────────────────────────────────

pub struct RainArgs {
    pub days: i64,
    /// '최근 N시간'(rain_mode=hours)
    pub hours: Option<u32>,
    /// 실측 표 그림(rain_img_which) — 시군별 표 · 다우지점 표(따로 한 장씩)
    pub sigun: bool,
    pub daw: bool,
    /// 다우지점 표 — 시군당 최대 per_sigun 개, 모두 daw_max 줄(비 온 시군만)
    pub per_sigun: usize,
    pub daw_max: usize,
    /// 시군별 표의 다우지점 칸을 N곳으로 줄여 한 칸에(daw_compact · daw_compact_n)
    pub compact: Option<usize>,
}
impl Default for RainArgs {
    /// 시군별 표 한 장 — 서버판 작업 녹화(rain_202611261700)와 같다
    fn default() -> Self {
        Self {
            days: 2,
            hours: None,
            sigun: true,
            daw: false,
            per_sigun: 3,
            daw_max: 20,
            compact: None,
        }
    }
}
impl RainArgs {
    /// 긴급보고서 [강우 현황 기간] · [실측 표 그림] · [실측 다우지점](run_quick_rain · render_rain_table_image).
    /// shortcut: img_dpi · img_fmt(svg/pdf) 는 안 따른다(늘 220dpi PNG) — 필요해지면 mpl_table 에 dpi 를 넘긴다.
    /// 다우지점 출처 daw_src=bangjae(스방)는 Rust 판에서 못 받아 기상청 AWS 그대로.
    pub fn from_prefs(p: &Prefs) -> Self {
        let days = pf(p, "rain_days", 2.0) as i64;
        let hours = (ps(p, "rain_mode", "days") == "hours")
            .then(|| pf(p, "rain_hours", 3.0).max(1.0) as u32);
        let which = ps(p, "rain_img_which", "both").to_lowercase();
        Self {
            days: if (1..=31).contains(&days) { days } else { 2 },
            hours,
            sigun: matches!(which.as_str(), "both" | "sigun"),
            daw: matches!(which.as_str(), "both" | "daw"),
            per_sigun: pf(p, "per_sigun", 3.0).max(0.0) as usize,
            daw_max: pf(p, "daw_max", 20.0).max(0.0) as usize,
            compact: pb(p, "daw_compact", false)
                .then(|| pf(p, "daw_compact_n", 3.0).max(1.0) as usize),
        }
    }
}

/// 실측 — 기본 설정(시군별 표 한 장). [(파일 이름, PNG)]
pub fn rain(ctx: &mut Ctx, root: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    rain_with(ctx, root, &RainArgs::default())
}

/// 실측 — 강수량 표 그림(images.render_rain_table_image): 시군별 표 · 다우지점 표(`_다우지점`)를 한 장씩
pub fn rain_with(
    ctx: &mut Ctx,
    root: &Path,
    a: &RainArgs,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let st = rtable::load_stations(root);
    let t = rtable::build(ctx, &st, None, a.days, a.hours, true).ok_or(emergency::RAIN_NONE)?;
    rain_pngs(&t, a)
}

fn rain_pngs(t: &Table, a: &RainArgs) -> Result<Vec<(String, Vec<u8>)>, String> {
    let stem = format!("quick_rain_{}", t.base.format("%Y%m%d%H%M"));
    let mut out = vec![];
    // 둘 다 껐으면 시군별이라도(출처 없는 제목)
    if a.sigun || !a.daw {
        out.push((format!("{stem}.png"), rain_png(t, a.compact, a.sigun)?));
    }
    if a.daw {
        out.push((
            format!("{stem}_다우지점.png"),
            daw_png(t, a.per_sigun, a.daw_max)?,
        ));
    }
    Ok(out)
}

/// 총계 · 일누계 · 시간대 · 전일 머리(두 표 공용)
fn rain_head(t: &Table, first: &str) -> Vec<String> {
    let head_prev = if t.days <= 2 { "전일" } else { "누적" };
    let (today_lbl, total_lbl) = match t.hours {
        Some(h) => (format!("{h}시간 누계"), "일누계".to_string()),
        None => ("일누계".to_string(), "총계".to_string()),
    };
    let mut head = vec![first.to_string()];
    if t.show_total {
        head.push(total_lbl);
    }
    head.push(today_lbl);
    head.extend(t.cols.iter().map(|c| c.label.clone()));
    if !t.prev_label.is_empty() {
        head.push(format!("{head_prev}\n({})", t.prev_label));
    }
    head
}

/// 다우지점(시군) 표 — 비 온 시군만, 시군당 per 개, 모두 max 줄(render_rain_table_image 표2)
fn daw_png(t: &Table, per: usize, max: usize) -> Result<Vec<u8>, String> {
    let g = emergency::group_daw(t, per, max);
    let swap = t.hours.is_some();
    let (m_total, m_today, m_prev) = (
        col_max(g.iter().map(|x| x.1.v.total)),
        col_max(g.iter().map(|x| x.1.v.today)),
        col_max(g.iter().map(|x| x.1.v.prev)),
    );
    let rc: Vec<&[f64]> = g.iter().map(|x| x.1.v.cols.as_slice()).collect();
    let hfill = emergency::hour_fill(&t.cols, &rc);
    let b1 = |tot: f64, d: f64| {
        if swap {
            (d, m_today, RAMP_GREEN)
        } else {
            (tot, m_total, RAMP_TOTAL)
        }
    };
    let b2 = |tot: f64, d: f64| {
        if swap {
            (tot, m_total, RAMP_TOTAL)
        } else {
            (d, m_today, RAMP_GREEN)
        }
    };
    let head = rain_head(t, "다우지점");
    let mut body = vec![];
    for (sg, d) in &g {
        let mut l = vec![Cell {
            sup: sg.chars().take(2).collect(),
            ..cell(d.name.clone(), hex("#F7FBFF"))
        }];
        if t.show_total {
            let (v, m, rp) = b1(d.v.total, d.v.today);
            l.push(cell(mm(v), or_white(ramp(v, m, rp, 10.0))));
        }
        let (v, m, rp) = b2(d.v.total, d.v.today);
        l.push(cell(mm(v), or_white(ramp(v, m, rp, 10.0))));
        for (i, v) in d.v.cols.iter().enumerate() {
            l.push(cell(mm(*v), or_white(hfill(i, *v))));
        }
        if !t.prev_label.is_empty() {
            l.push(cell(
                mm(d.v.prev),
                or_white(ramp(d.v.prev, m_prev, RAMP_GREEN, 10.0)),
            ));
        }
        body.push(l);
    }
    if body.is_empty() {
        let mut l = vec![cell("강수 없음", WHITE)];
        l.extend((1..head.len()).map(|_| cell("", WHITE)));
        body.push(l);
    }
    let mut sg: Vec<&str> = g.iter().map(|x| x.0.as_str()).collect();
    sg.dedup(); // 한 시군 지점끼리 붙어 있다
    let title = format!(
        "다우지점(시군) 강수량 (mm) — 기상청 AWS · 비 온 {}개 시군, 시군당 최대 {per}개",
        sg.len()
    );
    let ncol = head.len() as f32;
    let figw = (1.1 + 0.82 * ncol).max(6.5);
    let figh = 0.9 + 0.30 * (body.len() + 1) as f32;
    mpl_table(&title, &head, &body, figw, figh, 1)
}

/// 시군별 표(18시군) — compact=Some(n) 이면 다우지점 칸 하나에 상위 n곳(`지점명ˢᵘᵖ값`), 다우강수 칸 없음.
/// src=false 면 제목에 다우지점 출처를 안 적는다(두 표 다 껐을 때)
fn rain_png(t: &Table, compact: Option<usize>, src: bool) -> Result<Vec<u8>, String> {
    let rows = &t.rows;
    let has_prev = !t.prev_label.is_empty();
    let has_total = t.show_total;
    let swap = t.hours.is_some();
    let m_total = col_max(rows.iter().map(|r| r.v.total));
    let m_today = col_max(rows.iter().map(|r| r.v.today));
    let m_prev = col_max(rows.iter().map(|r| r.v.prev));
    let m_dawv = col_max(rows.iter().filter_map(|r| r.daw.as_ref().map(|d| d.1)));
    let hmx: Vec<f64> = t
        .cols
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if c.is_group() {
                rows.iter().map(|r| r.v.cols[i]).fold(0.0, f64::max)
            } else {
                0.0
            }
        })
        .collect();
    let hfill = |i: usize, v: f64| {
        if t.cols[i].is_group() {
            ramp(v, hmx[i], RAMP_HRSUM, 10.0)
        } else {
            hr_rgb(v)
        }
    };
    let a1 = |tot: f64, d: f64| {
        if swap {
            (d, m_today, RAMP_GREEN)
        } else {
            (tot, m_total, RAMP_TOTAL)
        }
    };
    let a2 = |tot: f64, d: f64| {
        if swap {
            (tot, m_total, RAMP_TOTAL)
        } else {
            (d, m_today, RAMP_GREEN)
        }
    };
    let mut head = rain_head(t, "구분");
    head.push("다우지점".into());
    if compact.is_none() {
        head.push("다우강수".into());
    }
    let mut body = vec![];
    for r in rows {
        let dv = r.daw.as_ref().map(|d| d.1).unwrap_or(0.0);
        let has = dv > 0.0;
        let mut l = vec![cell(r.sigun.clone(), hex("#F7FBFF"))];
        if has_total {
            let (v, m, rp) = a1(r.v.total, r.v.today);
            l.push(cell(mm(v), or_white(ramp(v, m, rp, 10.0))));
        }
        let (v, m, rp) = a2(r.v.total, r.v.today);
        l.push(cell(mm(v), or_white(ramp(v, m, rp, 10.0))));
        for (i, v) in r.v.cols.iter().enumerate() {
            l.push(cell(mm(*v), or_white(hfill(i, *v))));
        }
        if has_prev {
            l.push(cell(
                mm(r.v.prev),
                or_white(ramp(r.v.prev, m_prev, RAMP_GREEN, 10.0)),
            ));
        }
        if let Some(n) = compact {
            // 그 시군 상위 n곳(0mm 는 뺀다) — 시군명은 맨 앞 칸에 있으니 지점명만 윗첨자로
            let lst: Vec<&rtable::StnRow> = t
                .daw_by_sigun
                .iter()
                .find(|x| x.0 == r.sigun)
                .map(|x| x.1.iter().filter(|d| d.v.total > 0.0).take(n).collect())
                .unwrap_or_default();
            let mut segs = lst.iter().map(|d| (d.name.clone(), mm(d.v.total)));
            let mut d = cell("", WHITE);
            if let Some((s, v)) = segs.next() {
                d = Cell {
                    sup: s,
                    text: v,
                    bg: or_white(ramp(lst[0].v.total, m_dawv, RAMP_DAWV, 10.0)),
                    more: segs.collect(),
                };
            }
            l.push(d);
        } else {
            let mut d = cell(
                if has {
                    r.daw.as_ref().unwrap().0.clone()
                } else {
                    String::new()
                },
                WHITE,
            );
            if has {
                d.sup = r.sigun.chars().take(2).collect();
            }
            l.push(d);
            l.push(cell(
                if has { mm(dv) } else { String::new() },
                if has {
                    or_white(ramp(dv, m_dawv, RAMP_DAWV, 10.0))
                } else {
                    WHITE
                },
            ));
        }
        body.push(l);
    }
    let kijun = match t.lag {
        // 조회한 때가 기준 — 지점마다 그때 들어와 있던 최신 매분자료(몇 분 전인지)
        Some((a, b)) => format!(
            "{} 조회 · 지점별 최신 {}분 전 자료",
            t.queried.format("%Y.%m.%d %H:%M"),
            if a == b {
                a.to_string()
            } else {
                format!("{a}~{b}")
            }
        ),
        None if t.latest != t.base => format!("{} 기준", t.latest.format("%Y.%m.%d %H:%M")),
        None => format!("{} 정시 기준", t.base.format("%Y.%m.%d %H:%M")),
    };
    let title = if src {
        format!("시군별 강수량 현황 (mm) — {kijun} · 다우지점 기상청 AWS")
    } else {
        format!("시군별 강수량 현황 (mm) — {kijun}")
    };
    let ncol = head.len();
    // 다우지점을 여러 곳 적으면 그 칸이 넓어야 한다 → 그림도 그만큼 넓게
    let ratio: Option<Vec<f32>> = compact.map(|_| {
        (0..ncol)
            .map(|k| if k + 1 == ncol { 3.4 } else { 1.0 })
            .collect()
    });
    let figw = (1.1 + if ratio.is_some() { 1.9 } else { 0.82 } * ncol as f32).max(6.5);
    let figh = 0.9 + 0.30 * (body.len() + 1) as f32;
    mpl_table_w(&title, &head, &body, figw, figh, 1, ratio.as_deref())
}

#[cfg(test)]
mod rain_opts {
    use super::*;
    use jaenan_core::rtable::{Col, Kind, Row, StnRow, Vals};

    fn table() -> Table {
        let base = chrono::NaiveDate::from_ymd_opt(2026, 11, 26)
            .unwrap()
            .and_hms_opt(17, 0, 0)
            .unwrap();
        let v = |t: f64| Vals {
            prev: 1.0,
            cols: vec![t / 2.0],
            today: t,
            total: t + 1.0,
        };
        let stn = |sg: &str, n: &str, t: f64| StnRow {
            sigun: sg.into(),
            name: n.into(),
            v: v(t),
            part_off: None,
        };
        let row = |sg: &str, d: &str, t: f64| Row {
            sigun: sg.into(),
            v: v(t),
            daw: Some((d.into(), t + 1.0)),
            part_off: None,
        };
        Table {
            base,
            latest: base,
            cols: vec![Col {
                label: "17시".into(),
                kind: Kind::Hr1(17),
            }],
            rows: vec![row("창원", "대산", 12.0), row("진주", "진주", 3.0)],
            avg: Vals::default(),
            days: 2,
            hours: None,
            prev_label: "11.25.".into(),
            show_total: true,
            daw_by_sigun: vec![
                (
                    "창원".into(),
                    vec![
                        stn("창원", "대산", 12.0),
                        stn("창원", "마산", 8.0),
                        stn("창원", "진북", 5.0),
                        stn("창원", "북면", 0.0),
                    ],
                ),
                ("진주".into(), vec![stn("진주", "진주", 3.0)]),
            ],
            part_idx: None,
            queried: base,
            lag: None,
        }
    }
    fn width(png: &[u8]) -> u32 {
        u32::from_be_bytes(png[16..20].try_into().unwrap())
    }
    fn names(v: &[(String, Vec<u8>)]) -> Vec<&str> {
        v.iter().map(|x| x.0.as_str()).collect()
    }

    #[test]
    fn prefs_layout_and_compact() {
        let p = |j: serde_json::Value| RainArgs::from_prefs(j.as_object().unwrap());
        let t = table();
        // 파이썬 기본(rain_img_which=both) — 두 장
        let a = p(serde_json::json!({}));
        assert_eq!(
            (a.sigun, a.daw, a.per_sigun, a.daw_max, a.compact),
            (true, true, 3, 20, None)
        );
        assert_eq!(
            names(&rain_pngs(&t, &a).unwrap()),
            [
                "quick_rain_202611261700.png",
                "quick_rain_202611261700_다우지점.png"
            ]
        );
        assert_eq!(
            names(&rain_pngs(&t, &p(serde_json::json!({"rain_img_which": "daw"}))).unwrap()),
            ["quick_rain_202611261700_다우지점.png"]
        );
        assert_eq!(
            names(&rain_pngs(&t, &RainArgs::default()).unwrap()),
            ["quick_rain_202611261700.png"]
        );
        // 축약 — 다우지점 칸이 넓어져 그림도 넓다. 0mm 지점은 빠진다
        let c = p(
            serde_json::json!({"rain_img_which": "sigun", "daw_compact": true, "daw_compact_n": "5", "per_sigun": 2, "daw_max": "4"}),
        );
        assert_eq!((c.compact, c.per_sigun, c.daw_max), (Some(5), 2, 4));
        let plain = rain_png(&t, None, true).unwrap();
        let comp = rain_pngs(&t, &c).unwrap();
        assert_eq!(comp.len(), 1);
        assert!(width(&comp[0].1) > width(&plain), "축약 칸 넓게");
        // 다우지점 표 — 시군당 2개, 최대 줄 수
        assert_eq!(emergency::group_daw(&t, 2, 20).len(), 3);
        assert_eq!(emergency::group_daw(&t, 3, 2).len(), 2);
    }
}

// ── 예측 ──────────────────────────────────────────────────────────────────

/// 강수량 → 파랑 단계(colors._rain_color)
fn rain_color(v: f64) -> Rgb {
    if v <= 0.0 {
        return WHITE;
    }
    for (thr, h) in [
        (1.0, "#EAF3FB"),
        (5.0, "#CFE3F5"),
        (10.0, "#A9CCEC"),
        (20.0, "#7FB0E0"),
        (50.0, "#5591D2"),
        (100.0, "#2E6FBF"),
        (1e9, "#12508F"),
    ] {
        if v < thr {
            return hex(h);
        }
    }
    [18, 79, 143]
}

/// 다우지점 순 — 누적 큰 순 · 시우량 · 시군 · 읍면동(forecast.rank_forecast). → 점 번호들
pub fn rank(f: &Forecast, max_rows: usize) -> Vec<usize> {
    let mut wet: Vec<usize> = (0..f.points.len())
        .filter(|i| f.points[*i].3 > 0.0)
        .collect();
    wet.sort_by(|a, b| {
        let (pa, pb) = (&f.points[*a], &f.points[*b]);
        f.totals[*b]
            .partial_cmp(&f.totals[*a])
            .unwrap()
            .then(pb.3.partial_cmp(&pa.3).unwrap())
            .then(pa.0.cmp(&pb.0))
            .then(pa.1.cmp(&pb.1))
    });
    wet.truncate(max_rows);
    wet
}

/// 예측 — 앞으로 hours 시간 읍면동 누적 순위 표 PNG(render_forecast_rank_image). (파일 이름, PNG)
pub fn forecast(ctx: &mut Ctx, root: &Path, hours: u32) -> Result<(String, Vec<u8>), String> {
    forecast_with(ctx, root, hours, &Prefs::new())
}

/// 긴급보고서 설정의 간격(interval) · 최대 줄(fc_max)을 따라(run_quick_forecast)
pub fn forecast_with(
    ctx: &mut Ctx,
    root: &Path,
    hours: u32,
    p: &Prefs,
) -> Result<(String, Vec<u8>), String> {
    let interval = match pf(p, "interval", 10.0) as u32 {
        v @ (10 | 20 | 30 | 60) => v,
        _ => 10,
    };
    let max_rows = pf(p, "fc_max", 50.0).clamp(1.0, 200.0) as usize;
    let f = emergency::forecast_table(ctx, root, interval, hours as f64, ctx.now)
        .ok_or(emergency::FC_NONE)?;
    f.note_missed();
    let png = forecast_png(&f, max_rows)?;
    Ok((
        format!(
            "quick_forecast_{}_{hours}h.png",
            f.tmfc.format("%Y%m%d%H%M")
        ),
        png,
    ))
}

fn forecast_png(f: &Forecast, max_rows: usize) -> Result<Vec<u8>, String> {
    let ranked = rank(f, max_rows);
    let mut head: Vec<String> = ["순위", "시군", "읍면동", "누적"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    head.extend(f.times.iter().map(|t| t.format("%H:%M").to_string()));
    let tots: Vec<f64> = ranked.iter().map(|i| f.totals[*i]).collect();
    let (tmin, tmax) = (
        tots.iter().cloned().fold(f64::INFINITY, f64::min),
        tots.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
    );
    let span = (tmax - tmin).max(1e-9);
    let tot_col = |v: f64| -> Rgb {
        if v <= 0.0 {
            return WHITE;
        }
        let t = 0.18 + 0.82 * ((v - tmin) / span).clamp(0.0, 1.0);
        let (lo, hi) = RAMP_FC_TOTAL;
        [0, 1, 2].map(|k| {
            jaenan_core::short::py_round(lo[k] as f64 + (hi[k] as f64 - lo[k] as f64) * t) as u8
        })
    };
    // 못 받은 시간이 있으면 — 그 칸은 '받지 못함', 누적은 '이상', 제목에도
    let miss = f.missed_text();
    let more = if miss.is_some() { " 이상" } else { "" };
    let na = || cell(emergency::MISS, hex("#F0F0F0"));
    let mut body = vec![];
    for (n, i) in ranked.iter().enumerate() {
        let p = &f.points[*i];
        let mut l = vec![
            cell((n + 1).to_string(), hex("#EAF1F8")),
            cell(p.0.clone(), hex("#F0F5FA")),
            cell(p.1.clone(), hex("#F7FBFF")),
            cell(
                format!("{}{more}", mm_int(f.totals[*i])),
                tot_col(f.totals[*i]),
            ),
        ];
        l.extend(p.2.iter().map(|v| match v {
            Some(v) => cell(mm_int(*v), rain_color(*v)),
            None => na(),
        }));
        body.push(l);
    }
    if body.is_empty() {
        let mut l = vec![
            cell("-", WHITE),
            cell("-", WHITE),
            cell(
                if miss.is_some() {
                    "받은 시간 0"
                } else {
                    "예측 강수 없음"
                },
                WHITE,
            ),
            cell("", WHITE),
        ];
        l.extend((0..f.times.len()).map(|i| {
            if f.points.iter().all(|p| p.2[i].is_none()) {
                na()
            } else {
                cell("", WHITE)
            }
        }));
        body.push(l);
    }
    let mut title = match (f.times.first(), f.times.last()) {
        (Some(a), Some(b)) => format!(
            "향후 강수 예측 (mm, RN1) 다우지점(누적) 순 — 발표 {} 기준  |  예보 {}~{}({}시간), {}분 간격",
            f.tmfc.format("%m/%d %H:%M"),
            a.format("%H:%M"),
            b.format("%H:%M"),
            f.leads.len(),
            f.interval
        ),
        _ => format!(
            "향후 강수 예측 (mm, RN1) — 발표 {} 기준",
            f.tmfc.format("%m/%d %H:%M")
        ),
    };
    if let Some(m) = &miss {
        title += &format!("  |  {m} — 직접 확인");
    }
    let ncol = head.len() as f32;
    let figw = (1.6 + 0.85 * ncol).max(6.0);
    let figh = 1.3 + 0.30 * (body.len() + 1) as f32;
    mpl_table(&title, &head, &body, figw, figh, 3)
}

// ── 공용 그리기(휴대폰 화면 — CSS px × 배율) ───────────────────────────────

/// 둥근 네모 채우기(가장자리 부드럽게) · 알파
#[allow(clippy::too_many_arguments)]
fn rrect(c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, col: Rgb, a: f32) {
    let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    for y in y0.floor() as i32..y1.ceil() as i32 {
        for x in x0.floor() as i32..x1.ceil() as i32 {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let cov_x = ((px - x0 + 0.5).min(x1 - px + 0.5)).clamp(0.0, 1.0);
            let cov_y = ((py - y0 + 0.5).min(y1 - py + 0.5)).clamp(0.0, 1.0);
            let mut cov = cov_x * cov_y;
            let (cx, cy) = (px.clamp(x0 + r, x1 - r), py.clamp(y0 + r, y1 - r));
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            if d > r - 0.5 {
                cov *= (r + 0.5 - d).clamp(0.0, 1.0);
            }
            c.blend(x, y, col, a * cov);
        }
    }
}

/// 둥근 테두리(굵기 lw, 바깥으로)
#[allow(clippy::too_many_arguments)]
fn rring(c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, lw: f32, col: Rgb) {
    let (ro, ri) = (r + lw, r);
    for y in (y0 - lw).floor() as i32..(y1 + lw).ceil() as i32 {
        for x in (x0 - lw).floor() as i32..(x1 + lw).ceil() as i32 {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (cx, cy) = (px.clamp(x0 + r, x1 - r), py.clamp(y0 + r, y1 - r));
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            let cov = (ro + 0.5 - d).clamp(0.0, 1.0) * (d - ri + 0.5).clamp(0.0, 1.0);
            c.blend(x, y, col, cov);
        }
    }
}

/// 그림을 (x, y, w, h) 에 늘려 붙이고 둥근 모서리로 자른다
fn paste_round(c: &mut Canvas, im: &image::RgbImage, x0: f32, y0: f32, w: f32, h: f32, r: f32) {
    let rs = image::imageops::resize(
        im,
        w.round() as u32,
        h.round() as u32,
        image::imageops::FilterType::CatmullRom,
    );
    for (ix, iy, p) in rs.enumerate_pixels() {
        let (x, y) = (x0.round() as i32 + ix as i32, y0.round() as i32 + iy as i32);
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let (cx, cy) = (px.clamp(x0 + r, x0 + w - r), py.clamp(y0 + r, y0 + h - r));
        let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
        c.blend(x, y, p.0, (r + 0.5 - d).clamp(0.0, 1.0));
    }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|k| (a[k] as f32 * t + b[k] as f32 * (1.0 - t)).round() as u8)
}

// ── 움짤 ──────────────────────────────────────────────────────────────────

const VSRT_LEGEND: [(f64, &str); 29] = [
    (0.1, "#FFEA6E"),
    (0.2, "#FFDC1F"),
    (0.4, "#F9CD00"),
    (0.6, "#E0B900"),
    (0.8, "#CCAA00"),
    (1.0, "#69FC69"),
    (1.5, "#1EF31E"),
    (2.0, "#00D500"),
    (3.0, "#00A400"),
    (4.0, "#008000"),
    (5.0, "#87D9FF"),
    (6.0, "#3EC1FF"),
    (7.0, "#07ABFF"),
    (8.0, "#008DDE"),
    (9.0, "#0077B3"),
    (10.0, "#B3B4DE"),
    (12.0, "#8081C7"),
    (15.0, "#4C4EB1"),
    (18.0, "#1F219D"),
    (20.0, "#000390"),
    (25.0, "#DA87FF"),
    (30.0, "#C23EFF"),
    (40.0, "#AD07FF"),
    (50.0, "#9200E4"),
    (60.0, "#7F00BF"),
    (70.0, "#FA8585"),
    (80.0, "#F63E3E"),
    (90.0, "#EE0B0B"),
    (1e9, "#333333"),
];
/// QPF 색상표(config.QPF_LEGEND[1:] + 캡) — 분포도와 다른 색
const QPF_LEGEND: [(f64, &str); 30] = [
    (0.1, "#FCFBC7"),
    (0.2, "#FAF39B"),
    (0.4, "#F7E96E"),
    (0.6, "#F4D64A"),
    (0.8, "#EFB733"),
    (1.0, "#A6D96A"),
    (1.5, "#77C24A"),
    (2.0, "#49B14C"),
    (3.0, "#2E9B3A"),
    (4.0, "#84D0EC"),
    (5.0, "#54B7E9"),
    (6.0, "#3D95E1"),
    (7.0, "#2F79D7"),
    (8.0, "#2462C7"),
    (9.0, "#1E51B6"),
    (10.0, "#9296CC"),
    (12.0, "#7270C5"),
    (14.0, "#4C46A8"),
    (16.0, "#6C41A8"),
    (18.0, "#8C41AE"),
    (20.0, "#A841A8"),
    (25.0, "#C451A4"),
    (30.0, "#D95EA0"),
    (40.0, "#E35374"),
    (50.0, "#E43E3E"),
    (60.0, "#D02B2B"),
    (70.0, "#B22020"),
    (80.0, "#901A1A"),
    (90.0, "#701212"),
    (1e9, "#1A1A1A"),
];
const VSRT_CROP: [f32; 4] = [430.0, 985.0, 660.0, 1155.0];
/// QPF 기본 경남 프레임(ref835) — qpf._qpf_crop_box(): 중심 (498, 478) ± (83, 116)
const QPF_CROP: [f32; 4] = [415.0, 362.0, 581.0, 594.0];

/// 값 → 그 소스 지도 색(그 값 이하에서 가장 큰 단계, 90 초과는 검정 캡) — rain_gif.지도색
fn map_color(v: f64, lg: &[(f64, &str)]) -> Option<Rgb> {
    if v <= 0.0 {
        return None;
    }
    let (steps, cap) = lg.split_at(lg.len() - 1);
    if v > steps[steps.len() - 1].0 {
        return Some(hex(cap[0].1));
    }
    let mut c = steps[0].1;
    for (lab, col) in steps {
        if v >= *lab {
            c = col;
        }
    }
    Some(hex(c))
}
fn ink_on(c: Rgb) -> Rgb {
    if 0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32 > 150.0 {
        hex("#111111")
    } else {
        WHITE
    }
}

/// 이름 시각 — 발표 다음 정시 + (k-1)(combo.정시)
fn on_hour(tmfc: NaiveDateTime, k: i64) -> NaiveDateTime {
    tmfc.with_minute(0).unwrap() + Duration::hours(k)
}

/// 지도 한 장(경남 크롭) — vsrt_img.fetch_vsrt_gyeongnam(분포도, ref901) · qpf.fetch_qpf_gyeongnam(QPF, ref835).
/// t = 그 시각, ef = 발표로부터 분(QPF 만 씀)
fn src_map(
    ctx: &mut Ctx,
    a: &GifArgs,
    tmfc: NaiveDateTime,
    t: NaiveDateTime,
    ef: i64,
) -> Option<image::RgbImage> {
    let (url, refw) = if a.vsrt() {
        (
            format!(
                "https://apihub-pub.kma.go.kr/api/typ03/cgi/dfs/nph-dfs_vsrt_ana2?data0=GEMD&data1=RN1&tm_fc={}&tm_ef={}&dtm=H0&map=G1&mask=M&color=E&size=900&effect=GTL&overlay=S&zoom_rate=2&zoom_level=0&zoom_x=0000000&zoom_y=0000000&auto_man=m&mode=I&rand=1&authKey=",
                tmfc.format("%Y%m%d%H%M"),
                t.format("%Y%m%d%H%M")
            ),
            901.0,
        )
    } else {
        (
            format!(
                "https://apihub-pub.kma.go.kr/api/typ03/cgi/dfs/nph-qpf_ana_img?eva=1&tm={}&qpf={}&ef={ef}&map=HR&grid=2&legend=1&size=800&zoom_level=0&zoom_x=0000000&zoom_y=0000000&stn=108&x1=470&y1=575&authKey=",
                tmfc.format("%Y%m%d%H%M"),
                a.source
                    .rsplit('_')
                    .next()
                    .filter(|x| !x.is_empty())
                    .unwrap_or("B")
            ),
            835.0,
        )
    };
    for _ in 0..2 {
        if let Ok(b) = ctx.fetch.get(&url) {
            if !jaenan_core::natural::is_image(&b) {
                if a.vsrt() {
                    return None;
                }
                continue; // QPF 는 이미지 아니면 한 번 더(fetch_qpf_gyeongnam)
            }
            let im = image::load_from_memory(&b).ok()?.to_rgb8();
            let s = im.width() as f32 / refw;
            let [x0, y0, x1, y1] = a.crop.map(|v| v * s);
            let (cx, cy, hw, hh) = (
                (x0 + x1) / 2.0,
                (y0 + y1) / 2.0,
                (x1 - x0) / 2.0,
                (y1 - y0) / 2.0,
            );
            let (a, b2, c2, d) = (
                (cx - hw) as u32,
                (cy - hh) as u32,
                (cx + hw) as u32,
                (cy + hh) as u32,
            );
            return Some(image::imageops::crop_imm(&im, a, b2, c2 - a, d - b2).to_image());
        }
    }
    None
}

struct GifRow {
    name: String,
    sub: String,
    /// 시간마다 값 — 못 받은 시간은 None
    hours: Vec<Option<f64>>,
    tot: f64,
}

/// 움짤 옵션 — rain_gif.옵션(gif_* · 빠진 것은 기본값) + 고른 크롭 박스(rain_gif.범위)
pub struct GifArgs {
    /// vsrt 분포도 | qpf_B 융합 | qpf_M 레이더외삽 | qpf_K 모델
    pub source: String,
    /// QPF 간격(분, 10 이상) — 분포도는 언제나 1시간
    pub interval: i64,
    /// 몇 시간 앞까지(1~6) — 표 칸 수도
    pub hours: i64,
    /// 지도 크롭 박스(소스 좌표계 — 분포도 ref901 · QPF ref835)
    pub crop: [f32; 4],
    /// 표를 시군 단위로(아니면 읍면동)
    pub sigun: bool,
    /// 표 줄 수(3~20)
    pub rows: usize,
    pub dark: bool,
    /// 한 장에 머무는 초(마지막 장은 두 배)
    pub sec: f64,
    /// 폭 px(720 · 1080)
    pub width: u32,
}
impl GifArgs {
    pub fn from_prefs(p: &Prefs) -> Self {
        let source = ps(p, "gif_source", "vsrt");
        let vsrt = source.starts_with("vsrt");
        // 파이썬 `int(x or d)` — 0 · 빈 값은 기본값
        let or = |k: &str, d: f64| match pf(p, k, d) {
            0.0 => d,
            x => x,
        };
        let pbox = |k: &str| {
            let a: Vec<f32> = p
                .get(k)?
                .as_array()?
                .iter()
                .filter_map(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()))
                .map(|v| v as f32)
                .collect();
            <[f32; 4]>::try_from(a).ok()
        };
        let def = if vsrt { VSRT_CROP } else { QPF_CROP };
        let crop = match ps(p, "gif_crop", "gn").as_str() {
            "em" => pbox(if vsrt { "vsrt_box" } else { "qpf_box" }),
            "own" => pbox(if vsrt { "gif_vsrt_box" } else { "gif_qpf_box" }),
            _ => None,
        }
        .unwrap_or(def);
        Self {
            interval: (or("gif_interval", 30.0) as i64).max(10),
            hours: (or("gif_hours", 6.0) as i64).clamp(1, 6),
            crop,
            sigun: ps(p, "gif_unit", "emd") == "sigun",
            rows: (or("gif_rows", 10.0) as i64).clamp(3, 20) as usize,
            dark: ps(p, "gif_theme", "light") == "dark",
            sec: or("gif_sec", 1.0),
            width: if or("gif_width", 720.0) as i64 == 1080 {
                1080
            } else {
                720
            },
            source,
        }
    }
    fn vsrt(&self) -> bool {
        self.source.starts_with("vsrt")
    }
    fn legend(&self) -> &'static [(f64, &'static str)] {
        if self.vsrt() {
            &VSRT_LEGEND
        } else {
            &QPF_LEGEND
        }
    }
    fn source_name(&self) -> &str {
        match self.source.as_str() {
            "qpf_B" => "QPF 융합",
            "qpf_M" => "QPF 레이더외삽",
            "qpf_K" => "QPF 모델",
            s if s.starts_with("vsrt") => "초단기예보 분포도",
            s => s,
        }
    }
    /// 지도 장 시각들 (시각, 발표로부터 분) — 분포도는 발표 다음 정시부터 1시간씩, QPF 는 발표 + 간격씩(rain_gif.장수)
    fn frame_times(&self, tmfc: NaiveDateTime) -> Vec<(NaiveDateTime, i64)> {
        if self.vsrt() {
            (0..self.hours)
                .map(|k| on_hour(tmfc, 1 + k))
                .map(|t| (t, (t - tmfc).num_minutes()))
                .collect()
        } else {
            (self.interval..=self.hours * 60)
                .step_by(self.interval as usize)
                .map(|ef| (tmfc + Duration::minutes(ef), ef))
                .collect()
        }
    }
}

/// 움짤 — 기본 옵션(초단기예보 분포도, 앞으로 6시간, 읍면동 10줄, 720px, 장마다 1초 · 마지막 2초). (파일 이름, GIF)
pub fn gif(ctx: &mut Ctx, root: &Path) -> Result<(String, Vec<u8>), String> {
    gif_with(ctx, root, &Prefs::new())
}

/// 못 받은 시각의 지도 자리 — 흰 바탕에 빨간 글
fn lost_map(t: NaiveDateTime, w: u32, h: u32) -> image::RgbImage {
    let mut c = Canvas::new(w, h);
    let (fw, fh) = (w as f32, h as f32);
    c.fill(0.0, 0.0, fw, fh, WHITE, 1.0);
    c.text(
        &format!("{} 지도를 받지 못함", hm(t)),
        fw / 2.0,
        fh / 2.0,
        fw / 24.0,
        true,
        pal(false).red,
        H::Center,
        V::Center,
    );
    c.img
}

/// 움짤 — 지도 여러 장 + 예측 표, 긴급보고서 설정 [움짤] 탭(gif_*)대로. (파일 이름, GIF)
pub fn gif_with(ctx: &mut Ctx, root: &Path, p: &Prefs) -> Result<(String, Vec<u8>), String> {
    let a = GifArgs::from_prefs(p);
    let hours = a.hours;
    let f = emergency::forecast_table(ctx, root, 60, hours as f64, ctx.now)
        .ok_or(emergency::FC_NONE)?;
    f.note_missed();
    let tmfc = f.tmfc;
    let maps: Vec<(NaiveDateTime, Option<image::RgbImage>)> = a
        .frame_times(tmfc)
        .into_iter()
        .map(|(t, ef)| (t, src_map(ctx, &a, tmfc, t, ef)))
        .collect();
    let Some((w, h)) = maps
        .iter()
        .find_map(|x| x.1.as_ref())
        .map(|im| im.dimensions())
    else {
        return Err("지도를 한 장도 받지 못했습니다".into());
    };
    let lost: Vec<NaiveDateTime> = maps.iter().filter(|x| x.1.is_none()).map(|x| x.0).collect();
    if !lost.is_empty() {
        jaenan_core::temps::push_note(format!(
            "움짤 지도 {}장 중 {}장({})을 받지 못함 — 그 장에는 지도 대신 그렇게 적었다. 직접 확인해 주세요",
            maps.len(),
            lost.len(),
            lost.iter().map(|t| hm(*t)).collect::<Vec<_>>().join(" · ")
        ));
    }
    // 못 받은 시각을 건너뛰면 그때 비가 없던 것처럼 이어진다 — 지도 자리에 글만 적은 장을 넣는다
    let frames: Vec<(NaiveDateTime, image::RgbImage)> = maps
        .into_iter()
        .map(|(t, im)| (t, im.unwrap_or_else(|| lost_map(t, w, h))))
        .collect();
    // 표 줄 — 같은 (시군, 읍면동) 은 시간마다 큰 값, 누적 많은 순
    let mut rows = gif_rows(emd_leads(&f), a.sigun);
    rows.truncate(a.rows);
    let n = frames.len();
    let mut buf = vec![];
    {
        let mut enc = image::codecs::gif::GifEncoder::new_with_speed(&mut buf, 10);
        enc.set_repeat(image::codecs::gif::Repeat::Infinite)
            .map_err(|e| e.to_string())?;
        for i in 0..n {
            let im = gif_frame(&a, &frames, i, tmfc, hours, &rows, f.missed.len());
            let ms = ((a.sec * 1000.0) as u32) * if i + 1 == n { 2 } else { 1 };
            let rgba = image::DynamicImage::ImageRgb8(im).to_rgba8();
            enc.encode_frame(image::Frame::from_parts(
                rgba,
                0,
                0,
                image::Delay::from_numer_denom_ms(ms, 1),
            ))
            .map_err(|e| e.to_string())?;
        }
    }
    Ok((format!("rain_gif_{}.gif", tmfc.format("%Y%m%d%H%M")), buf))
}

/// 읍면동 하나의 시간마다 예측 ((시군, 읍면동), [값]) — 못 받은 시간은 None
type Lead = ((String, String), Vec<Option<f64>>);

/// 시간마다 큰 값 — 한쪽을 못 받았으면 받은 쪽, 둘 다면 None(못 받음)
fn hour_max(a: &[Option<f64>], b: &[Option<f64>]) -> Vec<Option<f64>> {
    a.iter()
        .zip(b)
        .map(|(a, b)| match (a, b) {
            (Some(a), Some(b)) => Some(a.max(*b)),
            _ => a.or(*b),
        })
        .collect()
}
/// 받은 시간의 합
fn hour_sum(v: &[Option<f64>]) -> f64 {
    v.iter().flatten().sum()
}
/// 같은 (시군, 읍면동) 은 하나로 — 시간마다 큰 값
fn emd_leads(f: &Forecast) -> Vec<Lead> {
    let mut lead: Vec<Lead> = vec![];
    for p in &f.points {
        match lead.iter_mut().find(|x| x.0.0 == p.0 && x.0.1 == p.1) {
            Some(x) => x.1 = hour_max(&x.1, &p.2),
            None => lead.push(((p.0.clone(), p.1.clone()), p.2.clone())),
        }
    }
    lead
}

/// 표 줄 — 읍면동(그대로) 또는 시군(시간마다 그 시군 읍면동 최댓값, 누적은 최다 읍면동). 누적 · 최대 시우량 큰 순(rain_gif.줄들)
fn gif_rows(lead: Vec<Lead>, sigun: bool) -> Vec<GifRow> {
    let mut rows: Vec<GifRow> = if sigun {
        #[allow(clippy::type_complexity)]
        let mut by: Vec<(String, Vec<Option<f64>>, f64, String, usize)> = vec![];
        for ((sg, emd), v) in lead {
            let i = by.iter().position(|b| b.0 == sg).unwrap_or_else(|| {
                by.push((sg.clone(), vec![None; v.len()], 0.0, String::new(), 0));
                by.len() - 1
            });
            let b = &mut by[i];
            b.1 = hour_max(&b.1, &v);
            let s = hour_sum(&v);
            if s > b.2 {
                (b.2, b.3) = (s, emd);
            }
            b.4 += (s > 0.0) as usize;
        }
        by.into_iter()
            .filter(|b| b.2 > 0.0)
            .map(|(sg, h, tot, emd, n)| GifRow {
                name: sg,
                sub: format!(
                    "{emd} 최다{}",
                    if n > 1 {
                        format!(" 외 {}", n - 1)
                    } else {
                        String::new()
                    }
                ),
                hours: h,
                tot,
            })
            .collect()
    } else {
        lead.into_iter()
            .filter(|x| hour_sum(&x.1) > 0.0)
            .map(|((sg, emd), v)| GifRow {
                name: emd,
                sub: sg,
                tot: hour_sum(&v),
                hours: v,
            })
            .collect()
    };
    let peak = |v: &[Option<f64>]| v.iter().flatten().cloned().fold(0.0, f64::max);
    let order = |n: &str| {
        jaenan_core::SIGUN
            .iter()
            .position(|s| *s == n)
            .unwrap_or(99)
    };
    rows.sort_by(|a, b| {
        b.tot
            .partial_cmp(&a.tot)
            .unwrap()
            .then(peak(&b.hours).partial_cmp(&peak(&a.hours)).unwrap())
            .then(order(&a.name).cmp(&order(&b.name)))
    });
    rows
}

#[cfg(test)]
mod gif_tests {
    use super::*;
    use serde_json::json;

    fn args(v: serde_json::Value) -> GifArgs {
        GifArgs::from_prefs(v.as_object().unwrap())
    }

    #[test]
    fn options_and_frames() {
        let tmfc = chrono::NaiveDate::from_ymd_opt(2026, 11, 26)
            .unwrap()
            .and_hms_opt(16, 40, 0)
            .unwrap();
        // 기본 — 분포도 6장(17 ~ 22시), 경남 박스, 10줄 · 720 · 1초
        let d = args(json!({}));
        assert_eq!(
            (d.hours, d.rows, d.width, d.sec, d.dark, d.sigun, d.crop),
            (6, 10, 720, 1.0, false, false, VSRT_CROP)
        );
        let f = d.frame_times(tmfc);
        assert_eq!(
            (f.len(), f[0].0.hour(), f[0].1, f[5].0.hour()),
            (6, 17, 20, 22)
        );
        // QPF 1시간 30분 → +30 · +60, 문자열 값 · 범위 밖은 자르고, 0 은 기본값
        let q = args(
            json!({"gif_source": "qpf_M", "gif_hours": "1", "gif_interval": 30, "gif_rows": 50, "gif_sec": 0, "gif_width": 1080, "gif_theme": "dark", "gif_unit": "sigun"}),
        );
        assert_eq!(
            q.frame_times(tmfc).iter().map(|x| x.1).collect::<Vec<_>>(),
            vec![30, 60]
        );
        assert_eq!(
            (
                q.rows,
                q.sec,
                q.width,
                q.dark,
                q.sigun,
                q.crop,
                q.source_name()
            ),
            (20, 1.0, 1080, true, true, QPF_CROP, "QPF 레이더외삽")
        );
        assert_eq!(
            args(json!({"gif_source": "qpf_B", "gif_hours": 6, "gif_interval": 10}))
                .frame_times(tmfc)
                .len(),
            36
        );
        // 크롭 — em 은 긴급보고서 범위(소스별), own 은 움짤 전용, 없으면 기본
        let p = json!({"gif_crop": "em", "vsrt_box": [1, 2, 300, 400], "qpf_box": [5, 6, 70, 80], "gif_vsrt_box": [9, 9, 99, 99]});
        assert_eq!(args(p.clone()).crop, [1.0, 2.0, 300.0, 400.0]);
        let mut o = p.clone();
        o["gif_crop"] = json!("own");
        assert_eq!(args(o.clone()).crop, [9.0, 9.0, 99.0, 99.0]);
        o["gif_source"] = json!("qpf_B");
        assert_eq!(args(o).crop, QPF_CROP);
        // 색 — 소스별 색상표, 90 넘으면 캡
        assert_eq!(map_color(0.5, &QPF_LEGEND), Some(hex("#F7E96E")));
        assert_eq!(map_color(95.0, &QPF_LEGEND), Some(hex("#1A1A1A")));
        assert_eq!(map_color(95.0, &VSRT_LEGEND), Some(hex("#333333")));
        assert_eq!(map_color(0.0, &VSRT_LEGEND), None);
    }

    #[test]
    fn sigun_rows() {
        let l = |sg: &str, emd: &str, v: Vec<f64>| {
            let v = v.into_iter().map(Some).collect::<Vec<_>>();
            ((sg.to_string(), emd.to_string()), v)
        };
        let lead = vec![
            l("진주", "가", vec![1.0, 0.0]),
            l("진주", "나", vec![0.0, 3.0]),
            l("창원", "다", vec![3.0, 0.0]),
            l("밀양", "라", vec![0.0, 0.0]),
        ];
        let r = gif_rows(lead, true);
        // 진주 · 창원 누적 3 · 최대 3 같음 → 시군 차례(창원 먼저), 밀양은 비 없음
        assert_eq!(
            r.iter()
                .map(|x| (x.name.as_str(), x.sub.as_str()))
                .collect::<Vec<_>>(),
            vec![("창원", "다 최다"), ("진주", "나 최다 외 1")]
        );
        assert_eq!(r[1].hours, vec![Some(1.0), Some(3.0)]);
        // 못 받은 시간 — 한 곳이라도 받았으면 그 값, 모두 못 받았으면 None(0 이 아니다)
        let e = |s: &str| ("진주".to_string(), s.to_string());
        let r = gif_rows(
            vec![
                (e("가"), vec![Some(1.0), None, None]),
                (e("나"), vec![Some(0.0), Some(2.0), None]),
            ],
            true,
        );
        assert_eq!(r[0].hours, vec![Some(1.0), Some(2.0), None]);
        assert_eq!(r[0].tot, 2.0);
    }
}

/// miss = 예측을 못 받은 시간 수(표 칸 '못 받음' · 누적 '이상')
fn gif_frame(
    a: &GifArgs,
    frames: &[(NaiveDateTime, image::RgbImage)],
    i: usize,
    tmfc: NaiveDateTime,
    hn: i64,
    rows: &[GifRow],
    miss: usize,
) -> image::RgbImage {
    let s = a.width as f32 / 540.0; // CSS 540px → 720 · 1080px
    let p = pal(a.dark); // combo_render._색 — acc = h1
    let (bg, card, fg, dim, line, acc) = (p.bg, p.card, p.fg, p.dim, p.line, p.h1);
    let (vsrt, lg, src_name) = (a.vsrt(), a.legend(), a.source_name());
    let unit = if a.sigun { "시군" } else { "읍면동" };
    let (t, im) = &frames[i];
    let k = (0..hn).find(|j| {
        let a = on_hour(tmfc, j + 1);
        a <= *t && *t < a + Duration::hours(1)
    });
    // 높이(CSS) — 머리 30.7 · 지도 · 범례 · 표(머리 21 + 줄 27씩) · 점 · 아래 여백
    let map_h = 508.0 * im.height() as f32 / im.width() as f32;
    let map_top = 18.0 + 30.7 + 10.0;
    let lg_top = map_top + map_h + 8.0;
    let card_top = lg_top + 8.0 + 2.0 + 10.3 + 10.0;
    let head_top = card_top + 10.0 + 17.0 + 6.0;
    let rows_top = head_top + 21.0 + 3.0;
    let card_bot = if rows.is_empty() {
        head_top + 40.0 + 8.0
    } else {
        rows_top + rows.len() as f32 * 27.0 - 3.0 + 8.0
    };
    let total = card_bot + 10.0 + 6.0 + 13.5; // 점 아래 여백 14 — 브라우저 실측(834 → 1112px)에 맞춘 값
    let mut c = Canvas::new(a.width, (total * s).round() as u32);
    let (cw0, ch0) = (c.img.width() as f32, c.img.height() as f32);
    c.fill(0.0, 0.0, cw0, ch0, bg, 1.0);
    let x = |v: f32| v * s;
    // 머리
    c.text(
        &format!("경남 강수 예측 {hn}시간"),
        x(20.0),
        x(18.0 + 13.0),
        x(24.0),
        true,
        fg,
        H::Left,
        V::Center,
    );
    c.text(
        &format!(
            "{src_name} · 초단기예측 {} 발표",
            tmfc.format("%m.%d %H:%M")
        ),
        x(520.0),
        x(19.0 + 7.4),
        x(11.0),
        false,
        dim,
        H::Right,
        V::Center,
    );
    c.text(
        "1시간 강수량(mm)",
        x(520.0),
        x(19.0 + 7.4 + 14.85),
        x(11.0),
        false,
        dim,
        H::Right,
        V::Center,
    );
    // 지도 + 시각 알약
    rrect(
        &mut c,
        x(16.0),
        x(map_top),
        x(524.0),
        x(map_top + map_h),
        x(16.0),
        hex("#eeeeee"),
        1.0,
    );
    paste_round(&mut c, im, x(16.0), x(map_top), x(508.0), x(map_h), x(16.0));
    let min = (*t - tmfc).num_minutes();
    let (big, small) = if vsrt {
        (
            format!("{}시", t.hour()),
            format!(
                "{}~{} · +{min}분",
                t.format("%H:%M"),
                (*t + Duration::hours(1)).format("%H:%M")
            ),
        )
    } else {
        (
            t.format("%H:%M").to_string(),
            format!("{src_name} · +{min}분"),
        )
    };
    let pw = c
        .width(&big, x(26.0), true)
        .max(c.width(&small, x(10.5), false))
        / s
        + 24.0;
    let (pr, pt0) = (524.0 - 10.0, map_top + 10.0);
    rrect(
        &mut c,
        x(pr - pw),
        x(pt0),
        x(pr),
        x(pt0 + 7.0 + 26.0 + 4.0 + 12.0 + 6.0),
        x(14.0),
        [20, 20, 24],
        0.82,
    );
    c.text(
        &big,
        x(pr - 12.0),
        x(pt0 + 7.0 + 13.0),
        x(26.0),
        true,
        WHITE,
        H::Right,
        V::Center,
    );
    c.text(
        &small,
        x(pr - 12.0),
        x(pt0 + 7.0 + 26.0 + 4.0 + 6.0),
        x(10.5),
        false,
        hex("#c7c7cc"),
        H::Right,
        V::Center,
    );
    // 범례 띠 · 눈금
    let em_w = c.width("mm/h", x(9.5), true) / s;
    let (bx0, bx1) = (18.0, 522.0 - em_w - 6.0);
    let lw = (bx1 - bx0) / lg.len() as f32;
    let shown = [0.1, 1.0, 5.0, 10.0, 20.0, 30.0, 50.0, 70.0];
    for (j, (lab, col)) in lg.iter().enumerate() {
        let xa = bx0 + j as f32 * lw;
        c.fill(x(xa), x(lg_top), x(xa + lw), x(lg_top + 8.0), hex(col), 1.0);
        if shown.contains(lab) {
            let txt = if *lab == 0.1 {
                "0.1".to_string()
            } else {
                format!("{lab:.0}")
            };
            c.text(
                &txt,
                x(xa),
                x(lg_top + 10.0 + 5.0),
                x(9.0),
                false,
                dim,
                H::Left,
                V::Center,
            );
        }
    }
    c.text(
        "mm/h",
        x(522.0),
        x(lg_top + 9.0),
        x(9.5),
        true,
        dim,
        H::Right,
        V::Center,
    );
    // 표 카드
    rrect(
        &mut c,
        x(16.0),
        x(card_top),
        x(524.0),
        x(card_bot),
        x(18.0),
        card,
        1.0,
    );
    c.text(
        &format!("{unit} 예측 · 누적 많은 순"),
        x(28.0),
        x(card_top + 10.0 + 8.5),
        x(14.5),
        true,
        fg,
        H::Left,
        V::Center,
    );
    let lost = format!("{hn}시간 중 {miss}시간 예측을 받지 못함 — 직접 확인");
    c.text(
        if miss > 0 {
            &lost
        } else if vsrt {
            "칸 색 = 지도 색"
        } else {
            "칸 색 = 지도 색상표 · 표는 초단기예측(지도와 다른 모델)"
        },
        x(512.0),
        x(card_top + 10.0 + 10.0),
        x(10.0),
        false,
        if miss > 0 { p.red } else { dim },
        H::Right,
        V::Center,
    );
    // 칸 자리: 18px · 1fr · 40px×H · 44px, 사이 3px (안쪽 폭 484)
    let fr = 484.0 - 18.0 - 40.0 * hn as f32 - 44.0 - 3.0 * (hn as f32 + 2.0);
    let x_i = 28.0;
    let x_nm = x_i + 18.0 + 3.0;
    let x_h = |j: i64| x_nm + fr + 3.0 + j as f32 * 43.0;
    let x_s = x_h(hn);
    if rows.is_empty() {
        c.text(
            &if miss > 0 {
                format!("받은 {}시간에는 비 예측이 없습니다", hn - miss as i64)
            } else {
                format!("앞으로 {hn}시간 비 예측이 없습니다")
            },
            x(30.0),
            x(head_top + 20.0),
            x(12.5),
            false,
            dim,
            H::Left,
            V::Center,
        );
    } else {
        c.text(
            unit,
            x(x_nm),
            x(head_top + 10.5),
            x(10.5),
            true,
            dim,
            H::Left,
            V::Center,
        );
        for j in 0..hn {
            let on = Some(j) == k;
            if on {
                rrect(
                    &mut c,
                    x(x_h(j)),
                    x(head_top),
                    x(x_h(j) + 40.0),
                    x(head_top + 21.0),
                    x(7.0),
                    acc,
                    1.0,
                );
            }
            c.text(
                &format!("{}시", on_hour(tmfc, j + 1).hour()),
                x(x_h(j) + 20.0),
                x(head_top + 10.5),
                x(10.5),
                true,
                if on { WHITE } else { dim },
                H::Center,
                V::Center,
            );
        }
        c.text(
            if a.sigun { "최다 누적" } else { "누적" },
            x(x_s + 44.0),
            x(head_top + 10.5),
            x(10.5),
            true,
            dim,
            H::Right,
            V::Center,
        );
        for (ri, r) in rows.iter().enumerate() {
            let y = rows_top + ri as f32 * 27.0;
            let cy = y + 12.0;
            c.text(
                &(ri + 1).to_string(),
                x(x_i + 9.0),
                x(cy),
                x(11.0),
                true,
                dim,
                H::Center,
                V::Center,
            );
            let hour = |j: i64| r.hours.get(j as usize).copied().flatten();
            let now = k.is_some_and(|k| hour(k).is_some_and(|v| v > 0.0));
            let nw = c.width(&r.name, x(13.0), true);
            c.text(
                &r.name,
                x(x_nm),
                x(cy),
                x(13.0),
                true,
                if now { acc } else { fg },
                H::Left,
                V::Center,
            );
            c.text(
                &r.sub,
                x(x_nm) + nw + x(3.0),
                x(cy + 1.0),
                x(10.0),
                false,
                dim,
                H::Left,
                V::Center,
            );
            for j in 0..hn {
                let v = hour(j);
                let on = Some(j) == k;
                let (xa, xb) = (x(x_h(j)), x(x_h(j) + 40.0));
                match v.and_then(|v| map_color(v, lg)) {
                    Some(col) => {
                        let al = if on { 1.0 } else { 0.35 };
                        rrect(&mut c, xa, x(y), xb, x(y + 24.0), x(6.0), col, al);
                        let ink = if on {
                            ink_on(col)
                        } else {
                            mix(ink_on(col), mix(col, card, 0.35), 0.35)
                        };
                        c.text(
                            &format!("{}", jaenan_core::short::py_round(v.unwrap_or(0.0))),
                            (xa + xb) / 2.0,
                            x(cy),
                            x(11.5),
                            true,
                            ink,
                            H::Center,
                            V::Center,
                        );
                    }
                    None => {
                        let ink = if on { dim } else { mix(dim, card, 0.35) };
                        let (t, sz, ink) = match v {
                            Some(_) => ("·", 11.5, ink),
                            None => ("못 받음", 9.0, dim),
                        };
                        c.text(
                            t,
                            (xa + xb) / 2.0,
                            x(cy),
                            x(sz),
                            false,
                            ink,
                            H::Center,
                            V::Center,
                        );
                    }
                }
                if on {
                    rring(&mut c, xa, x(y), xb, x(y + 24.0), x(6.0), x(2.0), acc);
                }
            }
            let tot = jaenan_core::short::py_round(r.tot);
            let (tot, sz) = if miss > 0 {
                (format!("{tot} 이상"), 11.0)
            } else {
                (tot.to_string(), 14.0)
            };
            c.text(
                &tot,
                x(x_s + 44.0),
                x(cy),
                x(sz),
                true,
                fg,
                H::Right,
                V::Center,
            );
        }
    }
    // 점(장 차례)
    let dn = frames.len() as f32;
    let dw = 6.0 * (dn - 1.0) + 18.0 + 5.0 * (dn - 1.0);
    let mut dx = 270.0 - dw / 2.0;
    let dy = card_bot + 10.0;
    for j in 0..frames.len() {
        let w = if j == i { 18.0 } else { 6.0 };
        rrect(
            &mut c,
            x(dx),
            x(dy),
            x(dx + w),
            x(dy + 6.0),
            x(3.0),
            if j == i { acc } else { line },
            1.0,
        );
        dx += w + 5.0;
    }
    c.img
}

// ── 종합 ──────────────────────────────────────────────────────────────────
//
// 서버판은 HTML 을 짜서 크로미움으로 찍는다(540×1170 CSS × 2). 여기서는 같은 자리에 직접 그린다 —
// 블록 위치는 서버판 그림을 재서(px, 2배) 맞췄다. 옵션은 emergency_prefs.json 의 combo_*(emergency/combo.py 기본값).
// 줄 고르기(pick)는 combo.줄세우기, 화면 나누기(split)는 combo_render.나누기 — 높이는 브라우저로 재는 대신 줄 모양마다 정한 값.

/// combo.기본값 — 빠진 값은 파이썬과 같다
#[derive(Clone, Debug)]
pub struct ComboArgs {
    /// sigun 시군별 | sigun_daw 시군별 N개소 | daw 다우지점 순위
    pub unit: String,
    /// 시군 한 줄의 값 — 대표 관측소(rep)인가(아니면 시군 안 최다 지점)
    pub sigun_rep: bool,
    pub sub_n: usize,
    pub per_sigun: usize,
    /// 0 = 화면에 꽉 차게
    pub daw_n: usize,
    /// all | top | wet
    pub scope: String,
    pub top_n: usize,
    pub wet_mm: f64,
    /// 도 표준 순서(아니면 많은 순)
    pub fixed: bool,
    /// total | total_fc | h1
    pub rank_by: String,
    /// hours | today | days | since
    pub period: String,
    pub hours: u32,
    pub days: i64,
    pub since: String,
    /// 0 | 1 | 3 | 6
    pub fc_hours: u32,
    pub m15: bool,
    pub rep_always: bool,
    pub fc_n: usize,
    pub pages: u32,
    pub dark: bool,
}
impl ComboArgs {
    pub fn from_prefs(p: &Prefs) -> Self {
        let d = Self::default();
        let n = |k: &str, v: usize| pf(p, k, v as f64).max(0.0) as usize;
        Self {
            unit: ps(p, "combo_unit", &d.unit),
            sigun_rep: ps(p, "combo_sigun_value", "max") == "rep",
            sub_n: n("combo_sub_n", d.sub_n),
            per_sigun: n("combo_per_sigun", d.per_sigun),
            daw_n: if pb(p, "combo_daw_auto", false) {
                0
            } else {
                n("combo_daw_n", d.daw_n)
            },
            scope: ps(p, "combo_scope", &d.scope),
            top_n: n("combo_top_n", d.top_n),
            wet_mm: pf(p, "combo_wet_mm", d.wet_mm),
            fixed: ps(p, "combo_order", "rank") == "fixed",
            rank_by: ps(p, "combo_rank_by", &d.rank_by),
            period: ps(p, "combo_period", &d.period),
            hours: pf(p, "combo_hours", 6.0).max(1.0) as u32,
            days: pf(p, "combo_days", 2.0).max(1.0) as i64,
            since: ps(p, "combo_since", ""),
            fc_hours: pf(p, "combo_fc_hours", 6.0).clamp(0.0, 6.0) as u32,
            m15: pb(p, "combo_m15", true),
            rep_always: pb(p, "combo_rep_always", true),
            fc_n: n("combo_fc_n", d.fc_n),
            pages: if pf(p, "combo_pages", 1.0) >= 2.0 {
                2
            } else {
                1
            },
            dark: ps(p, "combo_theme", "light") == "dark",
        }
    }
}
impl Default for ComboArgs {
    fn default() -> Self {
        Self {
            unit: "sigun".into(),
            sigun_rep: false,
            sub_n: 2,
            per_sigun: 3,
            daw_n: 15,
            scope: "wet".into(),
            top_n: 8,
            wet_mm: 1.0,
            fixed: false,
            rank_by: "total".into(),
            period: "today".into(),
            hours: 6,
            days: 2,
            since: String::new(),
            fc_hours: 6,
            m15: true,
            rep_always: true,
            fc_n: 8,
            pages: 1,
            dark: false,
        }
    }
}

struct Pal {
    bg: Rgb,
    card: Rgb,
    fg: Rgb,
    dim: Rgb,
    line: Rgb,
    track: Rgb,
    past: Rgb,
    h1: Rgb,
    fc: Rgb,
    fca: Rgb,
    fcb: Rgb,
    red: Rgb,
    w: Rgb,
    a: Rgb,
    afg: Rgb,
    x: Rgb,
    rpb: Rgb,
    q: [Rgb; 4],
    qe: Rgb,
    q1fg: Rgb,
}
fn pal(dark: bool) -> Pal {
    let h = hex;
    if dark {
        Pal {
            bg: h("#000000"),
            card: h("#1c1c1e"),
            fg: h("#f5f5f7"),
            dim: h("#8e8e93"),
            line: h("#2c2c2e"),
            track: h("#2c2c2e"),
            past: h("#d1d1d6"),
            h1: h("#0a84ff"),
            fc: h("#bf9bff"),
            fca: h("#8f6ff0"),
            fcb: h("#4b3a85"),
            red: h("#ff453a"),
            w: h("#ff453a"),
            a: h("#3a2a10"),
            afg: h("#ffb340"),
            x: h("#b00020"),
            rpb: h("#48484a"),
            q: [h("#3b2f66"), h("#5a45a8"), h("#7d5cf0"), h("#a98bff")],
            qe: h("#2c2c2e"),
            q1fg: h("#d9ccff"),
        }
    } else {
        Pal {
            bg: h("#f2f2f7"),
            card: h("#ffffff"),
            fg: h("#1d1d1f"),
            dim: h("#86868b"),
            line: h("#f0f0f3"),
            track: h("#efeff2"),
            past: h("#3a3a3c"),
            h1: h("#007aff"),
            fc: h("#7d5cf0"),
            fca: h("#b9a8f7"),
            fcb: h("#e3dcfc"),
            red: h("#ff3b30"),
            w: h("#ff3b30"),
            a: h("#ffefd6"),
            afg: h("#c25e00"),
            x: h("#8e0000"),
            rpb: h("#d1d1d6"),
            q: [h("#e3dcfc"), h("#b9a8f7"), h("#7d5cf0"), h("#4b2bbf")],
            qe: h("#f4f4f6"),
            q1fg: h("#4b2bbf"),
        }
    }
}

/// combo_render.mm — 없음 '–', 0 은 '0', 100 넘으면 정수
fn cmm(v: Option<f64>, d: usize) -> String {
    match v {
        None => "–".into(),
        Some(0.0) => "0".into(),
        Some(x) if x < 100.0 => format!("{x:.d$}"),
        Some(x) => format!("{x:.0}"),
    }
}

/// 지점 하나(combo_data 의 stations) — h1 · m15 None = 모름, fc = 지점 자리 예상
#[derive(Clone, Debug)]
struct Stn {
    sigun: String,
    name: String,
    rep: bool,
    total: f64,
    h1: Option<f64>,
    m15: Option<f64>,
    fc: Option<f64>,
}

/// '지금까지' 한 줄 — 시군별(subs = 밑줄 지점) · 시군별 N개소(subs = 지점 줄) · 다우지점(subs 없음)
#[derive(Clone, Debug)]
struct CRow {
    sigun: String,
    name: String,
    rep: bool,
    total: f64,
    h1: Option<f64>,
    m15: Option<f64>,
    fc: Option<f64>,
    subs: Vec<CRow>,
}
impl From<&Stn> for CRow {
    fn from(s: &Stn) -> Self {
        CRow {
            sigun: s.sigun.clone(),
            name: s.name.clone(),
            rep: s.rep,
            total: s.total,
            h1: s.h1,
            m15: s.m15,
            fc: s.fc,
            subs: vec![],
        }
    }
}

/// combo._순위값
fn rank_key(r: &CRow, by: &str) -> (f64, f64) {
    let (t, h, f) = (r.total, r.h1.unwrap_or(0.0), r.fc.unwrap_or(0.0));
    match by {
        "h1" => (h, t),
        "total_fc" => (t + f, h),
        _ => (t, h),
    }
}

/// 많은 순 차례(같으면 원래 차례)
fn rank_order(rows: &[CRow], by: &str) -> Vec<usize> {
    let mut o: Vec<usize> = (0..rows.len()).collect();
    o.sort_by(|a, b| {
        rank_key(&rows[*b], by)
            .partial_cmp(&rank_key(&rows[*a], by))
            .unwrap()
    });
    o
}

/// combo.줄세우기 — 옵션대로 줄을 고른다 → (줄들, 범위에서 빠진 시군 [(시군, 값)])
fn pick(
    sts: &[Stn],
    fc_emd: &[((String, String), f64)],
    a: &ComboArgs,
) -> (Vec<CRow>, Vec<(String, f64)>) {
    let by = a.rank_by.as_str();
    if a.unit == "daw" {
        let all: Vec<CRow> = sts.iter().map(CRow::from).collect();
        let mut rows: Vec<CRow> = rank_order(&all, by)
            .into_iter()
            .map(|i| all[i].clone())
            .filter(|r| r.total > 0.0 || r.h1.unwrap_or(0.0) > 0.0 || r.fc.unwrap_or(0.0) > 0.0)
            .collect();
        if a.daw_n > 0 {
            rows.truncate(a.daw_n);
        }
        return (rows, vec![]);
    }
    let came = |s: &&Stn| s.total > 0.0 || s.h1.unwrap_or(0.0) > 0.0;
    let mut all = vec![];
    for sg in jaenan_core::SIGUN {
        let mut lst: Vec<&Stn> = sts.iter().filter(|s| s.sigun == sg).collect();
        if lst.is_empty() {
            continue;
        }
        lst.sort_by(|x, y| {
            (y.total, y.h1.unwrap_or(0.0))
                .partial_cmp(&(x.total, x.h1.unwrap_or(0.0)))
                .unwrap()
        });
        let fc = fc_emd
            .iter()
            .filter(|((s, _), _)| s == sg)
            .map(|x| x.1)
            .fold(None, |b: Option<f64>, v| Some(b.map_or(v, |b| b.max(v))));
        let rep = lst.iter().find(|s| s.rep).copied();
        all.push(if a.unit == "sigun" {
            let top = if a.sigun_rep {
                rep.unwrap_or(lst[0])
            } else {
                lst[0]
            };
            CRow {
                fc,
                subs: lst
                    .iter()
                    .take(a.sub_n)
                    .filter(|s| came(s))
                    .map(|s| CRow::from(*s))
                    .collect(),
                ..CRow::from(top)
            }
        } else {
            // 비가 안 온 지점은 빼되 시군에 한 줄은 남긴다 · 대표 관측소는 순위 밖이어도
            let mut sub: Vec<CRow> = lst
                .iter()
                .take(a.per_sigun.max(1))
                .filter(|s| came(s))
                .map(|s| CRow::from(*s))
                .collect();
            if sub.is_empty() {
                sub.push(CRow::from(lst[0]));
            }
            if a.rep_always
                && let Some(r) = rep
                && sub.iter().all(|x| x.name != r.name)
            {
                sub.push(CRow::from(r));
            }
            let h1 = sub.iter().filter_map(|x| x.h1).reduce(f64::max);
            CRow {
                sigun: sg.into(),
                name: String::new(),
                rep: false,
                total: sub[0].total,
                h1,
                m15: None,
                fc,
                subs: sub,
            }
        });
    }
    let some = |r: &CRow| r.total > 0.0 || r.h1.unwrap_or(0.0) > 0.0 || r.fc.unwrap_or(0.0) > 0.0;
    let order = rank_order(&all, by);
    let picked: Vec<usize> = match a.scope.as_str() {
        // 상위 N개는 비가 온(올) 시군 가운데서
        "top" => order
            .iter()
            .copied()
            .filter(|i| some(&all[*i]))
            .take(a.top_n.max(1))
            .collect(),
        "wet" => order
            .iter()
            .copied()
            .filter(|i| {
                all[*i].total >= a.wet_mm
                    || all[*i].h1.unwrap_or(0.0) > 0.0
                    || all[*i].fc.unwrap_or(0.0) > 0.0
            })
            .collect(),
        _ => order,
    };
    let shown: Vec<usize> = if a.fixed {
        (0..all.len()).filter(|i| picked.contains(i)).collect()
    } else {
        picked.clone()
    };
    let rest = (0..all.len())
        .filter(|i| !picked.contains(i))
        .map(|i| (all[i].sigun.clone(), all[i].total))
        .collect();
    (shown.into_iter().map(|i| all[i].clone()).collect(), rest)
}

/// forecast.격자칸 — 경위도 → 동네예보 5km 격자(1-기준, 람베르트 정각원추)
fn grid_xy(lon: f64, lat: f64) -> (i64, i64) {
    use std::f64::consts::PI;
    let d = PI / 180.0;
    let re = 6371.00877 / 5.0;
    let (slat1, slat2, olon, olat) = (30.0 * d, 60.0 * d, 126.0 * d, 38.0 * d);
    let t = |x: f64| (PI * 0.25 + x * 0.5).tan();
    let sn = (slat1.cos() / slat2.cos()).ln() / (t(slat2) / t(slat1)).ln();
    let sf = t(slat1).powf(sn) * slat1.cos() / sn;
    let ro = re * sf / t(olat).powf(sn);
    let ra = re * sf / t(lat * d).powf(sn);
    let mut th = lon * d - olon;
    if th > PI {
        th -= 2.0 * PI;
    }
    if th < -PI {
        th += 2.0 * PI;
    }
    th *= sn;
    (
        (ra * th.sin() + 43.0 + 0.5) as i64,
        (ro - ra * th.cos() + 136.0 + 0.5) as i64,
    )
}

struct FcRow {
    sigun: String,
    fc: f64,
    emd: String,
    /// 시간마다 읍면동 최댓값 — 못 받은 시간은 None
    hours: Vec<Option<f64>>,
    n_emd: usize,
}

/// 매분 한 분 → {stn: (RN-15m, RN-60m)}(combo_data.fetch_rain_now)
fn rain_now(
    ctx: &mut Ctx,
    tm: &str,
) -> std::collections::HashMap<String, (Option<f64>, Option<f64>)> {
    let url = format!(
        "https://apihub-pub.kma.go.kr/api/typ01/cgi-bin/url/nph-aws2_min?tm2={tm}&stn=0&disp=0&help=0&authKey="
    );
    let num = |x: &str| x.parse::<f64>().ok().filter(|v| *v > -50.0);
    for _ in 0..2 {
        if let Some(t) = jaenan_core::kma::get_text(ctx.fetch, &url) {
            let rows: Vec<Vec<&str>> = t
                .split('\n')
                .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
                .map(|l| l.split_whitespace().collect::<Vec<_>>())
                .filter(|p| p.len() >= 14)
                .collect();
            if !rows.is_empty() {
                return rows
                    .iter()
                    .map(|p| (p[1].to_string(), (num(p[10]), num(p[11]))))
                    .collect();
            }
        }
    }
    Default::default()
}

/// 화면 나누기 결과 — 쪽마다 '지금까지' 줄(번호, 보이는 차례), '앞으로' 줄 수, 두 장인가, 빠진 줄, 화면에 맞았나
struct Plan {
    p1: Vec<usize>,
    p2: Vec<usize>,
    k: usize,
    two: bool,
    dropped: Vec<usize>,
    fit: bool,
}

/// combo_render.나누기 — 줄 높이(rh)로 1~2 화면에 들어갈 줄을 고른다. 넣을 줄은 우선순위(pri) 앞에서부터,
/// 보이는 차례는 번호 순. top = '지금까지' 구획 시작 y(1쪽) · now_h(줄 합, 그 밖 줄?) · fc_h(앞으로 줄 수) · lim = 쓸 수 있는 끝 y
#[allow(clippy::too_many_arguments)]
fn split(
    rh: &[f32],
    pri: &[usize],
    rest0: bool,
    pages: u32,
    top: f32,
    k_max: usize,
    now_h: impl Fn(f32, bool) -> f32,
    fc_h: impl Fn(usize) -> f32,
    lim: f32,
) -> Plan {
    let n = rh.len();
    let sum = |v: &[usize]| v.iter().map(|i| rh[*i]).sum::<f32>();
    let sorted = |v: &[usize]| {
        let mut v = v.to_vec();
        v.sort();
        v
    };
    let done = |p1: &[usize], p2: &[usize], k: usize, two: bool, cnt: usize| Plan {
        p1: sorted(p1),
        p2: sorted(p2),
        k,
        two,
        dropped: (0..n).filter(|i| !pri[..cnt].contains(i)).collect(),
        fit: true,
    };
    let one =
        |cnt: usize, k: usize| top + now_h(sum(&pri[..cnt]), cnt < n || rest0) + fc_h(k) <= lim;
    let ks: Vec<usize> = if k_max > 3 {
        vec![k_max, 3]
    } else {
        vec![k_max]
    };
    if pages == 2 {
        if one(n, k_max) {
            return done(pri, &[], k_max, false, n);
        }
        // 1쪽 = 우선순위 앞쪽(다음 장에 이어서 줄 자리 남기고), 2쪽 = 나머지 + '앞으로'
        let (extra, room1) = (
            now_h(0.0, true) - now_h(0.0, false),
            lim - top - now_h(0.0, false),
        );
        for &k in &ks {
            for cnt in (0..=n).rev() {
                let sel = &pri[..cnt];
                let dropped = cnt < n || rest0;
                let (mut p1, mut used) = (vec![], 0.0);
                for (j, &i) in sel.iter().enumerate() {
                    let need = rh[i]
                        + if j + 1 < sel.len() || dropped {
                            extra
                        } else {
                            0.0
                        };
                    if used + need > room1 {
                        break;
                    }
                    p1.push(i);
                    used += rh[i];
                }
                let p2 = &sel[p1.len()..];
                if TOP2
                    + fc_h(k)
                    + if p2.is_empty() {
                        0.0
                    } else {
                        now_h(sum(p2), dropped)
                    }
                    <= lim
                {
                    return done(&p1, p2, k, true, cnt);
                }
            }
        }
    } else {
        for (ki, &k) in ks.iter().enumerate() {
            if let Some(cnt) = (0..=n).rev().find(|c| one(*c, k))
                && (cnt >= n.min(2) || ki + 1 == ks.len())
            {
                return done(&pri[..cnt], &[], k, false, cnt);
            }
        }
    }
    // 머리 · 특보 · 타일만으로도 넘치는 드문 경우 — 다 넣고 길게
    Plan {
        p1: (0..n).collect(),
        p2: vec![],
        k: k_max,
        two: false,
        dropped: vec![],
        fit: false,
    }
}

/// 2쪽 구획 시작 y(머리만)
const TOP2: f32 = 135.0;
/// 쓸 수 있는 끝 y — 화면 2340 − 아래 여백 36 − 여유 16(구획 높이는 다음 구획까지 17 을 넣어 센다)
const LIM: f32 = 2288.0;

/// 강수현황 종합 — 휴대폰 화면(1080×2340) 1~2장. [(파일 이름, PNG)]
pub fn combo(ctx: &mut Ctx, root: &Path, a: &ComboArgs) -> Result<Vec<(String, Vec<u8>)>, String> {
    let st = rtable::load_stations(root);
    let fh = a.fc_hours as i64;
    let ft = if fh > 0 {
        emergency::forecast_table(ctx, root, 60, fh as f64, ctx.now)
    } else {
        None
    };
    // 못 받은 시간 수 — 통째로 못 받았으면(ft 없음) 고른 시간 전부
    let fc_lost = match &ft {
        Some(f) => {
            f.note_missed();
            f.missed.len() as i64
        }
        None => {
            if fh > 0 {
                jaenan_core::temps::push_note(emergency::FC_FAIL.into());
            }
            fh
        }
    };
    let alerts = emergency::weather_alerts(ctx, "");
    let no_alerts = alerts.is_none().then_some(crate::WRN_FAIL);
    if let Some(t) = no_alerts {
        jaenan_core::temps::push_note(t.into());
    }
    let alerts = alerts.unwrap_or_default();
    // 기간(combo_data.기간) — 끝은 언제나 기준시각
    let base = ctx.now;
    let (days, hours) = match a.period.as_str() {
        "hours" => (1, Some(a.hours.max(1))),
        "today" => (1, None),
        "since" => match NaiveDateTime::parse_from_str(a.since.trim(), "%Y-%m-%d %H:%M") {
            Ok(t) => {
                let by_day = (1i64).max((base.date() - t.date()).num_days() + 1);
                let n = ((base.with_minute(0).unwrap().with_second(0).unwrap() - t).num_seconds()
                    as f64
                    / 3600.0)
                    .ceil() as i64;
                // 자정부터면 날짜로, 72시간보다 앞이면 날짜로(시간 모드는 시간마다 받는다)
                if (t.hour(), t.minute()) == (0, 0) || n > 72 {
                    (by_day, None)
                } else {
                    (1, Some(n.max(1) as u32))
                }
            }
            Err(_) => (1, None),
        },
        _ => (a.days.max(1), None),
    };
    let table = rtable::build(ctx, &st, None, days, hours, false).ok_or(emergency::RAIN_NONE)?;
    // 못 받은 조각이 있으면 합은 하한이다 — 그림만 받은 사람도 알게 '이상' 과 빨간 글
    let rain_lost = rtable::missing(&table).map(|m| format!("{m} 자료 받지 못함 — 받은 것만"));
    let latest = table.latest;
    let hour_mode = table.hours.is_some();
    // 최근 15분 · 60분 — 기준 분과 그 앞 3분, 지점마다 값 있는 가장 최근 분
    let mut now: std::collections::HashMap<String, (Option<f64>, Option<f64>)> = Default::default();
    for b in 0..4 {
        let snap = rain_now(
            ctx,
            &(latest - Duration::minutes(b))
                .format("%Y%m%d%H%M")
                .to_string(),
        );
        for s in &st {
            if !now.contains_key(&s.stn)
                && let Some(v) = snap.get(&s.stn)
                && v.1.is_some()
            {
                now.insert(s.stn.clone(), *v);
            }
        }
    }
    // 지점 자리 예측(격자 칸 선행 시간 합) — 경위도는 aws_stations.json
    let lonlat: std::collections::HashMap<String, (f64, f64)> =
        std::fs::read(root.join("template/aws_stations.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .map(|j| {
                j["stations"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| {
                        let stn = s["stn"]
                            .as_str()
                            .map(String::from)
                            .or_else(|| s["stn"].as_u64().map(|n| n.to_string()))?;
                        Some((stn, (s["lon"].as_f64()?, s["lat"].as_f64()?)))
                    })
                    .collect()
            })
            .unwrap_or_default();
    let stn_fc = |stn: &str| -> Option<f64> {
        let f = ft.as_ref()?;
        let (x, y) = grid_xy(lonlat.get(stn)?.0, lonlat.get(stn)?.1);
        let i = (y - 1) * f.gw + (x - 1);
        let s: f64 = f
            .leads
            .iter()
            .map(|l| {
                f.grids
                    .get(l)
                    .and_then(|g| g.as_ref())
                    .and_then(|g| usize::try_from(i).ok().and_then(|i| g.get(i)))
                    .copied()
                    .unwrap_or(0.0)
                    .max(0.0)
            })
            .sum();
        Some(rtable::round1(s))
    };
    // 지점 목록
    let mut sts = vec![];
    for (sigun, lst) in &table.daw_by_sigun {
        for d in lst {
            let stn = st
                .iter()
                .find(|x| x.sigun == *sigun && x.name == d.name)
                .map(|x| x.stn.clone());
            let nv = stn.as_ref().and_then(|s| now.get(s)).copied();
            let rep = stn.as_ref().is_some_and(|s| {
                jaenan_core::SIGUN
                    .iter()
                    .position(|x| x == sigun)
                    .is_some_and(|i| jaenan_core::REP_STN[i].to_string() == *s)
            });
            // 못 받은 조각(NaN)은 빼고 더한다 — 막대 · 순위가 셈할 수 있게(못 받았다는 알림은 표를 만들 때 났다)
            let total = if hour_mode {
                rtable::round1(d.v.cols.iter().filter(|v| !v.is_nan()).sum())
            } else {
                rtable::round1(d.v.known())
            };
            sts.push(Stn {
                sigun: sigun.clone(),
                name: d.name.clone(),
                rep,
                total,
                h1: nv.and_then(|v| v.1),
                m15: nv.and_then(|v| v.0),
                fc: stn.as_deref().and_then(stn_fc),
            });
        }
    }
    // 매분자료를 못 받은 지점 — 위치가 적히지 않은 지점(사천공항)은 원래 매분자료에 없어 세지 않는다
    let h1_lost = st
        .iter()
        .filter(|s| lonlat.contains_key(&s.stn) && !now.contains_key(&s.stn))
        .count();
    if sts.iter().all(|s| s.h1.is_none()) {
        jaenan_core::temps::push_note(
            "최근 1시간 강수(매분자료)를 받지 못함 — 강수현황 종합의 1시간 칸은 '–'. 기상청에서 직접 확인".into(),
        );
    } else if (1..H1_MANY).contains(&h1_lost) {
        jaenan_core::temps::push_log(format!("최근 1시간 강수(매분자료) — {h1_lost}곳은 못 받음"));
    }
    let h1_lost = if h1_lost < H1_MANY { 0 } else { h1_lost };
    // 앞으로 — (시군, 읍면동) 선행 시간별 최댓값
    let lead: Vec<Lead> = ft.as_ref().map(emd_leads).unwrap_or_default();
    let fc_emd: Vec<((String, String), f64)> =
        lead.iter().map(|(k, v)| (k.clone(), hour_sum(v))).collect();
    // 지금까지 — 옵션대로 고른 줄 · 범위에서 빠진 시군
    let (rows, rest0) = pick(&sts, &fc_emd, a);
    let unit = a.unit.as_str();
    // 앞으로 줄 — 시군 최다 읍면동 합 많은 순 fc_n
    let mut fcr: Vec<FcRow> = vec![];
    for ((sg, emd), v) in &lead {
        let tot = hour_sum(v);
        let i = match fcr.iter().position(|b| b.sigun == *sg) {
            Some(i) => i,
            None => {
                fcr.push(FcRow {
                    sigun: sg.clone(),
                    fc: 0.0,
                    emd: String::new(),
                    hours: vec![None; v.len()],
                    n_emd: 0,
                });
                fcr.len() - 1
            }
        };
        let b = &mut fcr[i];
        if tot > 0.0 {
            b.n_emd += 1;
        }
        if tot > b.fc {
            b.fc = tot;
            b.emd = emd.clone();
        }
        b.hours = hour_max(&b.hours, v);
    }
    fcr.retain(|b| b.fc > 0.0);
    fcr.sort_by(|a, b| b.fc.partial_cmp(&a.fc).unwrap());
    fcr.truncate(a.fc_n);
    let fc_tmfc = ft.as_ref().map(|f| f.tmfc);
    let fc_sec = fh > 0 && a.fc_n > 0; // 못 받았으면 빈 구획에 그렇게 적는다

    // 높이(2배 px) — 특보 · 타일 높이로 '지금까지' 구획 시작이 정해진다
    let emph = "호우";
    let mut em: Vec<&(String, emergency::Alert)> =
        alerts.iter().filter(|x| x.0.starts_with(emph)).collect();
    em.sort_by_key(|x| {
        if x.0.contains("중대") {
            0
        } else if x.0.ends_with("경보") {
            1
        } else {
            2
        }
    });
    let others: Vec<&(String, emergency::Alert)> =
        alerts.iter().filter(|x| !x.0.starts_with(emph)).collect();
    let nm = |k: &str| {
        if k.ends_with("주의") {
            k.replace("주의", "주의보")
        } else {
            k.to_string()
        }
    };
    let oth = others
        .iter()
        .map(|x| {
            if x.1.regions.len() > 3 {
                format!("{} {}개 시군", nm(&x.0), x.1.regions.len())
            } else {
                format!(
                    "{} {}",
                    nm(&x.0),
                    x.1.regions.iter().cloned().collect::<Vec<_>>().join("·")
                )
            }
        })
        .collect::<Vec<_>>()
        .join(" · ");
    let (row_h, al_top) = (62.0, 135.0);
    let al_bot = al_top
        + 20.0
        + em.len().max(1) as f32 * row_h
        + 18.0
        + if oth.is_empty() { 0.0 } else { 52.0 };
    let t_top = al_bot + 16.0;
    let t_bot = t_top + 191.0;
    let s1 = t_bot + 17.0;
    let rh: Vec<f32> = rows
        .iter()
        .map(|r| match unit {
            "sigun_daw" => 20.0 + 44.0 * r.subs.len() as f32,
            "daw" => 76.0,
            _ => {
                if r.subs.is_empty() {
                    65.0
                } else {
                    91.0
                }
            }
        })
        .collect();
    // 구획 높이(+ 다음 구획까지 17) — 그 밖 · 이어서 줄이 있으면 33 더
    let now_h = |sum: f32, tail: bool| 104.0 + sum + if tail { 116.0 } else { 83.0 } + 17.0;
    let fc_h = |k: usize| {
        if !fc_sec {
            0.0
        } else if fcr.is_empty() {
            167.0
        } else {
            104.0 + 83.0 * k as f32 + 35.0
        }
    };
    let pri = rank_order(&rows, &a.rank_by);
    let plan = if rows.is_empty() {
        Plan {
            p1: vec![],
            p2: vec![],
            k: fcr.len(),
            two: false,
            dropped: vec![],
            fit: true,
        }
    } else {
        split(
            &rh,
            &pri,
            !rest0.is_empty(),
            a.pages,
            s1,
            fcr.len(),
            now_h,
            fc_h,
            LIM,
        )
    };

    let p = pal(a.dark);
    let wd = WD[latest.weekday().num_days_from_monday() as usize];
    let start = if hour_mode {
        table.cols.iter().find_map(|c| match &c.kind {
            rtable::Kind::Hr1Abs(k) | rtable::Kind::Min60(k) => {
                NaiveDateTime::parse_from_str(k, "%Y%m%d%H%M")
                    .ok()
                    .map(|t| t - Duration::hours(1))
            }
            _ => None,
        })
    } else {
        None
    }
    .unwrap_or_else(|| {
        (table.base.date() - Duration::days(table.days - 1))
            .and_hms_opt(0, 0, 0)
            .unwrap()
    });
    let period = format!(
        "{}~{}",
        if (start.hour(), start.minute()) != (0, 0) {
            if start.date() == latest.date() {
                hm(start)
            } else {
                format!("{}.{}. {}", start.month(), start.day(), hm(start))
            }
        } else if start.date() == latest.date() {
            "오늘 00시".to_string()
        } else {
            format!("{}.{}. 00시", start.month(), start.day())
        },
        hm(latest)
    );
    let what = match unit {
        "sigun_daw" => format!(
            "시군별 다우지점 {}곳{}",
            a.per_sigun,
            if a.rep_always { " + 대표" } else { "" }
        ),
        "daw" => "다우지점 순위 · 시군 무관".into(),
        _ => format!(
            "시군별 · {}",
            if a.sigun_rep {
                "대표 관측소"
            } else {
                "시군 안 최다 지점"
            }
        ),
    };
    let vmax = rows
        .iter()
        .flat_map(|r| {
            if unit == "sigun_daw" {
                r.subs.iter().collect::<Vec<_>>()
            } else {
                vec![r]
            }
        })
        .map(|r| r.total + r.fc.unwrap_or(0.0))
        .fold(0.0, f64::max);
    let vmax = if vmax > 0.0 { vmax } else { 1.0 };
    // 그 밖 한 줄 — 화면 · 범위에서 빠진 것
    let rest_text = |dropped: &[usize]| -> Option<String> {
        if unit == "daw" {
            return (!dropped.is_empty()).then(|| {
                format!(
                    "그 밖 다우지점 {}곳 · 많게는 {}",
                    dropped.len(),
                    dropped
                        .iter()
                        .take(3)
                        .map(|i| format!("{} {}", rows[*i].name, cmm(Some(rows[*i].total), 1)))
                        .collect::<Vec<_>>()
                        .join(" · ")
                )
            });
        }
        let mut rest: Vec<(String, f64)> = dropped
            .iter()
            .map(|i| (rows[*i].sigun.clone(), rows[*i].total))
            .chain(rest0.iter().cloned())
            .collect();
        if rest.is_empty() {
            return None;
        }
        rest.sort_by_key(|(s, _)| jaenan_core::SIGUN.iter().position(|x| x == s).unwrap_or(99));
        let wet: Vec<String> = rest
            .iter()
            .filter(|(_, v)| *v > 0.0)
            .map(|(s, v)| format!("{s} {}", cmm(Some(*v), 1)))
            .collect();
        let mut parts = wet.clone();
        if rest.len() > wet.len() {
            parts.push(if wet.is_empty() {
                "모두 0".into()
            } else {
                "나머지 0".into()
            });
        }
        Some(format!(
            "그 밖 {}개 시군 · {}",
            rest.len(),
            parts.join(" · ")
        ))
    };

    // ── 쪽 하나 그리기: tag(1/2 …) · first(특보 · 타일) · '지금까지' 줄 · 꼬리(그 밖 글 | 이어서) · '앞으로' 줄 수
    let title_in = |c: &mut Canvas, y: f32, b: &str, span: &str, col: Rgb| {
        c.text(b, 60.0, y + 41.0, 32.0, true, p.fg, H::Left, V::Center);
        c.text(
            span,
            1020.0,
            y + 44.0,
            21.0,
            false,
            col,
            H::Right,
            V::Center,
        );
    };
    let title = |c: &mut Canvas, y: f32, b: &str, span: &str| title_in(c, y, b, span, p.dim);
    // '지금까지' 구획의 제목 — 못 받은 조각이 있으면 기간 자리에 빨갛게
    let now_title = |c: &mut Canvas, y: f32, b: &str, span: &str| match &rain_lost {
        Some(t) => {
            let t = clip(c, t, 21.0, false, 620.0);
            title_in(c, y, b, &t, p.red)
        }
        None => title(c, y, b, span),
    };
    // 막대 — 지금까지(최근 1시간 빼고) · 최근 1시간 · 앞으로(빗금)
    let bar = |c: &mut Canvas, r: &CRow, bx0: f32, bw: f32, by: f32| {
        rrect(c, bx0, by - 9.0, bx0 + bw, by + 9.0, 10.0, p.track, 1.0);
        let tot = r.total;
        let h1 = r.h1.unwrap_or(0.0).min(tot);
        let w1 = ((tot - h1) / vmax) as f32 * bw;
        let w2 = (h1 / vmax) as f32 * bw;
        let w3 = (r.fc.unwrap_or(0.0) / vmax) as f32 * bw;
        bar_seg(c, bx0, by, w1, p.past, None, bx0, bw);
        bar_seg(c, bx0 + w1, by, w2, p.h1, None, bx0, bw);
        bar_seg(c, bx0 + w1 + w2, by, w3, p.fca, Some(p.fcb), bx0, bw);
    };
    // 숫자 칸 — 누적 · 1시간(+15분) · 앞으로
    let nums = |c: &mut Canvas, r: &CRow, cy: f32| {
        let tc = if r.total >= 30.0 { p.red } else { p.fg };
        c.text(
            &cmm(Some(r.total), 1),
            859.0,
            cy,
            28.0,
            true,
            tc,
            H::Right,
            V::Center,
        );
        let m15 = r.m15.filter(|m| a.m15 && *m > 0.0);
        match r.h1 {
            None => c.text("–", 947.0, cy, 24.0, false, p.rpb, H::Right, V::Center),
            Some(h) if h > 0.0 => {
                c.text(
                    &cmm(Some(h), 1),
                    947.0,
                    cy - if m15.is_some() { 8.0 } else { 0.0 },
                    24.0,
                    true,
                    p.h1,
                    H::Right,
                    V::Center,
                );
                if let Some(m) = m15 {
                    c.text(
                        &format!("15분 {}", cmm(Some(m), 1)),
                        947.0,
                        cy + 14.0,
                        18.0,
                        true,
                        p.h1,
                        H::Right,
                        V::Center,
                    );
                }
            }
            _ => c.text("·", 947.0, cy, 24.0, false, p.rpb, H::Right, V::Center),
        }
        match r.fc.filter(|f| *f > 0.0) {
            Some(f) => c.text(
                &format!("+{}", cmm(Some(f), 0)),
                1019.0,
                cy,
                24.0,
                true,
                p.fc,
                H::Right,
                V::Center,
            ),
            None => c.text(
                if fh > 0 && fc_tmfc.is_none() {
                    "–" // 예측을 못 받음
                } else {
                    "·"
                },
                1019.0,
                cy,
                24.0,
                false,
                p.rpb,
                H::Right,
                V::Center,
            ),
        }
    };
    let page = |tag: &str,
                first: bool,
                now: Option<(&str, &[usize], Option<String>, bool)>,
                k: Option<usize>,
                height: u32|
     -> Result<Vec<u8>, String> {
        let mut c = Canvas::new(1080, height);
        c.fill(0.0, 0.0, 1080.0, height as f32, p.bg, 1.0);
        // 머리
        c.text(
            "경남 강수현황 종합",
            40.0,
            81.0,
            56.0,
            true,
            p.fg,
            H::Left,
            V::Center,
        );
        if !tag.is_empty() {
            let w = c.width("경남 강수현황 종합", 56.0, true);
            c.text(
                tag,
                40.0 + w + 16.0,
                90.0,
                28.0,
                true,
                p.dim,
                H::Left,
                V::Center,
            );
        }
        c.text(
            &format!(
                "{}.{}.({wd}) {} 기준",
                latest.month(),
                latest.day(),
                latest.format("%H:%M")
            ),
            1040.0,
            77.0,
            26.0,
            false,
            p.dim,
            H::Right,
            V::Center,
        );
        let mut y = TOP2;
        if first {
            // 특보
            rrect(&mut c, 32.0, al_top, 1048.0, al_bot, 36.0, p.card, 1.0);
            if em.is_empty() {
                let none = format!("발효 중인 {emph} 특보 없음");
                c.text(
                    no_alerts.unwrap_or(&none),
                    60.0,
                    al_top + 50.0,
                    28.0,
                    true,
                    if no_alerts.is_some() { p.red } else { p.dim },
                    H::Left,
                    V::Center,
                );
            }
            for (i, (k, al)) in em.iter().enumerate() {
                let cy = al_top + 20.0 + row_h * i as f32 + row_h / 2.0;
                if i > 0 {
                    c.fill(
                        60.0,
                        cy - row_h / 2.0 - 1.0,
                        1020.0,
                        cy - row_h / 2.0 + 1.0,
                        p.line,
                        1.0,
                    );
                }
                let (bg, fg) = if k.contains("중대") {
                    (p.x, WHITE)
                } else if k.ends_with("경보") {
                    (p.w, WHITE)
                } else {
                    (p.a, p.afg)
                };
                rrect(&mut c, 60.0, cy - 20.0, 228.0, cy + 20.0, 14.0, bg, 1.0);
                c.text(&nm(k), 144.0, cy, 25.0, true, fg, H::Center, V::Center);
                let mut regs: Vec<&String> = al.regions.iter().collect();
                regs.sort_by_key(|r| jaenan_core::SIGUN.iter().position(|s| s == r).unwrap_or(99));
                let rg = if regs.len() >= 18 {
                    "18개 시군 전체".to_string()
                } else if regs.len() >= 13 {
                    format!("{}개 시군", regs.len())
                } else {
                    regs.iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(" · ")
                };
                c.text(&rg, 244.0, cy, 28.0, true, p.fg, H::Left, V::Center);
                if let Ok(t) = NaiveDateTime::parse_from_str(&al.tm_ef, "%Y%m%d%H%M") {
                    let s = if t.date() == latest.date() {
                        hm(t)
                    } else {
                        format!("{}.{}. {}", t.month(), t.day(), hm(t))
                    };
                    c.text(
                        &format!("{s} 발효"),
                        1020.0,
                        cy,
                        22.0,
                        false,
                        p.dim,
                        H::Right,
                        V::Center,
                    );
                }
            }
            if !oth.is_empty() {
                let y = al_bot - 18.0 - 52.0;
                c.fill(60.0, y, 1020.0, y + 2.0, p.line, 1.0);
                c.text(
                    &format!("그 밖 · {oth}"),
                    60.0,
                    y + 30.0,
                    23.0,
                    false,
                    p.dim,
                    H::Left,
                    V::Center,
                );
            }
            draw_tiles(
                &mut c,
                &p,
                t_top,
                t_bot,
                &period,
                latest,
                &sts,
                rain_lost.is_some(),
                h1_lost,
                &lead,
                fc_tmfc,
                fh,
                fc_lost,
            );
            y = s1;
        }
        // 지금까지 온 비
        if let Some((head, vis, rest, cont)) = now {
            if rows.is_empty() {
                rrect(&mut c, 32.0, y, 1048.0, y + 150.0, 40.0, p.card, 1.0);
                now_title(&mut c, y, "지금까지 온 비", &period);
                c.fill(60.0, y + 76.0, 1020.0, y + 78.0, p.line, 1.0);
                c.text(
                    if rain_lost.is_some() {
                        "받은 시간에는 비 온 곳 없음 — 직접 확인"
                    } else {
                        "비 온 곳 없음"
                    },
                    60.0,
                    y + 110.0,
                    23.0,
                    false,
                    p.dim,
                    H::Left,
                    V::Center,
                );
                y += 167.0;
            } else {
                let tail = rest.is_some() || cont;
                let bot = y + now_h(vis.iter().map(|i| rh[*i]).sum(), tail) - 17.0;
                rrect(&mut c, 32.0, y, 1048.0, bot, 40.0, p.card, 1.0);
                now_title(&mut c, y, head, &format!("{period} · {what}"));
                let hy = y + 83.0;
                match unit {
                    "sigun_daw" => {
                        c.text("시군", 60.0, hy, 20.0, false, p.dim, H::Left, V::Center);
                        c.text("지점", 160.0, hy, 20.0, false, p.dim, H::Left, V::Center);
                    }
                    "daw" => c.text("지점", 112.0, hy, 20.0, false, p.dim, H::Left, V::Center),
                    _ => c.text("시군", 60.0, hy, 20.0, false, p.dim, H::Left, V::Center),
                }
                let fch = if fh == 0 {
                    String::new()
                } else if fc_lost > 0 && fc_lost < fh {
                    format!("+{}/{fh}h", fh - fc_lost) // 받은 시간만 더한 값
                } else {
                    format!("+{fh}h")
                };
                for (x, t) in [(859.0, "누적"), (947.0, "1시간"), (1019.0, fch.as_str())] {
                    c.text(t, x, hy, 20.0, false, p.dim, H::Right, V::Center);
                }
                c.fill(60.0, y + 103.0, 1020.0, y + 105.0, p.line, 1.0);
                y += 104.0;
                for (n, i) in vis.iter().enumerate() {
                    let r = &rows[*i];
                    let ph = rh[*i];
                    if n > 0 {
                        c.fill(60.0, y - 1.0, 1020.0, y + 1.0, p.line, 1.0);
                    }
                    let cy = y + ph / 2.0;
                    match unit {
                        "sigun_daw" => {
                            c.text(&r.sigun, 60.0, cy, 30.0, true, p.fg, H::Left, V::Center);
                            for (j, x) in r.subs.iter().enumerate() {
                                let sy = y + 10.0 + 44.0 * j as f32 + 22.0;
                                c.text(&x.name, 160.0, sy, 25.0, true, p.fg, H::Left, V::Center);
                                if x.rep {
                                    let bx = 160.0 + c.width(&x.name, 25.0, true) + 6.0;
                                    let bw = c.width("대표", 18.0, false) + 12.0;
                                    rring(
                                        &mut c,
                                        bx,
                                        sy - 12.0,
                                        bx + bw,
                                        sy + 12.0,
                                        8.0,
                                        2.0,
                                        p.rpb,
                                    );
                                    c.text(
                                        "대표",
                                        bx + bw / 2.0,
                                        sy,
                                        18.0,
                                        false,
                                        p.dim,
                                        H::Center,
                                        V::Center,
                                    );
                                }
                                bar(&mut c, x, 300.0, 468.0, sy);
                                nums(&mut c, x, sy);
                            }
                        }
                        "daw" => {
                            c.text(
                                &(*i + 1).to_string(),
                                60.0,
                                cy,
                                24.0,
                                true,
                                p.dim,
                                H::Left,
                                V::Center,
                            );
                            c.text(
                                &r.name,
                                112.0,
                                cy - 11.0,
                                27.0,
                                true,
                                p.fg,
                                H::Left,
                                V::Center,
                            );
                            c.text(
                                &r.sigun,
                                112.0,
                                cy + 14.0,
                                20.0,
                                false,
                                p.dim,
                                H::Left,
                                V::Center,
                            );
                            bar(&mut c, r, 292.0, 476.0, cy);
                            nums(&mut c, r, cy);
                        }
                        _ => {
                            c.text(&r.sigun, 60.0, cy, 30.0, true, p.fg, H::Left, V::Center);
                            let by = if r.subs.is_empty() { cy } else { cy + 13.0 };
                            if !r.subs.is_empty() {
                                let t: Vec<String> = r
                                    .subs
                                    .iter()
                                    .map(|s| {
                                        let mut t = format!("{} {}", s.name, cmm(Some(s.total), 1));
                                        if s.h1.unwrap_or(0.0) > 0.0 {
                                            t += &format!(
                                                " (1h {}{})",
                                                cmm(s.h1, 1),
                                                s.m15
                                                    .filter(|m| a.m15 && *m > 0.0)
                                                    .map(|m| format!(" · 15분 {}", cmm(Some(m), 1)))
                                                    .unwrap_or_default()
                                            );
                                        }
                                        t
                                    })
                                    .collect();
                                c.text(
                                    &clip(&c, &t.join(" · "), 22.0, true, 591.0),
                                    176.0,
                                    cy - 14.0,
                                    22.0,
                                    true,
                                    p.h1,
                                    H::Left,
                                    V::Center,
                                );
                            }
                            bar(&mut c, r, 176.0, 591.0, by);
                            nums(&mut c, r, cy);
                        }
                    }
                    y += ph;
                }
                if tail {
                    c.fill(60.0, y - 1.0, 1020.0, y + 1.0, p.line, 1.0);
                    match (&rest, cont) {
                        (_, true) => c.text(
                            "다음 장에 이어서 →",
                            1020.0,
                            y + 34.0,
                            23.0,
                            true,
                            p.h1,
                            H::Right,
                            V::Center,
                        ),
                        // shortcut: 서버판은 줄을 바꿔 잇는데 여기서는 한 줄 — 넘치면 … 으로 자른다
                        (Some(t), _) => c.text(
                            &clip(&c, t, 23.0, false, 960.0),
                            60.0,
                            y + 34.0,
                            23.0,
                            false,
                            p.dim,
                            H::Left,
                            V::Center,
                        ),
                        _ => {}
                    }
                    y += 65.0;
                }
                // 범례
                let ly = if tail { y + 18.0 } else { y + 50.0 }; // 서버판 실측: 그 밖 줄 선 + 83px
                let fc_lab = if fc_lost > 0 {
                    format!("앞으로 {fh}시간 중 받은 {}시간", fh - fc_lost)
                } else {
                    format!("앞으로 {fh}시간")
                };
                let mut lx = 60.0;
                for (txt, col, stripe) in [
                    ("지금까지", p.past, false),
                    ("그중 최근 1시간", p.h1, false),
                    (fc_lab.as_str(), p.fca, true),
                ] {
                    if stripe && fc_tmfc.is_none() {
                        continue;
                    }
                    if stripe {
                        rrect(&mut c, lx, ly - 9.0, lx + 28.0, ly + 9.0, 6.0, p.fcb, 1.0);
                        bar_seg(&mut c, lx, ly, 28.0, p.fca, Some(p.fcb), lx, 28.0);
                    } else {
                        rrect(&mut c, lx, ly - 9.0, lx + 28.0, ly + 9.0, 6.0, col, 1.0);
                    }
                    c.text(txt, lx + 36.0, ly, 22.0, false, p.dim, H::Left, V::Center);
                    lx += 36.0 + c.width(txt, 22.0, false) + 24.0;
                }
                y = bot + 17.0;
            }
        }
        // 앞으로 N시간 · 비 올 시군
        if let (true, Some(k)) = (fc_sec, k) {
            let s2 = y;
            let issue = fc_tmfc.map(|t| format!("초단기예측 {} 발표", hm(t)));
            if fcr.is_empty() {
                rrect(&mut c, 32.0, s2, 1048.0, s2 + 150.0, 40.0, p.card, 1.0);
                title(
                    &mut c,
                    s2,
                    &format!("앞으로 {fh}시간"),
                    issue.as_deref().unwrap_or(""),
                );
                c.fill(60.0, s2 + 76.0, 1020.0, s2 + 78.0, p.line, 1.0);
                let none = if fc_tmfc.is_none() {
                    "초단기예측을 받지 못함 — 직접 확인".to_string()
                } else if fc_lost > 0 {
                    format!(
                        "받은 {}시간에는 비 올 시군 없음 · {fc_lost}시간은 받지 못함 — 직접 확인",
                        fh - fc_lost
                    )
                } else {
                    "비 올 시군 없음".to_string()
                };
                c.text(
                    &none,
                    60.0,
                    s2 + 110.0,
                    23.0,
                    false,
                    if fc_lost > 0 { p.red } else { p.dim },
                    H::Left,
                    V::Center,
                );
            } else if let Some(tmfc) = fc_tmfc {
                let bot = s2 + 104.0 + 83.0 * k as f32 + 18.0;
                rrect(&mut c, 32.0, s2, 1048.0, bot, 40.0, p.card, 1.0);
                title(
                    &mut c,
                    s2,
                    &format!("앞으로 {fh}시간 · 비 올 시군"),
                    &if fc_lost > 0 {
                        format!(
                            "초단기예측 {} 발표 · {fc_lost}시간은 받지 못함 — 직접 확인",
                            hm(tmfc)
                        )
                    } else {
                        format!("초단기예측 {} 발표 · 읍면동 최댓값", hm(tmfc))
                    },
                );
                let (sx0, sw) = (228.0f32, 635.0f32);
                let cw = (sw - 6.0 * (fh as f32 - 1.0)) / fh as f32;
                let hy = s2 + 83.0;
                for h in 0..fh {
                    c.text(
                        &format!("{}시", on_hour(tmfc, h + 1).hour()),
                        sx0 + h as f32 * (cw + 6.0) + cw / 2.0,
                        hy,
                        20.0,
                        false,
                        p.dim,
                        H::Center,
                        V::Center,
                    );
                }
                let sum = if fc_lost > 0 {
                    format!("{}시간 합계", fh - fc_lost)
                } else {
                    "합계".to_string()
                };
                c.text(&sum, 1019.0, hy, 20.0, false, p.dim, H::Right, V::Center);
                c.fill(60.0, s2 + 103.0, 1020.0, s2 + 105.0, p.line, 1.0);
                let mut y = s2 + 104.0;
                for (n, b) in fcr.iter().take(k).enumerate() {
                    if n > 0 {
                        c.fill(60.0, y - 1.0, 1020.0, y + 1.0, p.line, 1.0);
                    }
                    c.text(
                        &b.sigun,
                        60.0,
                        y + 29.0,
                        30.0,
                        true,
                        p.fg,
                        H::Left,
                        V::Center,
                    );
                    let on: Vec<usize> = b
                        .hours
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| v.is_some_and(|v| v > 0.0))
                        .map(|(i, _)| i)
                        .collect();
                    if let (Some(f), Some(l)) = (on.first(), on.last()) {
                        let (a, z) = (
                            on_hour(tmfc, *f as i64 + 1),
                            on_hour(tmfc, *l as i64 + 1) + Duration::hours(1),
                        );
                        c.text(
                            &format!("{}~{}", hm(a), hm(z)),
                            60.0,
                            y + 60.0,
                            20.0,
                            true,
                            p.dim,
                            H::Left,
                            V::Center,
                        );
                    }
                    let cy = y + 41.0;
                    for (h, v) in b.hours.iter().enumerate() {
                        let x0 = sx0 + h as f32 * (cw + 6.0);
                        let Some(v) = v else {
                            c.text(
                                "못 받음",
                                x0 + cw / 2.0,
                                cy,
                                20.0,
                                false,
                                p.dim,
                                H::Center,
                                V::Center,
                            );
                            continue;
                        };
                        let lv = if *v >= 20.0 {
                            4
                        } else if *v >= 10.0 {
                            3
                        } else if *v >= 5.0 {
                            2
                        } else if *v >= 1.0 {
                            1
                        } else {
                            0
                        };
                        let (bg, fg) = if *v <= 0.0 || lv == 0 {
                            (p.qe, p.fg)
                        } else if lv == 1 {
                            (p.q[0], p.q1fg)
                        } else {
                            (p.q[lv - 1], WHITE)
                        };
                        rrect(&mut c, x0, cy - 22.0, x0 + cw, cy + 22.0, 10.0, bg, 1.0);
                        if *v >= 1.0 {
                            c.text(
                                &cmm(Some(*v), 0),
                                x0 + cw / 2.0,
                                cy,
                                22.0,
                                true,
                                fg,
                                H::Center,
                                V::Center,
                            );
                        }
                    }
                    c.text(
                        &cmm(Some(b.fc), 0),
                        1019.0,
                        y + 29.0,
                        34.0,
                        true,
                        p.fc,
                        H::Right,
                        V::Center,
                    );
                    let more = if b.n_emd > 1 {
                        format!(" 외 {}", b.n_emd - 1)
                    } else {
                        String::new()
                    };
                    c.text(
                        &format!("{}{more}", b.emd),
                        1019.0,
                        y + 60.0,
                        20.0,
                        true,
                        p.dim,
                        H::Right,
                        V::Center,
                    );
                    y += 83.0;
                }
            }
        }
        c.png()
    };

    let name = |i: usize| format!("combo_{}_{i}.png", latest.format("%Y%m%d%H%M"));
    let rest = rest_text(&plan.dropped);
    if !plan.two {
        // 화면에 못 맞췄으면 내용 길이대로(+ 아래 48)
        let h = if plan.fit {
            2340
        } else {
            (s1 + if rows.is_empty() {
                167.0
            } else {
                now_h(rh.iter().sum(), rest.is_some())
            } + fc_h(plan.k)
                + 48.0)
                .max(2340.0) as u32
        };
        return Ok(vec![(
            name(1),
            page(
                "",
                true,
                Some(("지금까지 온 비", &plan.p1, rest, false)),
                Some(plan.k),
                h,
            )?,
        )]);
    }
    let cont = !plan.p2.is_empty();
    let p1 = page(
        "1/2",
        true,
        Some((
            "지금까지 온 비",
            &plan.p1,
            if cont { None } else { rest.clone() },
            cont,
        )),
        None,
        2340,
    )?;
    let p2 = page(
        "2/2",
        false,
        cont.then_some(("지금까지 온 비 · 이어서", plan.p2.as_slice(), rest, false)),
        Some(plan.k),
        2340,
    )?;
    Ok(vec![(name(1), p1), (name(2), p2)])
}

/// 폭 w 를 넘으면 끝을 … 으로(CSS text-overflow:ellipsis)
fn clip(c: &Canvas, s: &str, sz: f32, bold: bool, w: f32) -> String {
    let mut t = s.to_string();
    while c.width(&t, sz, bold) > w && t.chars().count() > 2 {
        t = t.chars().take(t.chars().count() - 2).collect::<String>() + "…";
    }
    t
}

/// 매분자료가 이만큼 빠져야 그림에 적는다 — 한두 곳은 거의 늘 비어 있다(30일 기록: 1곳 이상 51%, 평균 3곳)
const H1_MANY: usize = 5;

/// 핵심 숫자 셋(combo_render.타일) — 지금까지 최다 · 최근 1시간 최다 · 앞으로 최다.
/// rain_lost = 강수 조각을 못 받아 누적이 하한 · h1_lost = 매분자료를 못 받은 지점 수([`H1_MANY`] 아래는 0) · fc_lost = 예측을 못 받은 시간 수(발표가 없고 fh > 0 이면 통째로 못 받음)
#[allow(clippy::too_many_arguments)]
fn draw_tiles(
    c: &mut Canvas,
    p: &Pal,
    t_top: f32,
    t_bot: f32,
    period: &str,
    latest: NaiveDateTime,
    sts: &[Stn],
    rain_lost: bool,
    h1_lost: usize,
    lead: &[Lead],
    fc_tmfc: Option<NaiveDateTime>,
    fh: i64,
    fc_lost: i64,
) {
    let tiles = [(32.0f32, 359.0f32), (376.0, 703.0), (720.0, 1047.0)];
    for (x0, x1) in tiles {
        rrect(c, x0, t_top, x1, t_bot, 36.0, p.card, 1.0);
    }
    let kc = t_top + 36.0;
    let kv = |c: &mut Canvas, i: usize, k: &str, e: &str| {
        let (x0, x1) = tiles[i];
        c.text(k, x0 + 22.0, kc, 22.0, true, p.dim, H::Left, V::Center);
        c.text(
            e,
            x1 - 22.0,
            kc + 1.0,
            19.0,
            false,
            p.dim,
            H::Right,
            V::Center,
        );
    };
    // 큰 숫자 + 오른쪽 두 줄(어디 · 단위)
    let big = |c: &mut Canvas, x: f32, y: f32, sz: f32, v: &str, col: Rgb, b: &str, i: &str| {
        c.text(v, x, y, sz, true, col, H::Left, V::Center);
        let w = c.width(v, sz, true);
        c.text(
            b,
            x + w + 8.0,
            y - 10.0,
            21.0,
            true,
            p.fg,
            H::Left,
            V::Center,
        );
        c.text(
            i,
            x + w + 8.0,
            y + 12.0,
            20.0,
            false,
            p.dim,
            H::Left,
            V::Center,
        );
    };
    kv(c, 0, "지금까지 최다", period);
    let vy = t_top + 92.0;
    match sts.iter().fold(None::<&Stn>, |b, s| {
        if b.is_none_or(|b| s.total > b.total) {
            Some(s)
        } else {
            b
        }
    }) {
        Some(s) if s.total > 0.0 => big(
            c,
            54.0,
            vy,
            56.0,
            &cmm(Some(s.total), 1),
            p.fg,
            &format!("{} {}", s.sigun, s.name),
            if rain_lost { "mm 이상" } else { "mm" },
        ),
        _ if rain_lost => big(c, 54.0, vy, 56.0, "–", p.dim, "일부 받지 못함", "직접 확인"),
        _ => big(c, 54.0, vy, 56.0, "0", p.dim, "비 온 곳 없음", "mm"),
    }
    kv(
        c,
        1,
        "최근 1시간 최다",
        &format!("{}~{}", hm(latest - Duration::hours(1)), hm(latest)),
    );
    let th = sts
        .iter()
        .filter(|s| s.h1.is_some())
        .fold(None::<&Stn>, |b, s| {
            if b.is_none_or(|b| s.h1 > b.h1) {
                Some(s)
            } else {
                b
            }
        });
    match th {
        None => big(
            c,
            398.0,
            vy,
            56.0,
            "–",
            p.dim,
            "매분자료 받지 못함",
            "직접 확인",
        ),
        Some(s) if s.h1.unwrap_or(0.0) == 0.0 => {
            big(c, 398.0, vy, 56.0, "0", p.h1, "비 오는 곳 없음", "mm")
        }
        Some(s) => {
            let m = s
                .m15
                .map(|m| format!(" · 15분 {}", cmm(Some(m), 1)))
                .unwrap_or_default();
            big(
                c,
                398.0,
                vy,
                56.0,
                &cmm(s.h1, 1),
                p.h1,
                &format!("{} {}", s.sigun, s.name),
                &format!("mm{m}"),
            );
        }
    }
    if h1_lost > 0 && th.is_some() {
        c.text(
            &format!("{h1_lost}곳은 못 받음"),
            398.0,
            t_top + 152.0,
            19.0,
            false,
            p.dim,
            H::Left,
            V::Center,
        );
    }
    // 일부 시간만 받았으면 발표 시각 자리에 받은 시간 수를 적는다(발표 시각은 아래 구획에도 있다)
    let issue = |t: NaiveDateTime| {
        if fc_lost > 0 {
            format!("{fh}시간 중 {}시간만", fh - fc_lost)
        } else {
            format!("{} 발표", hm(t))
        }
    };
    let ahead = if fc_lost > 0 {
        "앞으로".to_string()
    } else {
        format!("앞으로 {fh}시간")
    };
    match fc_tmfc {
        None if fh > 0 => {
            kv(c, 2, &format!("앞으로 {fh}시간"), "");
            big(
                c,
                742.0,
                vy,
                56.0,
                "–",
                p.dim,
                "예측 받지 못함",
                "직접 확인",
            );
        }
        None => {
            kv(c, 2, "앞으로", "");
            big(c, 742.0, vy, 56.0, "–", p.dim, "예측 안 봄", "mm");
        }
        Some(tmfc) => {
            let best = lead.iter().fold(None::<&Lead>, |b, x| {
                if b.is_none_or(|b| hour_sum(&x.1) > hour_sum(&b.1)) {
                    Some(x)
                } else {
                    b
                }
            });
            match best {
                Some(((sg, emd), v)) if hour_sum(v) > 0.0 => {
                    kv(c, 2, &format!("{ahead} 최다"), &issue(tmfc));
                    let mut mx: Option<(&String, &String, usize, f64)> = None;
                    for ((s2, e2), vals) in lead {
                        for (h, x) in vals.iter().enumerate() {
                            let Some(x) = x else { continue };
                            if mx.is_none_or(|m| *x > m.3) {
                                mx = Some((s2, e2, h, *x));
                            }
                        }
                    }
                    let (s2, e2, h, x) = mx.unwrap();
                    for (k, (lab, val, b, i)) in [
                        (
                            "누적",
                            cmm(Some(hour_sum(v)), 0),
                            format!("{sg} {emd}"),
                            if fc_lost > 0 { "mm 이상" } else { "mm" }.to_string(),
                        ),
                        (
                            "시우량",
                            cmm(Some(x), 0),
                            format!("{s2} {e2}"),
                            format!("mm/h · {}시", on_hour(tmfc, h as i64 + 1).hour()),
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let y = t_top + 86.0 + 61.0 * k as f32;
                        c.text(lab, 742.0, y + 6.0, 20.0, true, p.dim, H::Left, V::Center);
                        c.text(&val, 802.0, y, 38.0, true, p.fc, H::Left, V::Center);
                        let w = c.width(&val, 38.0, true);
                        c.text(
                            &b,
                            802.0 + w + 6.0,
                            y - 9.0,
                            21.0,
                            true,
                            p.fg,
                            H::Left,
                            V::Center,
                        );
                        c.text(
                            &i,
                            802.0 + w + 6.0,
                            y + 13.0,
                            20.0,
                            false,
                            p.dim,
                            H::Left,
                            V::Center,
                        );
                    }
                }
                _ => {
                    kv(c, 2, &ahead, &issue(tmfc));
                    if fc_lost > 0 {
                        let i = format!("{fc_lost}시간은 받지 못함");
                        big(c, 742.0, vy, 56.0, "0", p.fc, "받은 시간은 비 없음", &i);
                    } else {
                        big(c, 742.0, vy, 56.0, "0", p.fc, "비 예측 없음", "mm");
                    }
                }
            }
        }
    }
}

/// 막대 한 토막(트랙 둥근 끝 안에서 자른다) · 빗금(135°, 3px 씩 두 색 — CSS 6px 를 2배로)
#[allow(clippy::too_many_arguments)]
fn bar_seg(
    c: &mut Canvas,
    x0: f32,
    cy: f32,
    w: f32,
    col: Rgb,
    stripe: Option<Rgb>,
    tx0: f32,
    tw: f32,
) {
    if w <= 0.0 {
        return;
    }
    let (y0, y1) = (cy - 9.0, cy + 9.0);
    let r = 9.0f32;
    for y in y0.floor() as i32..y1.ceil() as i32 {
        for x in x0.round() as i32..(x0 + w).round() as i32 {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (cx, ccy) = (px.clamp(tx0 + r, tx0 + tw - r), py.clamp(y0 + r, y1 - r));
            let d = ((px - cx).powi(2) + (py - ccy).powi(2)).sqrt();
            let a = (r + 0.5 - d).clamp(0.0, 1.0);
            let k = match stripe {
                Some(b)
                    if ((px + py) / (6.0 * std::f32::consts::SQRT_2)).rem_euclid(2.0) >= 1.0 =>
                {
                    b
                }
                _ => col,
            };
            c.blend(x, y, k, a);
        }
    }
}

#[allow(dead_code)]
fn wd(t: NaiveDateTime) -> &'static str {
    WD[t.weekday().num_days_from_monday() as usize]
}
#[allow(dead_code)]
fn hm(t: NaiveDateTime) -> String {
    format!("{:02}:{:02}", t.hour(), t.minute())
}
#[allow(dead_code)]
fn _d(_: Duration) {}

/// 앞으로 1시간 강수 예측 분포도 한 장(초단기, 경남 크롭) PNG — 기후재난 그림 칸 'qpf'. 발표는 forecast_table 과 같이 기준 20분 앞 10분 단위
pub fn vsrt_next_png(ctx: &mut Ctx, base: NaiveDateTime) -> Option<Vec<u8>> {
    let t = base - Duration::minutes(20);
    let tmfc = t.with_minute(t.minute() / 10 * 10)?.with_second(0)?;
    let im = src_map(
        ctx,
        &GifArgs::from_prefs(&Prefs::new()),
        tmfc,
        on_hour(tmfc, 1),
        60,
    )?;
    let mut buf = std::io::Cursor::new(vec![]);
    im.write_to(&mut buf, image::ImageFormat::Png).ok()?;
    Some(buf.into_inner())
}

#[cfg(test)]
mod combo_pick_tests {
    use super::*;

    fn s(sigun: &str, name: &str, rep: bool, total: f64, h1: f64) -> Stn {
        Stn {
            sigun: sigun.into(),
            name: name.into(),
            rep,
            total,
            h1: Some(h1),
            m15: Some(0.0),
            fc: None,
        }
    }
    /// 창원 30 · 20(대표 0), 진주 5, 통영 0(대표), 김해 0.5 — 예상은 통영만 4
    #[allow(clippy::type_complexity)]
    fn data() -> (Vec<Stn>, Vec<((String, String), f64)>) {
        let sts = vec![
            s("창원", "가", false, 30.0, 2.0),
            s("창원", "나", false, 20.0, 0.0),
            s("창원", "창원", true, 0.0, 0.0),
            s("진주", "진주", true, 5.0, 1.0),
            s("통영", "통영", true, 0.0, 0.0),
            s("김해", "김해", true, 0.5, 0.0),
        ];
        (sts, vec![(("통영".into(), "광도면".into()), 4.0)])
    }
    fn names(r: &[CRow]) -> Vec<&str> {
        r.iter().map(|x| x.sigun.as_str()).collect()
    }

    #[test]
    fn units_scopes_orders() {
        let (sts, fc) = data();
        let d = ComboArgs::default();
        // 시군별 · 비 온 시군만(1mm · 1시간 · 예상) · 많은 순 — 김해 0.5 는 그 밖
        let (r, rest) = pick(&sts, &fc, &d);
        assert_eq!(names(&r), ["창원", "진주", "통영"]);
        assert_eq!(rest, [("김해".to_string(), 0.5)]);
        assert_eq!(r[0].subs.len(), 2);
        assert_eq!(r[2].fc, Some(4.0));
        // 대표 관측소 값 — 창원 대표는 0 → 진주가 앞
        let (r, _) = pick(
            &sts,
            &fc,
            &ComboArgs {
                sigun_rep: true,
                scope: "all".into(),
                ..d.clone()
            },
        );
        assert_eq!((r[0].name.as_str(), r[0].total), ("진주", 5.0));
        // 전부 · 도 표준 순서
        let (r, rest) = pick(
            &sts,
            &fc,
            &ComboArgs {
                scope: "all".into(),
                fixed: true,
                ..d.clone()
            },
        );
        assert_eq!(names(&r), ["창원", "진주", "통영", "김해"]);
        assert!(rest.is_empty());
        // 상위 2개 · 최근 1시간 순
        let (r, _) = pick(
            &sts,
            &fc,
            &ComboArgs {
                scope: "top".into(),
                top_n: 2,
                rank_by: "h1".into(),
                ..d.clone()
            },
        );
        assert_eq!(names(&r), ["창원", "진주"]);
        // 지금까지+앞으로 순 — 통영(0+4)이 김해(0.5) 앞
        let (r, _) = pick(
            &sts,
            &fc,
            &ComboArgs {
                scope: "all".into(),
                rank_by: "total_fc".into(),
                ..d.clone()
            },
        );
        assert_eq!(names(&r), ["창원", "진주", "통영", "김해"]);
        // 시군별 N개소 — 1곳 + 대표(순위 밖)
        let (r, _) = pick(
            &sts,
            &fc,
            &ComboArgs {
                unit: "sigun_daw".into(),
                per_sigun: 1,
                scope: "all".into(),
                ..d.clone()
            },
        );
        let g: Vec<(&str, bool)> = r[0].subs.iter().map(|x| (x.name.as_str(), x.rep)).collect();
        assert_eq!(g, [("가", false), ("창원", true)]);
        assert_eq!(r[0].h1, Some(2.0));
        let (r, _) = pick(
            &sts,
            &fc,
            &ComboArgs {
                unit: "sigun_daw".into(),
                per_sigun: 1,
                rep_always: false,
                ..d.clone()
            },
        );
        assert_eq!(r[0].subs.len(), 1);
        // 다우지점 — 시군 무관 많은 순, 비 없는 지점 빼고, N개
        let (r, rest) = pick(
            &sts,
            &fc,
            &ComboArgs {
                unit: "daw".into(),
                daw_n: 3,
                ..d.clone()
            },
        );
        assert_eq!(
            r.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            ["가", "나", "진주"]
        );
        assert!(rest.is_empty());
        let (r, _) = pick(
            &sts,
            &fc,
            &ComboArgs {
                unit: "daw".into(),
                daw_n: 0,
                ..d
            },
        );
        assert_eq!(r.len(), 4);
    }

    #[test]
    fn split_pages() {
        // 줄 10개 × 100 — 한 장에 다 안 들어간다(구획 시작 900, 끝 2288)
        let rh = vec![100.0; 10];
        let pri: Vec<usize> = (0..10).rev().collect();
        let now_h = |s: f32, t: bool| 104.0 + s + if t { 116.0 } else { 83.0 } + 17.0;
        let fc_h = |k: usize| 104.0 + 83.0 * k as f32 + 35.0;
        let one = split(&rh, &pri, false, 1, 900.0, 8, now_h, fc_h, LIM);
        assert!(one.fit && !one.two);
        assert!(one.p1.len() >= 2 && one.p1.len() < 10);
        assert!(one.p1.iter().all(|i| *i >= 10 - one.p1.len())); // 우선순위 앞쪽만, 번호 순
        assert_eq!(one.dropped.len() + one.p1.len(), 10);
        let two = split(&rh, &pri, false, 2, 900.0, 8, now_h, fc_h, LIM);
        assert!(two.two && two.dropped.is_empty());
        assert_eq!(two.p1.len() + two.p2.len(), 10);
        // 다 들어가면 2장을 골라도 한 장
        let fit = split(&rh[..2], &[0, 1], false, 2, 900.0, 8, now_h, fc_h, LIM);
        assert!(!fit.two && fit.p1 == [0, 1]);
    }
}
