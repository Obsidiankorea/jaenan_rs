//! 단기예보(육상, fct_afs_dl2) — +0~+3 기온(오전 최저 · 오후 최고 · 범위), +1~+3 날씨 · 강수확률, 그글피(+4) 덮기.
//! 파이썬 확인_단기예보_발표 · _단기_URL · process_short_term_temperature_and_set_variables ·
//! process_short_term_forecast_and_set_variables · apply_short_term_plus4 · _오늘낮_앞발표_기온.
//!
//! ⚠️ '최신을 달라'(tmfc 없이)에 기대지 않는다 — 어제 · 오늘 발표를 범위로 물어 실제로 올라온 가장 새 발표를 콕 집는다
//!    (2026.10.7. 17시 보고의 글피가 11시 발표로 들어갔다).

use crate::{Ctx, Values, kma};
use chrono::{Duration, NaiveDate};
use regex::Regex;
use std::sync::LazyLock;

/// 경남 18개 시군 단기예보 구역(kma_util.예보구역_시군)
pub const REGS: [(&str, &str); 18] = [
    ("11H20102", "양산"),
    ("11H20301", "창원"),
    ("11H20304", "김해"),
    ("11H20401", "통영"),
    ("11H20402", "사천"),
    ("11H20403", "거제"),
    ("11H20404", "고성"),
    ("11H20405", "남해"),
    ("11H20501", "함양"),
    ("11H20502", "거창"),
    ("11H20503", "합천"),
    ("11H20601", "밀양"),
    ("11H20602", "의령"),
    ("11H20603", "함안"),
    ("11H20604", "창녕"),
    ("11H20701", "진주"),
    ("11H20703", "하동"),
    ("11H20704", "산청"),
];
const ISSUES: [u32; 3] = [5, 11, 17];
static PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""[^"]*"|\S+"#).unwrap());

#[derive(Clone, Debug)]
pub struct Row {
    pub reg: String,
    pub tm_ef: String,
    /// TA — 숫자가 아니면 None(pandas to_numeric errors='coerce')
    pub ta: Option<f64>,
    pub st: String,
    /// WF — 따옴표를 떼고 빈칸은 '_'
    pub wf: String,
}

/// 파이썬 round(x) — 반올림은 짝수 쪽(banker's)
pub fn py_round(x: f64) -> i64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 {
        (2.0 * (x / 2.0).round()) as i64
    } else {
        r as i64
    }
}

/// 원문 → 경남 18개 시군 행(파이썬 get_short_term_*_data + filter_short_term_*_data)
pub fn parse(text: &str) -> Vec<Row> {
    let lines: Vec<&str> = text.trim().split('\n').collect();
    if lines.len() < 3 {
        return vec![];
    }
    let h = lines[1].trim();
    let h = h.strip_prefix('#').unwrap_or(h).trim();
    let heads: Vec<&str> = h.split_whitespace().collect();
    let col = |n: &str| heads.iter().position(|x| *x == n);
    let (Some(ireg), Some(ief)) = (col("REG_ID"), col("TM_EF")) else {
        return vec![];
    };
    let (ita, ist, iwf) = (col("TA"), col("ST"), col("WF"));
    let mut out = vec![];
    for ln in &lines[2..] {
        let ln = ln.trim();
        if ln.is_empty() || ln.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = PART.find_iter(ln).map(|m| m.as_str()).collect();
        if parts.len() < heads.len() {
            continue;
        }
        let reg = parts[ireg];
        if !REGS.iter().any(|(r, _)| *r == reg) {
            continue;
        }
        out.push(Row {
            reg: reg.into(),
            tm_ef: parts[ief].into(),
            ta: ita.and_then(|i| parts[i].parse::<f64>().ok()),
            st: ist.map(|i| parts[i].to_string()).unwrap_or_default(),
            wf: iwf
                .map(|i| parts[i].trim_matches('"').replace(' ', "_"))
                .unwrap_or_default(),
        });
    }
    out
}

/// API 에 실제로 올라온 가장 새 발표시각(창원 한 구역을 어제 00시~오늘 23시로) — 못 물으면 None
pub fn latest_issue(ctx: &mut Ctx) -> Option<String> {
    let now = ctx.now;
    let url = format!(
        "{}/api/typ01/url/fct_afs_dl2.php?reg=11H20301&tmfc1={}00&tmfc2={}23&disp=0&help=0&authKey=",
        kma::HOST,
        (now - Duration::days(1)).format("%Y%m%d"),
        now.format("%Y%m%d")
    );
    let t = kma::get_text(ctx.fetch, &url)?;
    t.lines()
        .filter(|l| l.starts_with("11H20301"))
        .filter_map(|l| l.split_whitespace().nth(1).map(String::from))
        .max()
}

/// 발표 하나의 전국 파일(`tf10` = YYYYMMDDHH, 비우면 기상청이 고르는 것 — 새 발표가 나와도 한참 옛 발표를 준다)
pub fn url_for(tf10: &str) -> String {
    let tm = if tf10.is_empty() {
        String::new()
    } else {
        format!("&tmfc1={tf10}&tmfc2={tf10}")
    };
    format!(
        "{}/api/typ01/url/fct_afs_dl2.php?reg={tm}&disp=0&help=0&authKey=",
        kma::HOST
    )
}

fn rows(ctx: &mut Ctx, url: &str) -> Vec<Row> {
    kma::get_text(ctx.fetch, url)
        .map(|t| parse(&t))
        .unwrap_or_default()
}

/// 보고서 기준일(시까지 — 파이썬 _기준일)
fn base_day(ctx: &Ctx) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(ctx.tm.get(..8)?, "%Y%m%d").ok()
}

/// 오늘 낮(12시)이 이번 발표에 없을 때 — 바로 앞 발표(11시 → 05시)의 낮 기온들
fn today_noon_from_earlier(ctx: &mut Ctx, issue: &str, today: &str) -> Vec<f64> {
    for h in ISSUES.iter().rev() {
        let tf = format!("{today}{h:02}");
        if !issue.is_empty() && tf.as_str() >= &issue[..10.min(issue.len())] {
            continue;
        }
        let rs = rows(ctx, &url_for(&tf));
        let noon: Vec<f64> = rs
            .iter()
            .filter(|r| r.tm_ef.get(..10) == Some(&format!("{today}12")))
            .filter_map(|r| r.ta)
            .filter(|t| (-50.0..=50.0).contains(t))
            .collect();
        if !noon.is_empty() {
            return noon;
        }
    }
    vec![]
}

/// 단기예보 몫 칸을 채운다. 기온(+Nc1 등)은 중간값으로 `mid` 에 남긴다 — 중기 · 관측이 덮을 수 있게
pub struct Short {
    /// (+Nc1, ++Nc1, +Nc2, ++Nc2) N=0..3 — "none" 이면 없음
    pub c: [[String; 4]; 4],
    pub morning: [String; 4],
    pub afternoon: [String; 4],
    /// +1~+3 날씨 · 강수확률 (w1, w2, g1, g2)
    pub wg: [[String; 4]; 3],
    /// 그글피(+4) — 단기예보가 그날을 담고 있을 때만 (w1, w2, g1, g2, c1, c2)
    pub plus4: [Option<String>; 6],
    /// 쓴 발표 시각('YYYYMMDDHHMM' — 못 물으면 빈 글)
    pub issue: String,
}

fn none() -> String {
    "none".into()
}

pub fn run(ctx: &mut Ctx) -> Short {
    let mut s = Short {
        c: std::array::from_fn(|_| std::array::from_fn(|_| none())),
        morning: std::array::from_fn(|_| none()),
        afternoon: std::array::from_fn(|_| none()),
        wg: std::array::from_fn(|_| std::array::from_fn(|_| none())),
        plus4: Default::default(),
        issue: String::new(),
    };
    let issue = latest_issue(ctx).unwrap_or_default();
    s.issue = issue.clone();
    let tf10: String = issue.chars().take(10).collect();
    let Some(base) = base_day(ctx) else { return s };

    // ── 기온 ──
    let all = rows(ctx, &url_for(&tf10));
    let valid: Vec<&Row> = all
        .iter()
        .filter(|r| r.ta.is_some_and(|t| (-50.0..=50.0).contains(&t)))
        .collect();
    if !valid.is_empty() {
        for d in 0..4 {
            let day = (base + Duration::days(d as i64))
                .format("%Y%m%d")
                .to_string();
            let pick = |hh: &str| -> Vec<f64> {
                valid
                    .iter()
                    .filter(|r| r.tm_ef.len() >= 10 && r.tm_ef[..8] == day && &r.tm_ef[8..10] == hh)
                    .map(|r| r.ta.unwrap())
                    .collect()
            };
            let morning = pick("00");
            let mut afternoon = pick("12");
            if d == 0 && afternoon.is_empty() {
                afternoon = today_noon_from_earlier(ctx, &issue, &day);
            }
            let mn = |v: &[f64]| v.iter().cloned().fold(f64::INFINITY, f64::min);
            let mx = |v: &[f64]| v.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            if !morning.is_empty() {
                let (lo, hi) = (mn(&morning) as i64, mx(&morning) as i64);
                s.c[d][0] = lo.to_string();
                s.c[d][1] = hi.to_string();
                if d > 0 {
                    s.morning[d] = format!("{lo}~{hi}℃");
                }
            }
            if !afternoon.is_empty() {
                let (lo, hi) = (mn(&afternoon) as i64, mx(&afternoon) as i64);
                s.c[d][3] = lo.to_string();
                s.c[d][2] = hi.to_string();
                s.afternoon[d] = format!("{lo}~{hi}℃");
            }
        }
    }

    // ── 날씨 · 강수확률(+1~+3) — 같은 발표를 다시 받는다(파이썬도 따로 부른다) ──
    let fc = rows(ctx, &url_for(&tf10));
    let wf_summary = |rs: &[&Row]| -> Option<String> {
        let mut order: Vec<(String, usize)> = vec![];
        for r in rs {
            let w = r.wf.as_str();
            if w.is_empty() || matches!(w, "nan" | "-99" | "None" | "null") {
                continue;
            }
            match order.iter_mut().find(|(k, _)| k == w) {
                Some(x) => x.1 += 1,
                None => order.push((w.to_string(), 1)),
            }
        }
        (!order.is_empty()).then(|| {
            order
                .iter()
                .map(|(w, n)| format!("{w}{n}"))
                .collect::<Vec<_>>()
                .join(",")
        })
    };
    let st_avg = |rs: &[&Row]| -> Option<String> {
        let v: Vec<f64> = rs
            .iter()
            .filter(|r| !matches!(r.st.as_str(), "" | "nan" | "-99" | "None"))
            .filter_map(|r| r.st.parse::<f64>().ok())
            .filter(|x| (0.0..=100.0).contains(x))
            .collect();
        (!v.is_empty()).then(|| py_round(v.iter().sum::<f64>() / v.len() as f64).to_string())
    };
    for d in 1..4 {
        for (k, hh) in ["00", "12"].iter().enumerate() {
            let key = format!(
                "{}{hh}00",
                (base + Duration::days(d as i64)).format("%Y%m%d")
            );
            let rs: Vec<&Row> = fc.iter().filter(|r| r.tm_ef == key).collect();
            if rs.is_empty() {
                continue;
            }
            if let Some(w) = wf_summary(&rs) {
                s.wg[d - 1][k] = w;
            }
            if let Some(g) = st_avg(&rs) {
                s.wg[d - 1][2 + k] = g;
            }
        }
    }
    // ── 그글피(+4) — 17시 단기예보는 그글피까지 나온다 ──
    let day4 = (base + Duration::days(4)).format("%Y%m%d").to_string();
    for (k, hh) in ["00", "12"].iter().enumerate() {
        let rs: Vec<&Row> = fc
            .iter()
            .filter(|r| r.tm_ef.get(..8) == Some(&day4) && r.tm_ef.get(8..10) == Some(*hh))
            .collect();
        if rs.is_empty() {
            continue;
        }
        s.plus4[k] = wf_summary(&rs);
        s.plus4[2 + k] = st_avg(&rs);
        let ta: Vec<f64> = rs
            .iter()
            .filter_map(|r| r.ta)
            .filter(|t| (-50.0..=50.0).contains(t))
            .collect();
        if !ta.is_empty() {
            s.plus4[4 + k] = Some(
                if k == 0 {
                    ta.iter().cloned().fold(f64::INFINITY, f64::min) as i64
                } else {
                    ta.iter().cloned().fold(f64::NEG_INFINITY, f64::max) as i64
                }
                .to_string(),
            );
        }
    }
    s
}

/// 단기예보 칸(파이썬 fill_text_fields 의 +Nc · ++Nc · +Ncc · 오전/오후최저최고 · +Ng · +Nw, N≤3)
pub fn fill(s: &Short, v: &mut Values) {
    for (i, c) in s.c.iter().enumerate() {
        let both = |a: &str, b: &str| {
            if a != "none" && b != "none" {
                format!("{a}/{b}℃")
            } else {
                none()
            }
        };
        v.insert(format!("+{i}c"), both(&c[0], &c[2]));
        v.insert(format!("++{i}c"), both(&c[1], &c[3]));
        if i > 0 {
            v.insert(
                format!("+{i}cc"),
                if c[0] != "none" && c[2] != "none" {
                    format!("(기온 {} ~ {}℃,", c[0], c[2])
                } else {
                    none()
                },
            );
            v.insert(format!("+{i}오전최저최고"), s.morning[i].clone());
        }
        v.insert(format!("+{i}오후최저최고"), s.afternoon[i].clone());
    }
    for (d, wg) in s.wg.iter().enumerate() {
        let n = d + 1;
        v.insert(format!("+{n}w1"), wg[0].clone());
        v.insert(format!("+{n}w2"), wg[1].clone());
        // 단기(+1~+3)는 강수확률 %(중기 +4~+10 만 강수가능성 낱말 — mid::fill)
        let pct = |x: &str| if x == "none" { none() } else { format!("{x}%") };
        v.insert(format!("+{n}g1"), pct(&wg[2]));
        v.insert(format!("+{n}g2"), pct(&wg[3]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_like_python() {
        assert_eq!(py_round(2.5), 2);
        assert_eq!(py_round(3.5), 4);
        assert_eq!(py_round(44.4), 44);
        assert_eq!(py_round(-0.5), 0);
    }
}
