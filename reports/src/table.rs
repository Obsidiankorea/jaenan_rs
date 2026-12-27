//! 누름틀 자리에 표를 새로 — 서버판 `emergency/rhwp_report.표만들기` · `두줄머리표` + `_natural_report.강수표구조`(시·군별 강우량 현황).
//!
//! 머리 줄은 회색 + 굵게, 숫자 칸은 오른쪽, 진한 칸은 흰 글자. 칸 색은 emergency/colors 와 같은 규칙.

use jaenan_core::rtable::{Table, Vals};
use jaenan_hwp::Doc;
use serde_json::json;

pub type Rgb = [u8; 3];
const HEADER_GRAY: Rgb = [217, 217, 217];
const RAMP_TOTAL: (Rgb, Rgb) = ([255, 248, 214], [191, 144, 0]);
const RAMP_GREEN: (Rgb, Rgb) = ([229, 245, 224], [0, 100, 40]);
const RAMP_HRSUM: (Rgb, Rgb) = ([228, 228, 248], [67, 56, 160]);
const HR_EDGES: [f64; 4] = [10.0, 20.0, 30.0, 50.0];
const HR_RGB: [Rgb; 5] = [
    [222, 235, 247],
    [158, 202, 225],
    [82, 157, 204],
    [33, 113, 181],
    [8, 69, 148],
];

#[derive(Clone, Debug, Default)]
pub struct Grid {
    /// 줄마다 칸 글자(머리 줄 포함)
    pub grid: Vec<Vec<String>>,
    /// 열 비율
    pub widths: Vec<f64>,
    pub header_rows: usize,
    /// 자료 줄마다 칸 색
    pub fills: Vec<Vec<Option<Rgb>>>,
    /// (행, 열, 시작, 끝) 윗첨자
    pub sups: Vec<(usize, usize, usize, usize)>,
    /// (행0, 열0, 행1, 열1) — 아래 · 오른쪽 것부터
    pub merges: Vec<(u16, u16, u16, u16)>,
    /// 표 높이 mm(줄마다 같은 높이)
    pub fill_mm: Option<f64>,
    pub pt: Option<f64>,
}

pub fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}
pub fn is_dark(c: Rgb) -> bool {
    (0.299 * c[0] as f64 + 0.587 * c[1] as f64 + 0.114 * c[2] as f64) < 140.0
}
fn py_round(x: f64) -> i64 {
    jaenan_core::short::py_round(x)
}

/// 누적강수 → 램프 상대 농도(자기 칸 최댓값 대비). floor 미만은 흰색(None)
pub fn ramp(v: f64, vmax: f64, r: (Rgb, Rgb), floor: f64) -> Option<Rgb> {
    if v.is_nan() || v <= 0.0 || v < floor || vmax <= 0.0 {
        return None;
    }
    let t = (v / vmax).min(1.0);
    let (lo, hi) = r;
    Some([0, 1, 2].map(|i| py_round(lo[i] as f64 + (hi[i] as f64 - lo[i] as f64) * t) as u8))
}
/// 시우량 → 파랑 5단계(5mm 미만 흰색)
pub fn hr_rgb(v: f64) -> Option<Rgb> {
    if v.is_nan() || v < 5.0 {
        return None;
    }
    Some(HR_RGB[HR_EDGES.iter().filter(|e| v >= **e).count()])
}
/// 못 받은 강수량(NaN)을 찍는 글 — 비가 안 온 '-' 와 다르게
pub const LOST_MM: &str = "결측";
/// 빨간 글씨 한 조각 — 자료를 못 받은 칸
pub fn red(t: impl Into<String>) -> Vec<jaenan_hwp::Run> {
    vec![jaenan_hwp::Run {
        text: t.into(),
        color: Some("#ff0000".into()),
        ..Default::default()
    }]
}
/// 못 받았다는 칸인가 — 표에서 빨갛게
fn is_lost(t: &str) -> bool {
    t == LOST_MM || t == crate::UNKNOWN || t.contains("받지 못함")
}

/// 강수량 글 — 0 은 '-', 못 받은 것은 '결측', 그 밖은 소수 한 자리
pub fn mm(v: f64) -> String {
    if v.is_nan() {
        LOST_MM.into()
    } else if v != 0.0 {
        format!("{v:.1}")
    } else {
        "-".into()
    }
}

fn is_num(t: &str) -> bool {
    let s = t.replace(['.', '-'], "");
    t == "-" || (!s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
}

/// 누름틀 field 뒤에 표를 새로 만들어 채운다(표만들기)
pub fn make(doc: &mut Doc, field: &str, g: &Grid) -> Result<(), String> {
    let (nrow, ncol) = (g.grid.len(), g.grid[0].len());
    let sum: f64 = g.widths.iter().sum();
    let mut w: Vec<f64> = g
        .widths
        .iter()
        .map(|x| (x / sum * 100.0 * 100.0).round() / 100.0)
        .collect();
    let rest: f64 = w[..ncol - 1].iter().sum();
    w[ncol - 1] = ((100.0 - rest) * 100.0).round() / 100.0;
    let t = doc.insert_table_at_field(field, nrow as u16, ncol as u16, &w)?;
    for (r, row) in g.grid.iter().enumerate() {
        for (c, s) in row.iter().enumerate() {
            if !s.is_empty() {
                doc.set_cell_text(&t, r as u16, c as u16, s)?;
                doc.cell_char(
                    &t,
                    r as u16,
                    c as u16,
                    json!({"textColor": if is_lost(s) { "#ff0000" } else { "#000000" }, "bold": false, "italic": false}),
                    None,
                )?; // keepStyle 끔 = 검정 글씨
            }
        }
    }
    let mut font = json!({});
    if let Some(pt) = g.pt {
        font["fontSize"] = json!((pt * 100.0).round() as i64);
    }
    for (r, row) in g.grid.iter().enumerate() {
        for (c, s) in row.iter().enumerate() {
            if !s.is_empty() {
                let mut p = font.clone();
                if r < g.header_rows {
                    p["bold"] = json!(true);
                }
                if s == crate::UNKNOWN {
                    p["fontSize"] = json!(800); // 시군 칸이 좁아 표 글씨 크기로는 '미확 / 인' 두 줄로 꺾인다
                }
                let _ = doc.cell_char(&t, r as u16, c as u16, p, Some("맑은 고딕"));
            }
        }
    }
    for r in 0..g.header_rows {
        for c in 0..ncol {
            let _ = doc.cell_fill(&t, r as u16, c as u16, &hex(HEADER_GRAY));
        }
    }
    for (ri, row) in g.grid[g.header_rows..].iter().enumerate() {
        let r = (g.header_rows + ri) as u16;
        for (c, s) in row.iter().enumerate() {
            if let Some(Some(rgb)) = g.fills.get(ri).and_then(|f| f.get(c))
                && *rgb != [255, 255, 255]
            {
                let _ = doc.cell_fill(&t, r, c as u16, &hex(*rgb));
                if !s.is_empty() && is_dark(*rgb) {
                    let _ = doc.cell_char(&t, r, c as u16, json!({"textColor": "#ffffff"}), None);
                }
            }
            if !s.is_empty() && (is_num(s) || s == LOST_MM) {
                let _ = doc.cell_para(&t, r, c as u16, json!({"alignment": "right"}));
            }
        }
    }
    if let Some(h) = g.fill_mm {
        let hh = (h / nrow as f64 * 283.46).round() as i64;
        for r in 0..nrow {
            let _ = doc.cell_props(&t, r as u16, 0, json!({"height": hh}));
        }
    }
    for &(r, c, a, b) in &g.sups {
        let _ = doc.cell_char_range(&t, r as u16, c as u16, json!({"superscript": true}), a, b);
    }
    for &(r0, c0, r1, c1) in &g.merges {
        let _ = doc.merge(&t, r0, c0, r1, c1);
    }
    Ok(())
}

fn sigun_name(s: &str) -> String {
    let i = jaenan_core::SIGUN
        .iter()
        .position(|x| *x == s)
        .unwrap_or(99);
    format!("{s}{}", if i < 8 { "시" } else { "군" })
}
fn mmdd(d: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    format!("{:02}/{:02}", d.month(), d.day())
}
fn col_max(vs: impl Iterator<Item = f64>) -> f64 {
    vs.filter(|v| *v != 0.0).fold(0.0, f64::max)
}

/// 자연재난과 '시·군별 강우량 현황' 표 — 구분 | 전날(들) | 오늘 시간대 … | 금일누계 | 총계 | 다우지점(강수표구조 → 두줄머리표)
pub fn rain_grid(t: &Table) -> Grid {
    use chrono::Duration;
    let hours = t.hours;
    let hl: Vec<String> = t.cols.iter().map(|c| c.label.clone()).collect();
    let n = hl.len();
    let has_prev = !t.prev_label.is_empty() && hours.is_none();
    let has_total = t.show_total;
    let mut ncol = 1;
    let prev_c = has_prev.then(|| {
        ncol += 1;
        ncol - 1
    });
    let h0 = ncol;
    ncol += n;
    let today_c = ncol;
    ncol += 1;
    let total_c = has_total.then(|| {
        ncol += 1;
        ncol - 1
    });
    let daw_c = ncol;
    ncol += 1;
    let (mut top, mut sub) = (vec![String::new(); ncol], vec![String::new(); ncol]);
    top[0] = "구분".into();
    if let Some(pc) = prev_c {
        let first = t.base.date() - Duration::days(t.days - 1);
        let last = t.base.date() - Duration::days(1);
        use chrono::Datelike;
        top[pc] = if first == last {
            mmdd(first)
        } else if first.month() == last.month() {
            format!("{}~{:02}", mmdd(first), last.day())
        } else {
            format!("{}~{}", mmdd(first), mmdd(last))
        };
    }
    let group = match hours {
        Some(h) => format!("최근 {h}시간"),
        None => mmdd(t.base.date()),
    };
    if n > 0 {
        top[h0] = group;
        for (i, h) in hl.iter().enumerate() {
            sub[h0 + i] = h.clone();
        }
        top[today_c] = "금일누계".into();
    } else {
        top[today_c] = group;
        sub[today_c] = "금일누계".into();
    }
    if let Some(tc) = total_c {
        top[tc] = match hours {
            Some(h) => format!("{h}시간 누계"),
            None => "총계".into(),
        };
    }
    top[daw_c] = "다우지점".into();
    let mut vmerge = vec![0];
    vmerge.extend(prev_c);
    if n > 0 {
        vmerge.push(today_c);
    }
    vmerge.extend(total_c);
    vmerge.push(daw_c);
    let rws = &t.rows;
    let mx_total = col_max(rws.iter().map(|r| r.v.total));
    let mx_today = col_max(rws.iter().map(|r| r.v.today));
    let mx_prev = col_max(rws.iter().map(|r| r.v.prev));
    let hmx: Vec<f64> = t
        .cols
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if c.is_group() {
                rws.iter()
                    .map(|r| r.v.cols[i])
                    .fold(f64::NEG_INFINITY, f64::max)
                    .max(0.0)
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
    let line = |name: String, v: &Vals, paint: bool| -> (Vec<String>, Vec<Option<Rgb>>) {
        let (mut vals, mut fills) = (vec![name], vec![None]);
        if has_prev {
            vals.push(mm(v.prev));
            fills.push(if paint {
                ramp(v.prev, mx_prev, RAMP_GREEN, 10.0)
            } else {
                None
            });
        }
        for (i, c) in v.cols.iter().enumerate() {
            vals.push(mm(*c));
            fills.push(if paint { hfill(i, *c) } else { None });
        }
        vals.push(mm(v.today));
        fills.push(if paint {
            ramp(v.today, mx_today, RAMP_GREEN, 10.0)
        } else {
            None
        });
        if has_total {
            vals.push(mm(v.total));
            fills.push(if paint {
                ramp(v.total, mx_total, RAMP_TOTAL, 10.0)
            } else {
                None
            });
        }
        (vals, fills)
    };
    let (mut avg, mut avgf) = line("평균".into(), &t.avg, false);
    avg.push(String::new());
    avgf.push(None);
    let mut grid = vec![top, sub, avg];
    let mut fills = vec![avgf];
    let mut sups = vec![];
    let part_col = t.part_idx.map(|p| h0 + p);
    for r in rws {
        let (mut vals, mut f) = line(sigun_name(&r.sigun), &r.v, true);
        vals.push(match &r.daw {
            Some((nm, v)) if *v > 0.0 => format!("{nm}({})", mm(*v)),
            Some((_, v)) if v.is_nan() => LOST_MM.into(),
            _ => String::new(),
        });
        f.push(None);
        if let (Some(pc), Some(off)) = (part_col, r.part_off)
            && off != 0
        {
            let v = mm(r.v.cols[t.part_idx.unwrap()]);
            if v != "-" {
                let txt = format!("{v}{off}");
                sups.push((grid.len(), pc, v.chars().count(), txt.chars().count()));
                vals[pc] = txt;
            }
        }
        grid.push(vals);
        fills.push(f);
    }
    let mut widths = vec![1.1];
    if has_prev {
        widths.push(1.1);
    }
    widths.extend(std::iter::repeat_n(0.8, n));
    widths.push(1.1);
    if has_total {
        widths.push(1.0);
    }
    widths.push(1.9);
    let mut merges: Vec<(u16, u16, u16, u16)> = vec![];
    if let Some(m) = jaenan_core::rtable::missing(t) {
        // 못 받은 조각이 있으면 맨 아래 한 줄로
        let mut row = vec![String::new(); ncol];
        row[0] = format!("※ 강수 자료 일부({m})를 받지 못함 — '결측' 칸은 직접 확인");
        let r = grid.len() as u16;
        merges.push((r, 0, r, ncol as u16 - 1));
        grid.push(row);
        fills.push(vec![None; ncol]);
    }
    if n >= 2 {
        merges.push((0, h0 as u16, 0, (h0 + n - 1) as u16));
    }
    let mut vm = vmerge.clone();
    vm.sort_by(|a, b| b.cmp(a));
    merges.extend(vm.into_iter().map(|c| (0, c as u16, 1, c as u16)));
    Grid {
        grid,
        widths,
        header_rows: 2,
        fills,
        sups,
        merges,
        fill_mm: None,
        pt: None,
    }
}
