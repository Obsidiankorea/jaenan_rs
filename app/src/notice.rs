//! 통보문(부산·울산·경남) PDF — 날씨누리 [통보문 다운로드]와 같은 파일의 **링크만** 건다(받지 않는다 — 2026-12-07 결정:
//! 지도 서버에 길이 없고, 자료 받는 곳 '서버만'에서 바깥을 부르지 않게). 화면에서 누르면 가장 최신 발표의 주소를 브라우저로 연다.
//!
//! - 단기(예보 통보문): `…/w/repositary/xml/fct/rpt_wid_day_<YYYYMMDDHHMM>_159.pdf`, 05 · 11 · 17시
//! - 중기(중기예보 통보문): `…/rpt_wid_week_<YYYYMMDDHHMM>_159.pdf`, 18시 — 2026-12 부터 06시 발표가 없다(전에는 06시 판 PDF 가 없어 날씨누리 안내 쪽이 뜨곤 했다)

use chrono::{Duration, Local, NaiveDateTime, Timelike};

const STN: &str = "159";

#[derive(Clone, Copy)]
pub enum Kind {
    Day,
    Week,
}

impl Kind {
    pub fn parse(s: &str) -> Kind {
        if s == "week" { Kind::Week } else { Kind::Day }
    }
    fn hours(self) -> &'static [u32] {
        match self {
            Kind::Day => &[5, 11, 17],
            Kind::Week => &[18],
        }
    }
    fn code(self) -> &'static str {
        match self {
            Kind::Day => "day",
            Kind::Week => "week",
        }
    }
}

/// now 이전(같은 시각 포함) 발표 시각부터 거슬러 n개 — "YYYYMMDDHHMM"
fn slots(k: Kind, now: NaiveDateTime, n: usize) -> Vec<String> {
    let mut out = vec![];
    let mut d = now.date();
    while out.len() < n {
        for &h in k.hours().iter().rev() {
            let t = d.and_hms_opt(h, 0, 0).unwrap();
            if t <= now && out.len() < n {
                out.push(t.format("%Y%m%d%H%M").to_string());
            }
        }
        d -= Duration::days(1);
    }
    out
}

/// 지금 나와 있을 가장 최신 발표 (시각, PDF 주소) — 받지 않는다
pub fn latest(k: Kind) -> (String, String) {
    let now = Local::now()
        .naive_local()
        .with_second(0)
        .unwrap_or_else(|| Local::now().naive_local());
    let tm = slots(k, now, 1).pop().unwrap_or_default();
    let url = format!(
        "https://www.weather.go.kr/w/repositary/xml/fct/rpt_wid_{}_{tm}_{STN}.pdf",
        k.code()
    );
    (tm, url)
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn slot_order() {
        let at = |s| NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M").unwrap();
        assert_eq!(
            slots(Kind::Day, at("202611271430"), 3),
            ["202611271100", "202611270500", "202611261700"]
        );
        assert_eq!(
            slots(Kind::Day, at("202611270300"), 2),
            ["202611261700", "202611261100"]
        );
        assert_eq!(slots(Kind::Day, at("202611271700"), 1), ["202611271700"]);
        assert_eq!(
            slots(Kind::Week, at("202611271430"), 3),
            ["202611261800", "202611251800", "202611241800"]
        );
    }
}
