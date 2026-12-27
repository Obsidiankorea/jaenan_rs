//! 기간 누적강수량 1강~18강 · 기준강수량(일일상황보고) — 파이썬 collect_precipitation(기상청 AWS 길) · 강수기간 · 기간조각.
//!
//! RN_DAY 특성으로 임의 기간을 만든다 — RN_DAY(t) = 그날 00시~t 누적, RN_DAY(D 00시) = 전날(D-1) 총량.
//! 기간 = 종료일 00~끝 + 가운데 날들 총량 + 시작일(시작~24시). 조각 하나라도 비면 그 칸은 비운다(합이 틀린다).
//! 스방 평균 · '강우/강풍 보고서 기준'(내부망)은 앱이 스방에서 시군 값을 받아 [`Given`] 으로 넘긴다(`fill_with`) —
//! 파이썬 `collect_precipitation(평균값=…)` 과 같이 기상청을 부르지 않고 그 값을 쓴다.

use crate::{Ctx, REP_STN, Values, kma};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use std::collections::HashMap;

/// (시작, 끝) — 시작을 안 주면 전일 00시. 끝은 기준 일시의 정시
pub fn period(tm: &str, start: Option<&str>) -> Option<(NaiveDateTime, NaiveDateTime)> {
    let end = NaiveDateTime::parse_from_str(&format!("{}00", tm.get(..10)?), "%Y%m%d%H%M").ok()?;
    let mut st = match start
        .map(|s| {
            s.chars()
                .filter(|c| c.is_ascii_digit())
                .take(10)
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
    {
        None => (end - Duration::days(1)).date().and_hms_opt(0, 0, 0)?,
        Some(s) => NaiveDateTime::parse_from_str(&format!("{:0<10}00", s), "%Y%m%d%H%M").ok()?,
    };
    let mut en = end;
    if st > en {
        std::mem::swap(&mut st, &mut en);
    }
    Some((st, en))
}

/// 기준 일시가 아직 안 왔으면 끝을 받을 수 있는 마지막 정시로(정시 자료는 10분쯤 뒤에 나온다) — 06시 전에 연 일일상황보고(사용자 2026-12-15)
pub fn clamp_now(
    p: (NaiveDateTime, NaiveDateTime),
    now: NaiveDateTime,
) -> (NaiveDateTime, NaiveDateTime) {
    let (st, en) = p;
    let ready = now - Duration::minutes(10);
    let last = ready
        .date()
        .and_hms_opt(chrono::Timelike::hour(&ready), 0, 0)
        .unwrap_or(ready);
    if en > last && last > st {
        (st, last)
    } else {
        (st, en)
    }
}

/// 아직 안 온 시각만 방금 지난 정시로 당긴다 — 그 정시 자료가 벌써 왔는지는 [`sums_upto`] 가 물어보고 정한다.
/// [`clamp_now`] 는 묻지 않고 10분을 기다려, 17:07 에 17시 자료가 와 있어도 16시까지만 셌다
pub fn clamp_hour(
    p: (NaiveDateTime, NaiveDateTime),
    now: NaiveDateTime,
) -> (NaiveDateTime, NaiveDateTime) {
    clamp_now(p, now + Duration::minutes(10))
}

/// 기간 누적을 만들 [(tm, 부호)]
pub fn pieces(st: NaiveDateTime, en: NaiveDateTime) -> Vec<(String, f64)> {
    let (sd, ed) = (st.date(), en.date());
    if sd == ed {
        let mut v = vec![(en.format("%Y%m%d%H00").to_string(), 1.0)];
        if st.hour() > 0 {
            v.push((st.format("%Y%m%d%H00").to_string(), -1.0));
        }
        return v;
    }
    let mut v = if en.hour() > 0 {
        vec![(en.format("%Y%m%d%H00").to_string(), 1.0)]
    } else {
        vec![]
    };
    let mut d = sd;
    while d < ed {
        v.push((
            (d + Duration::days(1)).format("%Y%m%d0000").to_string(),
            1.0,
        ));
        d += Duration::days(1);
    }
    if st.hour() > 0 {
        v.push((st.format("%Y%m%d%H00").to_string(), -1.0));
    }
    v
}

/// '11.16. ~ 17. 기상청 AWS 지점' — 달이 넘어가면 뒤에도 월
pub fn basis_text(st: NaiveDateTime, en: NaiveDateTime) -> String {
    let back = if en.month() != st.month() {
        format!("{}.{}.", en.month(), en.day())
    } else {
        format!("{}.", en.day())
    };
    format!("{}.{}. ~ {back} 기상청 AWS 지점", st.month(), st.day())
}

/// '8.30. ~ 9.1. 스마트통합방재시스템 평균강수량 기준' — 스방 값으로 채웠을 때(kma_text.기준강수량문구(평균=True))
pub fn basis_text_avg(st: NaiveDateTime, en: NaiveDateTime) -> String {
    basis_text(st, en).replace("기상청 AWS 지점", "스마트통합방재시스템 평균강수량 기준")
}

/// 앱이 정한 강수량 출처(기상청 AWS 가 아닐 때)
#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    /// 스방 시군 값 {시군 이름: mm} — 이름은 스방이 준 그대로('창원시' · '거창군' · '거창'), [`find`] 로 찾는다
    Avg(HashMap<String, f64>),
    /// 일부러 비운다 — '강우/강풍 보고서 기준'인데 스방을 못 받았다(기상청으로 대신하지 않는다). 1강~18강 · 기준강수량 'none'
    Blank,
}

/// '창원' 으로 '창원' · '창원시' · '창원군' 차례로 찾는다(bangjae_bridge.찾기 — 0.0 도 값이다)
pub fn find(m: &HashMap<String, f64>, sigun: &str) -> Option<f64> {
    [
        sigun.to_string(),
        format!("{sigun}시"),
        format!("{sigun}군"),
    ]
    .iter()
    .find_map(|k| m.get(k).copied())
}

/// awsh(전 요소) 한 시각 → {지점: RN_DAY}(6번째 열, 음수 결측 빼고)
fn rn_day(ctx: &mut Ctx, tm: &str) -> HashMap<u32, f64> {
    rn_day_of(ctx, tm, &REP_STN)
}

/// awsh 한 시각 → {지점: RN_DAY} — stns 지점만
fn rn_day_of(ctx: &mut Ctx, tm: &str, stns: &[u32]) -> HashMap<u32, f64> {
    let url = format!(
        "{}/api/typ01/url/awsh.php?tm={tm}&help=0&authKey=",
        kma::HOST
    );
    let mut out = HashMap::new();
    let Some(t) = kma::get_text(ctx.fetch, &url) else {
        return out;
    };
    for ln in t.trim().split('\n') {
        if ln.starts_with('#') || ln.trim().is_empty() {
            continue;
        }
        let p: Vec<&str> = ln.split_whitespace().collect();
        if p.len() < 6 {
            continue;
        }
        let Ok(stn) = p[1].parse::<u32>() else {
            continue;
        };
        if !stns.contains(&stn) {
            continue;
        }
        if let Ok(rn) = p[5].parse::<f64>()
            && rn >= 0.0
        {
            out.insert(stn, rn);
        }
    }
    out
}

/// 기상청 AWS 지점들의 기간(st ~ en) 강수량 {지점: mm} — RN_DAY 조각([`pieces`])을 더한다. 조각 하나라도 빠진 지점은 없다.
/// 일일상황보고 기상청 지점 대조(스방 값이 기상청과 다른 곳 — 앱 `daily`)가 쓴다
pub fn station_sums(
    ctx: &mut Ctx,
    st: NaiveDateTime,
    en: NaiveDateTime,
    stns: &[u32],
) -> HashMap<u32, f64> {
    if stns.is_empty() {
        return HashMap::new();
    }
    let ps = pieces(st, en);
    let got: Vec<HashMap<u32, f64>> = ps.iter().map(|(tm, _)| rn_day_of(ctx, tm, stns)).collect();
    stns.iter()
        .filter_map(|stn| {
            let mut sum = 0.0;
            for ((_, sign), g) in ps.iter().zip(&got) {
                sum += sign * g.get(stn)?;
            }
            Some((*stn, (sum.max(0.0) * 10.0).round() / 10.0))
        })
        .collect()
}

/// [`station_sums`] + 실제로 쓴 끝 시각 — 마지막 정시 자료가 아직 하나도 안 올라왔으면 한 시간 앞까지로 셈한다
/// (정시 직후 몇 분은 비어 있다. 쓴 자료의 시각을 그대로 적는다, 사용자 2026-12-27). 그것도 없으면 빈 것과 원래 끝
pub fn sums_upto(
    ctx: &mut Ctx,
    st: NaiveDateTime,
    en: NaiveDateTime,
    stns: &[u32],
) -> (HashMap<u32, f64>, NaiveDateTime) {
    let got = station_sums(ctx, st, en, stns);
    let prev = en - Duration::hours(1);
    if !got.is_empty() || stns.is_empty() || prev <= st || ctx.now - en > Duration::hours(2) {
        return (got, en);
    }
    let again = station_sums(ctx, st, prev, stns);
    if again.is_empty() {
        return (got, en);
    }
    crate::temps::push_log(format!(
        "[강수량] {:02}시 자료가 아직 없어 {:02}시까지로 셈했습니다",
        en.hour(),
        prev.hour()
    ));
    (again, prev)
}

/// 일일상황보고 강수량 줄(사용자 2026-12-13) — rain1 · rain2 = 'N'(N일간) · '0'(없음). 둘 다 안 주면 None(옛 한 줄 그대로)
pub fn rows_opt(r1: Option<&str>, r2: Option<&str>) -> Option<Vec<u32>> {
    if r1.is_none() && r2.is_none() {
        return None;
    }
    let d = |s: Option<&str>, def: u32| {
        s.and_then(|x| x.trim().parse::<u32>().ok())
            .unwrap_or(def)
            .min(31)
    };
    Some(
        [d(r1, 1), d(r2, 0)]
            .into_iter()
            .filter(|&x| x > 0)
            .collect(),
    )
}

/// N일간 시작 — 기준 일시 날짜에서 N일 앞 00시('YYYYMMDD00'). 1일 = 전일 00시(옛 기본)
pub fn days_start(tm: &str, days: u32) -> Option<String> {
    let d = NaiveDate::parse_from_str(tm.get(..8)?, "%Y%m%d").ok()?;
    Some(
        (d - Duration::days(days as i64))
            .format("%Y%m%d00")
            .to_string(),
    )
}

/// 표 왼쪽 칸 이름 — 1일은 옛 그대로 '강수량(mm)', 그 밖은 '5일간(mm)'
pub fn row_label(days: u32) -> String {
    if days <= 1 {
        "강수량(mm)".into()
    } else {
        format!("{days}일간(mm)")
    }
}

/// 표 모양 표시 — '강수량줄'(줄 수) · '강수량이름@k'. 보고서가 이걸 보고 줄을 빼거나 늘린다(`jaenan_reports` rain_layout)
pub fn layout_marks(v: &mut Values, rows: &[u32]) {
    v.insert("강수량줄".into(), rows.len().to_string());
    for (k, d) in rows.iter().enumerate() {
        v.insert(format!("강수량이름@{k}"), row_label(*d));
    }
}

/// 둘째 줄부터 — 기상청 AWS N일간. 칸 '{n}강@{k}', 기준강수량 뒤에 ' · 5일간 12.8. ~ 13.'
pub fn fill_more(ctx: &mut Ctx, v: &mut Values, rows: &[u32], given: &[Option<Given>]) {
    for (k, &days) in rows.iter().enumerate().skip(1) {
        for n in 1..=18 {
            v.insert(format!("{n}강@{k}"), "none".into());
        }
        if ctx.kind.skip("시간대별강수") {
            continue;
        }
        let Some((st, en)) = days_start(&ctx.tm, days)
            .and_then(|s| period(&ctx.tm, Some(&s)))
            .map(|p| clamp_now(p, ctx.now))
        else {
            continue;
        };
        // 스방(첫 줄과 같은 출처) — 받은 값 그대로 · 못 받았으면 비운다(기상청으로 대신하지 않는다)
        match given.get(k - 1).cloned().flatten() {
            Some(Given::Avg(m)) if !m.is_empty() => {
                for (i, sg) in crate::SIGUN.iter().enumerate() {
                    if let Some(x) = find(&m, sg) {
                        v.insert(format!("{}강@{k}", i + 1), format!("{x:.1}"));
                    }
                }
                let range = basis_text(st, en).replace(" 기상청 AWS 지점", "");
                let b = v.get("기준강수량").cloned().unwrap_or_default();
                let add = format!("{days}일간 {range}");
                v.insert(
                    "기준강수량".into(),
                    if b.is_empty() || b == "none" {
                        format!("{add} 스마트통합방재시스템")
                    } else {
                        format!("{b} · {add}")
                    },
                );
                continue;
            }
            Some(_) => continue, // Blank — 'none' 그대로
            None => {}
        }
        let range = basis_text(st, en).replace(" 기상청 AWS 지점", "");
        let b = v.get("기준강수량").cloned().unwrap_or_default();
        let nb = if b.is_empty() || b == "none" {
            format!("{days}일간 {range} 기상청 AWS 지점")
        } else if b.contains("기상청") {
            format!("{b} · {days}일간 {range}")
        } else {
            format!("{b} · {days}일간 {range} 기상청 AWS")
        };
        v.insert("기준강수량".into(), nb);
        let ps = pieces(st, en);
        let got: Vec<HashMap<u32, f64>> = ps.iter().map(|(tm, _)| rn_day(ctx, tm)).collect();
        for (i, stn) in REP_STN.iter().enumerate() {
            let vals: Vec<Option<f64>> = got.iter().map(|g| g.get(stn).copied()).collect();
            if vals.iter().all(|x| x.is_some()) {
                let sum: f64 = ps.iter().zip(&vals).map(|((_, s), x)| s * x.unwrap()).sum();
                v.insert(format!("{}강@{k}", i + 1), format!("{:.1}", sum.max(0.0)));
            }
        }
    }
}

pub fn fill(ctx: &mut Ctx, v: &mut Values, start: Option<&str>) {
    fill_with(ctx, v, start, None)
}

/// [`fill`] + 출처. given = None 이면 기상청 AWS, Avg 면 그 값(기상청을 부르지 않는다), Blank 면 모두 'none'.
/// 파이썬 `_강수량모으기`(보고서 기준 실패 → 비움) · `collect_precipitation(평균값=…)` 과 같다
pub fn fill_with(ctx: &mut Ctx, v: &mut Values, start: Option<&str>, given: Option<&Given>) {
    for n in 1..=18 {
        v.insert(format!("{n}강"), "none".into());
    }
    if ctx.kind.skip("시간대별강수") {
        return;
    }
    match given {
        Some(Given::Blank) => {
            v.insert("기준강수량".into(), "none".into());
            return;
        }
        Some(Given::Avg(m)) if !m.is_empty() => {
            let Some((st, en)) = period(&ctx.tm, start) else {
                return;
            };
            for (i, sg) in crate::SIGUN.iter().enumerate() {
                if let Some(x) = find(m, sg) {
                    v.insert(format!("{}강", i + 1), format!("{x:.1}"));
                }
            }
            v.insert("기준강수량".into(), basis_text_avg(st, en));
            return;
        }
        _ => {} // 빈 값(파이썬 `if 평균값:` 이 거짓) — 기상청
    }
    let Some((st, en)) = period(&ctx.tm, start).map(|p| clamp_now(p, ctx.now)) else {
        return;
    };
    v.insert("기준강수량".into(), basis_text(st, en));
    let ps = pieces(st, en);
    let got: Vec<HashMap<u32, f64>> = ps.iter().map(|(tm, _)| rn_day(ctx, tm)).collect();
    for (i, stn) in REP_STN.iter().enumerate() {
        let vals: Vec<Option<f64>> = got.iter().map(|g| g.get(stn).copied()).collect();
        if vals.iter().all(|x| x.is_some()) {
            let mut sum = 0.0;
            for ((_, sign), x) in ps.iter().zip(&vals) {
                sum += sign * x.unwrap();
            }
            v.insert(format!("{}강", i + 1), format!("{:.1}", sum.max(0.0)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 강수량_줄_옵션() {
        assert_eq!(rows_opt(None, None), None);
        assert_eq!(rows_opt(Some("1"), None), Some(vec![1]));
        assert_eq!(rows_opt(Some("1"), Some("5")), Some(vec![1, 5]));
        assert_eq!(rows_opt(Some("0"), Some("0")), Some(vec![]));
        assert_eq!(rows_opt(Some("0"), Some("5")), Some(vec![5]));
        assert_eq!(days_start("202612130600", 1).as_deref(), Some("2026121200"));
        assert_eq!(days_start("202612130600", 5).as_deref(), Some("2026120800"));
        let (s, e) = period("202612130600", days_start("202612130600", 5).as_deref()).unwrap();
        assert_eq!(basis_text(s, e), "12.8. ~ 13. 기상청 AWS 지점");
        assert_eq!(row_label(1), "강수량(mm)");
        assert_eq!(row_label(5), "5일간(mm)");
    }

    #[test]
    fn pieces_like_python() {
        let (s, e) = period("202611172000", None).unwrap();
        assert_eq!(
            pieces(s, e),
            vec![
                ("202611172000".to_string(), 1.0),
                ("202611170000".to_string(), 1.0)
            ]
        );
        let (s, e) = period("202611170600", Some("2026111703")).unwrap();
        assert_eq!(
            pieces(s, e),
            vec![
                ("202611170600".to_string(), 1.0),
                ("202611170300".to_string(), -1.0)
            ]
        );
        assert_eq!(basis_text(s, e), "11.17. ~ 17. 기상청 AWS 지점");
    }

    struct NoKma;
    impl crate::Fetch for NoKma {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            panic!("스방 값을 주면 기상청을 부르지 않는다: {url}")
        }
    }

    /// 창원(155) RN_DAY 만 주는 가짜 받기 — (시각, 값)
    struct Rn(Vec<(&'static str, f64)>);
    impl crate::Fetch for Rn {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            self.0
                .iter()
                .find(|(t, _)| url.contains(&format!("tm={t}&")))
                .map(|(t, v)| format!("{t} 155 5.0 0 0 {v} 0\n").into_bytes())
                .ok_or("HTTP 504".into())
        }
    }

    /// 정시 직후 — 마지막 정시가 아직 비면 한 시간 앞까지로 셈하고 그 시각을 돌려준다. 옛 보고서(두 시간 넘게 지난 기준)는 그대로 빈다
    #[test]
    fn 정시_직후에는_한_시간_앞까지() {
        let (st, en) = period("202612271700", None).unwrap();
        let sum = |h: Vec<(&'static str, f64)>, now: &str| {
            let mut f = Rn(h);
            let mut ctx = Ctx {
                tm: "202612271700".into(),
                now: NaiveDateTime::parse_from_str(now, "%Y%m%d%H%M").unwrap(),
                kind: crate::Kind::Weather,
                fetch: &mut f,
            };
            crate::temps::take_notes();
            let (g, end) = sums_upto(&mut ctx, st, en, &[155]);
            let said = !crate::temps::take_logs().is_empty();
            assert!(
                crate::temps::take_notes().is_empty(),
                "팝업은 띄우지 않는다"
            );
            (g.get(&155).copied(), end.hour(), said)
        };
        let day = ("202612270000", 2.0);
        let (at16, at17) = (("202612271600", 1.0), ("202612271700", 1.5));
        assert_eq!(sum(vec![day, at16], "202612271704"), (Some(3.0), 16, true));
        assert_eq!(
            sum(vec![day, at16, at17], "202612271704"),
            (Some(3.5), 17, false)
        );
        assert_eq!(sum(vec![day], "202612271704"), (None, 17, false));
        assert_eq!(sum(vec![day, at16], "202612280900"), (None, 17, false));
    }

    /// 둘째 줄(5일간)도 스방 — 받은 값 그대로, 못 받았으면(Blank) none 그대로 · 기상청은 부르지 않는다(사용자 2026-12-14)
    #[test]
    fn 둘째_줄도_스방() {
        let mut f = NoKma;
        let mut ctx = Ctx {
            tm: "202612140600".into(),
            now: NaiveDateTime::default(),
            kind: crate::Kind::Daily,
            fetch: &mut f,
        };
        let m: HashMap<String, f64> = [("창원시", 12.5), ("거창", 3.0)]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        let mut v = Values::new();
        v.insert(
            "기준강수량".into(),
            "12.13. ~ 14. 스마트통합방재시스템".into(),
        );
        fill_more(&mut ctx, &mut v, &[1, 5], &[Some(Given::Avg(m))]);
        assert_eq!(v["1강@1"], "12.5");
        assert_eq!(v["17강@1"], "3.0");
        assert_eq!(v["2강@1"], "none");
        assert!(
            v["기준강수량"].ends_with("· 5일간 12.9. ~ 14."),
            "{}",
            v["기준강수량"]
        );
        let mut v = Values::new();
        fill_more(&mut ctx, &mut v, &[1, 5], &[Some(Given::Blank)]);
        assert_eq!(v["1강@1"], "none");
    }

    /// 스방 시군 값 — '창원시' · '거창' 꼴 모두 찾고(0.0 도 값), 없는 시군은 none · 기준강수량은 스방 문구
    #[test]
    fn given_avg_fills_like_python() {
        let mut f = NoKma;
        let mut ctx = Ctx {
            tm: "202612040700".into(),
            now: NaiveDateTime::default(),
            kind: crate::Kind::Daily,
            fetch: &mut f,
        };
        let m: HashMap<String, f64> = [("창원시", 0.0), ("거창", 1.26), ("함양군", 3.5)]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        let mut v = Values::new();
        fill_with(
            &mut ctx,
            &mut v,
            Some("2026-12-03 06"),
            Some(&Given::Avg(m)),
        );
        assert_eq!(v["1강"], "0.0");
        assert_eq!(v["16강"], "3.5");
        assert_eq!(v["17강"], "1.3");
        assert_eq!(v["2강"], "none");
        assert_eq!(
            v["기준강수량"],
            "12.3. ~ 4. 스마트통합방재시스템 평균강수량 기준"
        );
    }

    /// 보고서 기준인데 스방을 못 받음 — 기상청으로 대신하지 않고 모두 none
    #[test]
    fn given_blank_never_calls_kma() {
        let mut f = NoKma;
        let mut ctx = Ctx {
            tm: "202612040700".into(),
            now: NaiveDateTime::default(),
            kind: crate::Kind::Daily,
            fetch: &mut f,
        };
        let mut v = Values::new();
        fill_with(&mut ctx, &mut v, None, Some(&Given::Blank));
        assert!((1..=18).all(|n| v[&format!("{n}강")] == "none"));
        assert_eq!(v["기준강수량"], "none");
    }

    /// 기상청 지점 대조용 — 아무 지점이나 기간 합(전날 총량 + 오늘 06시), 한 조각이라도 없으면 뺀다
    #[test]
    fn station_sums_any_station() {
        struct Awsh;
        impl crate::Fetch for Awsh {
            fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
                // 열: 시각 지점 … 6번째 = RN_DAY
                Ok(if url.contains("tm=202612140600") {
                    "# h\n202612140600 906 0 0 0 3.5\n202612140600 295 0 0 0 2.3\n".into()
                } else {
                    "202612140000 906 0 0 0 5.5\n202612140000 155 0 0 0 -99\n".into()
                })
            }
        }
        let mut f = Awsh;
        let mut ctx = Ctx {
            tm: "202612140600".into(),
            now: NaiveDateTime::default(),
            kind: crate::Kind::Daily,
            fetch: &mut f,
        };
        let (st, en) = period("202612140600", None).unwrap();
        let m = station_sums(&mut ctx, st, en, &[906, 295, 155]);
        assert_eq!(m.len(), 1);
        assert_eq!(m[&906], 9.0);
        assert!(station_sums(&mut ctx, st, en, &[]).is_empty());
    }
}

#[cfg(test)]
mod clamp_tests {
    use chrono::NaiveDateTime;
    fn t(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M").unwrap()
    }
    /// [`super::sums_upto`] 와 같이 쓰는 것 — 정시가 지났으면 그대로, 아직 안 온 시각만 방금 지난 정시로
    #[test]
    fn 안_온_시각만_방금_정시로() {
        let p = (t("202612140000"), t("202612150500"));
        assert_eq!(super::clamp_hour(p, t("202612150500")).1, p.1);
        assert_eq!(super::clamp_hour(p, t("202612150507")).1, p.1);
        assert_eq!(
            super::clamp_hour(p, t("202612160900")).1,
            p.1,
            "지난 보고서"
        );
        assert_eq!(
            super::clamp_hour(p, t("202612150459")).1,
            t("202612150400"),
            "04:59 — 05시는 아직"
        );
    }

    #[test]
    fn 기준_시각_전이면_마지막_정시까지() {
        let p = (t("202612140000"), t("202612150600"));
        assert_eq!(
            super::clamp_now(p, t("202612150503")).1,
            t("202612150400"),
            "05:03 — 05시 자료는 아직"
        );
        assert_eq!(super::clamp_now(p, t("202612150515")).1, t("202612150500"));
        assert_eq!(
            super::clamp_now(p, t("202612150612")).1,
            t("202612150600"),
            "06시가 지나면 그대로"
        );
    }
}
