//! 관측으로 덮는 칸 — 파이썬 set_morning_min_max_from_obs · set_afternoon_max_from_obs · set_field_0cc_from_obs
//!
//! - '+0오전최저최고'(기상상황보고): 17시 발표엔 오늘 오전이 없다 → 오늘 04시 관측 18개 시군 최저~최고
//! - '+0오후최저최고'(기상상황보고, 17시 이후 보고): 오늘 관측 일최고 중 가장 낮은 시군 ~ 가장 높은 시군 '26(거창)~31℃(김해)'
//! - '+0cc'(일일상황보고): '(기온 [05시 관측 최저] ~ [단기 오후 최고]℃,' — 05시 관측 최고는 낮 최고가 아니라 쓰지 않는다

use crate::{Ctx, REP_STN, SIGUN, kma};
use std::collections::HashMap;

/// 낮 최고를 관측으로 덮기 시작하는 시(파이썬 낮최고_관측_시)
pub const NOON_OBS_HOUR: u32 = 17;

/// 기온 표기 — 사사오입(31.5 → 32, -2.5 → -3). 파이썬 kma_util._기온반올림
pub fn round_half_up(v: f64) -> i64 {
    if v >= 0.0 {
        (v + 0.5) as i64
    } else {
        -((-v + 0.5) as i64)
    }
}

/// awsh(var=TA) 한 시각 → 대표지점 기온들(파이썬 _get_kma_weather_data_once 의 TA 열)
pub fn awsh_ta(ctx: &mut Ctx, tm: &str) -> HashMap<u32, Option<f64>> {
    let url = format!(
        "{}/api/typ01/url/awsh.php?var=TA&tm={tm}&help=0&authKey=",
        kma::HOST
    );
    let mut out = HashMap::new();
    let Some(t) = kma::get_text(ctx.fetch, &url) else {
        return out;
    };
    let lines: Vec<&str> = t.trim().split('\n').collect();
    if lines.len() < 3 {
        return out;
    }
    for ln in &lines[2..] {
        let ln = ln.trim();
        if ln.is_empty() || ln.starts_with('#') {
            continue;
        }
        let p: Vec<&str> = ln.split_whitespace().collect();
        if p.len() < 2 {
            continue;
        }
        let Ok(stn) = p[1].parse::<f64>() else {
            continue;
        };
        let stn = stn as u32;
        if REP_STN.contains(&stn) {
            out.insert(stn, p.get(2).and_then(|x| x.parse::<f64>().ok()));
        }
    }
    out
}

/// 오늘 hh시 관측 18개 시군 (최저, 최고) — 사사오입. 없으면 None
pub fn min_max_at(ctx: &mut Ctx, hh: &str) -> Option<(i64, i64)> {
    let tm = format!("{}{hh}00", ctx.tm.get(..8)?);
    let t: Vec<f64> = awsh_ta(ctx, &tm)
        .into_values()
        .flatten()
        .filter(|v| (-50.0..=50.0).contains(v))
        .collect();
    if t.is_empty() {
        return None;
    }
    let lo = t.iter().cloned().fold(f64::INFINITY, f64::min);
    let hi = t.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    Some((round_half_up(lo), round_half_up(hi)))
}

/// 그날 18개 시군 관측 일최고(sfc_aws_day ta_max) — 관제순 (시군, ℃). 결측(-50 이하)은 빠진다
pub fn day_max_by_sigun(ctx: &mut Ctx, date8: &str) -> Vec<(&'static str, f64)> {
    let url = format!(
        "{}/api/typ01/url/sfc_aws_day.php?tm1={date8}&tm2={date8}&obs=ta_max&stn=0&disp=0&help=0&authKey=",
        kma::HOST
    );
    let Some(t) = kma::get_text(ctx.fetch, &url) else {
        return vec![];
    };
    let mut by: HashMap<String, f64> = HashMap::new();
    for ln in t.lines() {
        let ln = ln.trim();
        if ln.is_empty() || ln.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = ln.split_whitespace().collect();
        if f.len() < 6 || f[0].get(..8) != Some(date8) {
            continue;
        }
        if let Ok(v) = f[5].parse::<f64>()
            && v > -50.0
        {
            by.insert(f[1].to_string(), v);
        }
    }
    SIGUN
        .iter()
        .zip(REP_STN)
        .filter_map(|(sg, stn)| by.get(&stn.to_string()).map(|v| (*sg, *v)))
        .collect()
}

/// 오늘 관측 일최고 → '26(거창)~31℃(김해)'. 같은 값이 여럿이면 '31(김해·밀양)'
pub fn afternoon_obs(ctx: &mut Ctx) -> Option<String> {
    let hh: u32 = ctx.tm.get(8..10)?.parse().ok()?;
    if hh < NOON_OBS_HOUR {
        return None;
    }
    let date8 = ctx.tm[..8].to_string();
    let vals = day_max_by_sigun(ctx, &date8);
    if vals.is_empty() {
        return None;
    }
    let lo = vals.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
    let hi = vals.iter().map(|x| x.1).fold(f64::NEG_INFINITY, f64::max);
    let names = |t: f64| {
        vals.iter()
            .filter(|x| x.1 == t)
            .map(|x| x.0)
            .collect::<Vec<_>>()
            .join("·")
    };
    Some(format!(
        "{}({})~{}℃({})",
        round_half_up(lo),
        names(lo),
        round_half_up(hi),
        names(hi)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_up() {
        assert_eq!(round_half_up(31.5), 32);
        assert_eq!(round_half_up(-2.5), -3);
        assert_eq!(round_half_up(-2.4), -2);
    }
}
