//! 파고(일일상황보고 +0파고 · +1파고, 거제앞바다 12B20104) — 파이썬 get_wave_data · process_wave_data_and_set_variables
//! 오늘 = 그날 행들의 WH1 최저 ~ WH2 최고, 내일 = 내일 12시 행. 기간 안 발표가 섞여 오므로 가장 새 발표만.

use crate::{Ctx, Values, kma};
use chrono::{Duration, NaiveDateTime};

fn tokens(line: &str) -> Vec<String> {
    let mut out = vec![];
    let (mut inq, mut cur) = (false, String::new());
    for t in line.split_whitespace() {
        if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
            out.push(t[1..t.len() - 1].to_string());
        } else if let Some(rest) = t.strip_prefix('"') {
            inq = true;
            cur = rest.to_string();
        } else if t.ends_with('"') && inq {
            cur.push(' ');
            cur.push_str(&t[..t.len() - 1]);
            out.push(std::mem::take(&mut cur));
            inq = false;
        } else if inq {
            cur.push(' ');
            cur.push_str(t);
        } else {
            out.push(t.to_string());
        }
    }
    out
}

pub fn fill(ctx: &mut Ctx, v: &mut Values) {
    v.insert("+0파고".into(), "none".into());
    v.insert("+1파고".into(), "none".into());
    if ctx.kind.skip("파고") {
        return;
    }
    let Ok(base) = NaiveDateTime::parse_from_str(
        &format!("{}00", ctx.tm.get(..10).unwrap_or("")),
        "%Y%m%d%H%M",
    ) else {
        return;
    };
    let first = if base.format("%H").to_string().parse::<u32>().unwrap_or(0) < 5 {
        base - Duration::days(1)
    } else {
        base
    };
    let url = format!(
        "{}/api/typ01/url/fct_afs_do.php?reg=12B20104&tmfc1={}00&tmfc2={}17&disp=0&help=0&authKey=",
        kma::HOST,
        first.format("%Y%m%d"),
        base.format("%Y%m%d")
    );
    let Some(t) = kma::get_text(ctx.fetch, &url) else {
        return;
    };
    let lines: Vec<&str> = t.trim().split('\n').collect();
    if lines.len() < 3 {
        return;
    }
    let h = lines[1].trim();
    let heads: Vec<&str> = h
        .strip_prefix('#')
        .unwrap_or(h)
        .trim()
        .split_whitespace()
        .collect();
    let col = |n: &str| heads.iter().position(|x| *x == n);
    let (Some(ief), Some(i1), Some(i2)) = (col("TM_EF"), col("WH1"), col("WH2")) else {
        return;
    };
    let ifc = col("TM_FC");
    let mut rows: Vec<Vec<String>> = lines[2..]
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(tokens)
        .filter(|r| r.len() == heads.len())
        .collect();
    if let Some(ifc) = ifc
        && let Some(latest) = rows.iter().map(|r| r[ifc].clone()).max()
    {
        rows.retain(|r| r[ifc] == latest);
    }
    let today = base.date();
    let range = |rs: Vec<&Vec<String>>| -> Option<String> {
        let ok: Vec<(f64, f64)> = rs
            .iter()
            .filter_map(|r| Some((r[i1].parse::<f64>().ok()?, r[i2].parse::<f64>().ok()?)))
            .collect();
        if ok.is_empty() {
            return None;
        }
        let lo = ok.iter().map(|x| x.0).fold(f64::INFINITY, f64::min);
        let hi = ok.iter().map(|x| x.1).fold(f64::NEG_INFINITY, f64::max);
        Some(format!("{lo:.1} ~ {hi:.1}m"))
    };
    let ef = |r: &Vec<String>| NaiveDateTime::parse_from_str(&r[ief], "%Y%m%d%H%M").ok();
    if let Some(x) = range(
        rows.iter()
            .filter(|r| ef(r).map(|d| d.date()) == Some(today))
            .collect(),
    ) {
        v.insert("+0파고".into(), x);
    }
    let noon = (today + Duration::days(1)).and_hms_opt(12, 0, 0);
    if let Some(x) = range(rows.iter().filter(|r| ef(r) == noon).collect()) {
        v.insert("+1파고".into(), x);
    }
}
