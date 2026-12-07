//! 3일 기온표 — 시군별 일 최고기온(11~3월은 최저) 3일 + 내일 예상 + 대표지점 외 AWS. 서버판 `daily_temp.render_temp_image`(server/jobs.기온표).
//!
//! 자료: sfc_aws_day(전 지점 3일, 한 번) · fct_afs_dl(전국 한 번, 같은 칸은 최신 발표). 색조는 엑셀 3색(파랑 → 노랑 → 빨강).

use crate::kakao::{Canvas, H, V};
use chrono::{Datelike, Duration, NaiveDate};
use jaenan_core::{Ctx, REP_STN, SIGUN, kma};
use std::collections::HashMap;

const API: &str = "https://apihub-pub.kma.go.kr/api";
const MISSING: f64 = -50.0;
/// 대표지점 외 목록에서 뺄 산악 지점(가야산 · 지리산)
const MOUNTAIN: [&str; 2] = ["311", "872"];

pub struct TempArgs {
    /// 대표지점 외 AWS 몇 곳(0~20, 기본 6)
    pub extra_n: usize,
}
impl Default for TempArgs {
    fn default() -> Self {
        Self { extra_n: 6 }
    }
}

pub fn is_winter(d: NaiveDate) -> bool {
    matches!(d.month(), 11 | 12 | 1 | 2 | 3)
}

/// sfc_aws_day → {지점: {YYYYMMDD: 값}}
fn fetch_daily(
    ctx: &mut Ctx,
    obs: &str,
    d0: NaiveDate,
    d1: NaiveDate,
) -> HashMap<String, HashMap<String, f64>> {
    let url = format!(
        "{API}/typ01/url/sfc_aws_day.php?tm1={}&tm2={}&obs={obs}&stn=0&disp=0&help=0&authKey=",
        d0.format("%Y%m%d"),
        d1.format("%Y%m%d")
    );
    let mut out: HashMap<String, HashMap<String, f64>> = HashMap::new();
    let Some(t) = kma::get_text(ctx.fetch, &url) else {
        return out;
    };
    for l in t.split('\n') {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 6 {
            continue;
        }
        let Ok(v) = f[5].parse::<f64>() else { continue };
        if v <= MISSING {
            continue;
        }
        out.entry(f[1].to_string())
            .or_default()
            .insert(f[0].to_string(), v);
    }
    out
}

/// 단기예보 그 날 최고(겨울 = 최저) → {구역: 값} — 같은 칸은 최신 발표
fn fetch_forecast(ctx: &mut Ctx, day: NaiveDate, winter: bool) -> HashMap<String, f64> {
    let want = format!(
        "{}{}",
        day.format("%Y%m%d"),
        if winter { "0000" } else { "1200" }
    );
    let url = format!("{API}/typ01/url/fct_afs_dl.php?reg=&tmfc1=&tmfc2=&disp=0&help=0&authKey=");
    let mut best: HashMap<String, (String, f64)> = HashMap::new();
    let Some(t) = kma::get_text(ctx.fetch, &url) else {
        return HashMap::new();
    };
    for l in t.split('\n') {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 13 || f[2] != want {
            continue;
        }
        let Ok(ta) = f[12].parse::<f64>() else {
            continue;
        };
        if ta <= MISSING {
            continue;
        }
        if best.get(f[0]).is_none_or(|p| f[1] > p.0.as_str()) {
            best.insert(f[0].to_string(), (f[1].to_string(), ta));
        }
    }
    best.into_iter().map(|(k, v)| (k, v.1)).collect()
}

/// 표 자료
pub struct TempData {
    pub days: Vec<NaiveDate>,
    pub tomorrow: Option<NaiveDate>,
    pub winter: bool,
    #[allow(clippy::type_complexity)]
    pub rows: Vec<(&'static str, Vec<Option<f64>>, Option<f64>)>,
    pub extras: Vec<(String, f64)>,
}

pub fn build(ctx: &mut Ctx, root: &std::path::Path, extra_n: usize) -> TempData {
    let today = ctx.now.date();
    let days: Vec<NaiveDate> = (0..3).map(|i| today - Duration::days(2 - i)).collect();
    let winter = is_winter(today);
    let daily = fetch_daily(
        ctx,
        if winter { "ta_min" } else { "ta_max" },
        days[0],
        days[2],
    );
    let keys: Vec<String> = days
        .iter()
        .map(|d| d.format("%Y%m%d").to_string())
        .collect();
    let tomorrow = today + Duration::days(1);
    let fc = fetch_forecast(ctx, tomorrow, winter);
    let reg = |c: &str| {
        jaenan_core::short::REGS
            .iter()
            .find(|r| r.1 == c)
            .map(|r| r.0)
    };
    let rows = SIGUN
        .iter()
        .zip(REP_STN)
        .map(|(c, s)| {
            (
                *c,
                keys.iter()
                    .map(|k| daily.get(&s.to_string()).and_then(|m| m.get(k)).copied())
                    .collect(),
                reg(c).and_then(|r| fc.get(r)).copied(),
            )
        })
        .collect();
    let rep: Vec<String> = REP_STN.iter().map(|s| s.to_string()).collect();
    let mut cand: Vec<(String, f64)> = vec![];
    if let Ok(b) = std::fs::read(root.join("template/aws_stations.json"))
        && let Ok(j) = serde_json::from_slice::<serde_json::Value>(&b)
    {
        for s in j["stations"].as_array().into_iter().flatten() {
            let stn = s["stn"]
                .as_str()
                .map(String::from)
                .unwrap_or_else(|| s["stn"].to_string());
            if rep.contains(&stn) || MOUNTAIN.contains(&stn.as_str()) {
                continue;
            }
            let Some(v) = daily.get(&stn).and_then(|m| m.get(&keys[2])).copied() else {
                continue;
            };
            let name = s["name"].as_str().unwrap_or(&stn).to_string();
            let sg = s["sigun"].as_str().unwrap_or("");
            cand.push((
                if !sg.is_empty() && sg != name {
                    format!("{name}({sg})")
                } else {
                    name
                },
                v,
            ));
        }
    }
    // 여름 = 높은 순 / 겨울 = 낮은 순(같은 값은 차례 그대로)
    cand.sort_by(|a, b| {
        if winter {
            a.1.partial_cmp(&b.1)
        } else {
            b.1.partial_cmp(&a.1)
        }
        .unwrap_or(std::cmp::Ordering::Equal)
    });
    cand.truncate(extra_n);
    TempData {
        days,
        tomorrow: (!fc.is_empty()).then_some(tomorrow),
        winter,
        rows,
        extras: cand,
    }
}

fn lerp(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    [0, 1, 2]
        .map(|i| jaenan_core::short::py_round(a[i] as f64 + (b[i] as f64 - a[i] as f64) * t) as u8)
}
/// 파랑(낮음) → 노랑 → 빨강(높음)
pub fn color_scale(v: Option<f64>, lo: f64, hi: f64) -> [u8; 3] {
    let Some(v) = v else { return [255, 255, 255] };
    if hi <= lo {
        return [255, 255, 255];
    }
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    let (cold, mid, hot) = ([91, 155, 213], [255, 235, 132], [230, 74, 60]);
    if t < 0.5 {
        lerp(cold, mid, t / 0.5)
    } else {
        lerp(mid, hot, (t - 0.5) / 0.5)
    }
}
fn text_color(bg: [u8; 3]) -> [u8; 3] {
    if (0.299 * bg[0] as f64 + 0.587 * bg[1] as f64 + 0.114 * bg[2] as f64) < 140.0 {
        [255, 255, 255]
    } else {
        [0, 0, 0]
    }
}

/// 3일 기온표 PNG
pub fn make(ctx: &mut Ctx, root: &std::path::Path, a: &TempArgs) -> Result<Vec<u8>, String> {
    let d = build(ctx, root, a.extra_n);
    render(&d, ctx.now)
}

pub fn render(d: &TempData, now: chrono::NaiveDateTime) -> Result<Vec<u8>, String> {
    let kind = if d.winter { "최저" } else { "최고" };
    let (f_title, f_head, f_cell, f_small) = (19.0f32, 13.0f32, 15.0f32, 12.0f32);
    let gap = if d.tomorrow.is_some() { 16 } else { 0 };
    let (w_sigun, w_val) = (80i32, 78i32);
    let tbl_w =
        w_sigun + d.days.len() as i32 * w_val + if d.tomorrow.is_some() { gap + w_val } else { 0 };
    let (row_h, head_h, pad, title_h) = (26i32, 25i32, 12i32, 30i32);
    let title = if d.tomorrow.is_some() {
        format!("경남 시군별 일 {kind}기온 (최근 3일 + 내일 예상)")
    } else {
        format!("경남 시군별 일 {kind}기온 (최근 3일)")
    };
    let foot = if d.tomorrow.is_some() {
        format!(
            "기상청 AWS 일통계 · 내일은 단기예보 예상값(점선)  ·  생성 {}",
            now.format("%m/%d %H:%M")
        )
    } else {
        format!(
            "기상청 AWS 일통계(sfc_aws_day)  ·  생성 {}",
            now.format("%m/%d %H:%M")
        )
    };
    let last = d.days[d.days.len() - 1];
    let sub_title = format!(
        "※ 대표지점 외 AWS {} {} 순 ({}/{})",
        if d.winter {
            "일 최저기온"
        } else {
            "일 최고기온"
        },
        if d.winter { "낮은" } else { "높은" },
        last.month(),
        last.day()
    );
    let mut cv = Canvas::new(8, 8);
    let ex = &d.extras;
    let extra_cols = if ex.len() > 2 { 3 } else { ex.len().max(1) } as i32;
    let extra_cw = ex
        .iter()
        .map(|(n, v)| {
            cv.width(n, f_small, false) + cv.width(&format!("{v:.1}"), f_cell, false) + 34.0
        })
        .fold(120.0f32, f32::max);
    let mut need = vec![
        tbl_w as f32,
        cv.width(&title, f_title, true),
        cv.width(&foot, f_small, false),
    ];
    if !ex.is_empty() {
        need.push(cv.width(&sub_title, f_head, true));
        need.push(extra_cw * extra_cols as f32);
    }
    let body_w = need.iter().cloned().fold(0.0f32, f32::max) as i32;
    let extra_rows = if ex.is_empty() {
        0
    } else {
        (ex.len() as i32 + extra_cols - 1) / extra_cols
    };
    let extra_h = if ex.is_empty() {
        0
    } else {
        28 + 25 * extra_rows
    };
    let (w, h) = (
        body_w + pad * 2,
        title_h + head_h + row_h * d.rows.len() as i32 + extra_h + pad * 2 + 18,
    );
    cv = Canvas {
        img: image::RgbImage::from_pixel(w as u32, h as u32, image::Rgb([255, 255, 255])),
        fonts: cv.fonts.take(),
    };
    let rect = |cv: &mut Canvas,
                x0: i32,
                y0: i32,
                x1: i32,
                y1: i32,
                fill: Option<[u8; 3]>,
                line: Option<[u8; 3]>| {
        if let Some(f) = fill {
            cv.fill(
                x0 as f32,
                y0 as f32,
                (x1 + 1) as f32,
                (y1 + 1) as f32,
                f,
                1.0,
            );
        }
        if let Some(l) = line {
            cv.fill(
                x0 as f32,
                y0 as f32,
                (x1 + 1) as f32,
                (y0 + 1) as f32,
                l,
                1.0,
            );
            cv.fill(
                x0 as f32,
                y1 as f32,
                (x1 + 1) as f32,
                (y1 + 1) as f32,
                l,
                1.0,
            );
            cv.fill(
                x0 as f32,
                y0 as f32,
                (x0 + 1) as f32,
                (y1 + 1) as f32,
                l,
                1.0,
            );
            cv.fill(
                x1 as f32,
                y0 as f32,
                (x1 + 1) as f32,
                (y1 + 1) as f32,
                l,
                1.0,
            );
        }
    };
    // PIL center(): 글 윗선 = y + (h - 크기)/2 - 1
    let center = |cv: &mut Canvas,
                  s: &str,
                  x: i32,
                  y: i32,
                  cw: i32,
                  ch: i32,
                  sz: f32,
                  bold: bool,
                  c: [u8; 3]| {
        cv.text(
            s,
            x as f32 + cw as f32 / 2.0,
            y as f32 + (ch as f32 - sz) / 2.0 - 1.0,
            sz,
            bold,
            c,
            H::Center,
            V::Top,
        );
    };
    cv.text(
        &title,
        pad as f32,
        6.0,
        f_title,
        true,
        [0, 0, 0],
        H::Left,
        V::Top,
    );
    let mut y = title_h;
    let vals: Vec<f64> = d
        .rows
        .iter()
        .flat_map(|(_, c, f)| c.iter().copied().chain(std::iter::once(*f)))
        .flatten()
        .collect();
    let (lo, hi) = if vals.is_empty() {
        (0.0, 1.0)
    } else {
        (
            vals.iter().cloned().fold(f64::INFINITY, f64::min),
            vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    let (grid, head_bg, fc_head_bg, fc_edge) = (
        [170, 170, 170],
        [232, 232, 232],
        [222, 232, 245],
        [90, 120, 170],
    );
    let fc_x = pad + w_sigun + d.days.len() as i32 * w_val + gap;
    let tbl_top = y;
    let mut x = pad;
    rect(
        &mut cv,
        x,
        y,
        x + w_sigun,
        y + head_h,
        Some(head_bg),
        Some(grid),
    );
    center(
        &mut cv,
        "시군",
        x,
        y,
        w_sigun,
        head_h,
        f_head,
        true,
        [0, 0, 0],
    );
    x += w_sigun;
    for dt in &d.days {
        rect(
            &mut cv,
            x,
            y,
            x + w_val,
            y + head_h,
            Some(head_bg),
            Some(grid),
        );
        center(
            &mut cv,
            &format!("{}/{}", dt.month(), dt.day()),
            x,
            y,
            w_val,
            head_h,
            f_head,
            true,
            [0, 0, 0],
        );
        x += w_val;
    }
    if let Some(tm) = d.tomorrow {
        rect(
            &mut cv,
            fc_x,
            y,
            fc_x + w_val,
            y + head_h,
            Some(fc_head_bg),
            Some(fc_edge),
        );
        center(
            &mut cv,
            &format!("{}/{} 예상", tm.month(), tm.day()),
            fc_x,
            y,
            w_val,
            head_h,
            f_small,
            false,
            [25, 60, 120],
        );
    }
    y += head_h;
    let dashed = |cv: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3]| {
        for xx in (x0..x1).step_by(6) {
            cv.fill(
                xx as f32,
                y0 as f32,
                ((xx + 3).min(x1) + 1) as f32,
                (y0 + 1) as f32,
                c,
                1.0,
            );
            cv.fill(
                xx as f32,
                y1 as f32,
                ((xx + 3).min(x1) + 1) as f32,
                (y1 + 1) as f32,
                c,
                1.0,
            );
        }
        for yy in (y0..y1).step_by(6) {
            cv.fill(
                x0 as f32,
                yy as f32,
                (x0 + 1) as f32,
                ((yy + 3).min(y1) + 1) as f32,
                c,
                1.0,
            );
            cv.fill(
                x1 as f32,
                yy as f32,
                (x1 + 1) as f32,
                ((yy + 3).min(y1) + 1) as f32,
                c,
                1.0,
            );
        }
    };
    for (sg, cells, fc) in &d.rows {
        let mut x = pad;
        rect(
            &mut cv,
            x,
            y,
            x + w_sigun,
            y + row_h,
            Some([248, 248, 248]),
            Some(grid),
        );
        center(&mut cv, sg, x, y, w_sigun, row_h, f_head, true, [0, 0, 0]);
        x += w_sigun;
        for v in cells {
            let bg = color_scale(*v, lo, hi);
            rect(&mut cv, x, y, x + w_val, y + row_h, Some(bg), Some(grid));
            center(
                &mut cv,
                &v.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into()),
                x,
                y,
                w_val,
                row_h,
                f_cell,
                false,
                text_color(bg),
            );
            x += w_val;
        }
        if d.tomorrow.is_some() {
            let bg = color_scale(*fc, lo, hi);
            rect(&mut cv, fc_x, y, fc_x + w_val, y + row_h, Some(bg), None);
            dashed(&mut cv, fc_x, y, fc_x + w_val, y + row_h, fc_edge);
            center(
                &mut cv,
                &fc.map(|v| format!("~{v:.0}")).unwrap_or_else(|| "-".into()),
                fc_x,
                y,
                w_val,
                row_h,
                f_cell,
                false,
                text_color(bg),
            );
        }
        y += row_h;
    }
    if d.tomorrow.is_some() {
        let sx = fc_x - gap / 2;
        for yy in (tbl_top..y).step_by(6) {
            cv.fill(
                sx as f32,
                yy as f32,
                (sx + 1) as f32,
                ((yy + 3).min(y) + 1) as f32,
                [150, 150, 150],
                1.0,
            );
        }
    }
    if !ex.is_empty() {
        y += 8;
        cv.text(
            &sub_title,
            pad as f32,
            y as f32,
            f_head,
            true,
            [60, 60, 60],
            H::Left,
            V::Top,
        );
        y += 21;
        let cw = body_w / extra_cols;
        for (i, (name, v)) in ex.iter().enumerate() {
            let (r, c) = (i as i32 / extra_cols, i as i32 % extra_cols);
            let x = pad + c * cw;
            let yy = y + r * 25;
            let bg = color_scale(Some(*v), lo, hi);
            rect(&mut cv, x, yy, x + cw - 6, yy + 22, Some(bg), Some(grid));
            let tc = text_color(bg);
            cv.text(
                name,
                (x + 7) as f32,
                (yy + 4) as f32,
                f_small,
                false,
                tc,
                H::Left,
                V::Top,
            );
            let vs = format!("{v:.1}");
            cv.text(
                &vs,
                (x + cw - 6 - 9) as f32,
                (yy + 3) as f32,
                f_cell,
                false,
                tc,
                H::Right,
                V::Top,
            );
        }
    }
    cv.text(
        &foot,
        pad as f32,
        (h - 17) as f32,
        f_small,
        false,
        [150, 150, 150],
        H::Left,
        V::Top,
    );
    cv.png()
}
