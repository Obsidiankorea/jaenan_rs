//! 날짜 칸 — 파이썬 create_date_variables: 날짜 · 연도 · +0~+10 · ++0 · ++1

use crate::{Ctx, Values};
use chrono::{Datelike, Duration, NaiveDate};

const WD: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];

fn wd(d: NaiveDate) -> &'static str {
    WD[d.weekday().num_days_from_monday() as usize]
}

/// 기준 일시의 날(파이썬 base_date)
pub fn base(ctx: &Ctx) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(ctx.tm.get(..8)?, "%Y%m%d").ok()
}

pub fn fill(ctx: &Ctx, v: &mut Values) {
    let Some(b) = base(ctx) else {
        v.insert("날짜".into(), "none".into());
        return;
    };
    v.insert(
        "날짜".into(),
        format!("{}. {}. {}.({})", b.year(), b.month(), b.day(), wd(b)),
    );
    v.insert("연도".into(), b.year().to_string());
    for i in 0..11 {
        let d = b + Duration::days(i);
        v.insert(
            format!("+{i}"),
            format!("{}. {}.({})", d.month(), d.day(), wd(d)),
        );
    }
    for i in 0..2 {
        let d = b + Duration::days(i);
        v.insert(
            format!("++{i}"),
            format!("({}. {}.{})", d.month(), d.day(), wd(d)),
        );
    }
}

static HOLIDAYS: std::sync::LazyLock<std::collections::HashSet<String>> =
    std::sync::LazyLock::new(|| {
        serde_json::from_str::<Vec<String>>(include_str!("holidays.json"))
            .unwrap_or_default()
            .into_iter()
            .collect()
    });

/// 날짜 칸 → 요일 색 번호(파이썬 get_color_idx: 공휴일 · 일 → 6, 토 → 5, 평일은 요일 번호). 공휴일은 holidays.KR(tools/rust_schema.py 가 뽑는다)
pub fn weekday_idx(ctx: &Ctx) -> Vec<(String, u32)> {
    let Some(b) = base(ctx) else { return vec![] };
    let idx = |d: NaiveDate| {
        if HOLIDAYS.contains(&d.format("%Y%m%d").to_string()) {
            6
        } else {
            d.weekday().num_days_from_monday()
        }
    };
    let mut out = vec![("날짜".to_string(), idx(b))];
    for i in 0..11 {
        out.push((format!("+{i}"), idx(b + Duration::days(i))));
    }
    for i in 0..2 {
        out.push((format!("++{i}"), idx(b + Duration::days(i))));
    }
    out
}

/// 'YYYYMMDD…' → (월, 일, 요일 0=월)
pub fn parse_day(tm: &str) -> Option<(u32, u32, u32)> {
    let d = NaiveDate::parse_from_str(tm.get(..8)?, "%Y%m%d").ok()?;
    Some((d.month(), d.day(), d.weekday().num_days_from_monday()))
}
