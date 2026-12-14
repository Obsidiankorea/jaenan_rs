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

/// 일일상황보고 기준 — 기준 일시 앞의 가장 가까운 06:00('YYYYMMDDHHMM'). 서식 머리는 07시 보고지만
/// 기온 · 강수량 · 다우지점은 06시 자료(서식 작성법 메모 · 사용자 2026-12-12). 04시 전이면 전날 06:00 —
/// 새벽(04시~)에는 그날 보고서를 쓰는 중이다(아직 06시 자료가 없어도, 사용자 2026-12-15)
/// 일일상황보고가 그날 것이 되는 시각(시)
pub const DAY_FROM: u32 = 4;

pub fn daily_tm(tm12: &str) -> String {
    let Ok(t) = chrono::NaiveDateTime::parse_from_str(tm12.get(..12).unwrap_or(""), "%Y%m%d%H%M")
    else {
        return tm12.to_string();
    };
    let d = if t.time() >= chrono::NaiveTime::from_hms_opt(DAY_FROM, 0, 0).expect("04:00") {
        t.date()
    } else {
        t.date().pred_opt().unwrap_or(t.date())
    };
    format!("{}0600", d.format("%Y%m%d"))
}

#[cfg(test)]
mod daily_tm_tests {
    #[test]
    fn 일일상황보고는_06시_기준() {
        assert_eq!(super::daily_tm("202612130642"), "202612130600");
        assert_eq!(super::daily_tm("202612130705"), "202612130600");
        assert_eq!(
            super::daily_tm("202612130559"),
            "202612130600",
            "새벽 5시 — 그날 보고서"
        );
        assert_eq!(
            super::daily_tm("202612130359"),
            "202612120600",
            "04시 전 — 전날"
        );
        assert_eq!(super::daily_tm("202612132310"), "202612130600");
        assert_eq!(super::daily_tm("엉터리"), "엉터리");
    }
}
