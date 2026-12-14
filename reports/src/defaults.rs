//! 옵션 창 미리 채우기 — 카드를 열면 제목 · 기간이 이미 들어가 있게(고칠 수 있다). 보고서와 같은 함수로 셈한다.

use crate::{climate, nature, typhoon};
use chrono::{Duration, NaiveDateTime};
use jaenan_core::Ctx;

#[derive(Default, Debug)]
pub struct Defaults {
    pub title: Option<String>,
    pub start: Option<NaiveDateTime>,
    pub end: Option<NaiveDateTime>,
}

/// job 의 제목 · 기간 기본값. 기준은 ctx.tm. 특보 · 예보 · 태풍이 걸린 제목만 기상청을 부른다(한 번)
/// start · end 를 주면(옵션 창에서 고른 기간) 그 기간으로 제목을 짓는다
pub fn defaults(
    ctx: &mut Ctx,
    job: &str,
    kinds: &[String],
    typ: Option<u32>,
    start: Option<NaiveDateTime>,
    end: Option<NaiveDateTime>,
) -> Defaults {
    let t = end.unwrap_or_else(|| climate::base_time(ctx));
    let mut d = Defaults::default();
    match job {
        // 기후재난 — 제목의 기간을 옵션 창 달력(기간 시작 · 끝)으로 고친다. 고른 날이 없으면 보고서 기본 기간(사용자 2026-12-14)
        "cold" | "snow" | "winter" | "winter5" => {
            let t = climate::base_time(ctx);
            let (a, b) = match (start, end) {
                (Some(s), Some(e)) => (s.date(), e.date()),
                _ => {
                    let (a, b) = match job {
                        "cold" | "snow" => {
                            let st = climate::alert_status(ctx, t);
                            let k = if job == "cold" { "한파" } else { "대설" };
                            (climate::first_of(&st, k, t).date(), t.date())
                        }
                        "winter" => (t.date() - Duration::days(2), t.date()),
                        _ => climate::winter5_range(&climate::forecast_temps(ctx).0, t),
                    };
                    (
                        start.map(|s| s.date()).unwrap_or(a),
                        end.map(|e| e.date()).unwrap_or(b),
                    )
                }
            };
            let (a, b) = (a.min(b), a.max(b));
            d.title = climate::range_title(job, a, b);
            (d.start, d.end) = (a.and_hms_opt(0, 0, 0), b.and_hms_opt(0, 0, 0));
        }
        "outlook" => d.title = Some(climate::title_outlook(t)),
        "rainfc" => {
            (d.start, d.end) = (start.or(t.date().and_hms_opt(0, 0, 0)), Some(t));
            d.title = Some(climate::title_rainfc(t));
        }
        "meeting" => {
            let (s, e) = (
                start.unwrap_or_else(|| {
                    (t - Duration::days(1))
                        .date()
                        .and_hms_opt(0, 0, 0)
                        .unwrap_or(t)
                }),
                t,
            );
            let k: Vec<String> = if kinds.is_empty() {
                vec!["호우".into()]
            } else {
                kinds.to_vec()
            };
            (d.start, d.end, d.title) = (Some(s), Some(e), Some(nature::meeting_title(s, e, &k)));
        }
        "typhoon" | "typhoon_meeting" => {
            if let Ok(ty) = typhoon::pick(ctx, t, typ, false) {
                d.title = Some(if job == "typhoon" {
                    typhoon::route_title(&ty)
                } else {
                    typhoon::meeting_title(&ty)
                });
            }
        }
        _ => {}
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    struct No;
    impl jaenan_core::Fetch for No {
        fn get(&mut self, _: &str) -> Result<Vec<u8>, String> {
            Err("시험 — 부르지 않는다".into())
        }
    }
    #[test]
    fn 기간과_제목() {
        let mut f = No;
        let mut ctx = Ctx {
            tm: "202611271000".into(),
            now: chrono::NaiveDate::from_ymd_opt(2026, 11, 27)
                .unwrap()
                .and_hms_opt(10, 0, 0)
                .unwrap(),
            kind: jaenan_core::Kind::Weather,
            fetch: &mut f,
        };
        let m = defaults(
            &mut ctx,
            "meeting",
            &["호우".into(), "강풍".into()],
            None,
            None,
            None,
        );
        assert_eq!(m.title.as_deref(), Some("「11. 26.~27. 호우·강풍 대비」"));
        assert_eq!(m.start.unwrap().to_string(), "2026-11-26 00:00:00");
        let r = defaults(&mut ctx, "rainfc", &[], None, None, None);
        assert_eq!(r.title.as_deref(), Some("11.27. 기상상황 및 강우예상 보고"));
        assert!(
            defaults(&mut ctx, "winter", &[], None, None, None)
                .title
                .unwrap()
                .ends_with("기상 전망 보고")
        );
    }
}
