//! 발표 대기 — 기상상황보고 [17시 대기] · 카톡보고 [05시 대기]. PC 앱과 웹(보고서 서버)이 같은 규칙을 쓴다.
//!
//! - **언제 눌러도** 그 시각까지 기다린 뒤부터 센다 — 예전 17시 대기는 누른 때부터 60분이라 15시에 누르면 16시에 끝났고,
//!   05시 대기는 전날 밤에 누르면 그 자리에서 만들었다(사용자 2026-12-22 "제대로 작동을 안하는것 같아").
//! - 05시 대기는 관측만이 아니라 **통보문 · 단기예보 05시 발표**까지 — 관측만 보면 05시 몇 초 뒤에 전날 17시 통보문으로 만들었다.
//! - 발표가 끝내 안 오면 만들지 않는다(다른 시각 자료로 만든 글이 그 시각 보고로 나가지 않게).
//! - 묻는 주소는 보고서가 쓰는 주소 그대로 — 대기는 새것을 봤는데 보고서는 받아 둔 옛것을 쓰는 일이 없게.

use crate::{
    Fetch, REP_STN,
    kma::{HOST, get_text},
};
use chrono::{Duration, NaiveDateTime, Timelike};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    /// 기상상황보고 — 통보문 · 단기예보 17시
    Eve17,
    /// 카톡보고 — 05시 관측 · 통보문 · 단기예보 05시
    Dawn05,
}

/// 작업 이름(`wait17` · `wait05`) → 무엇을 기다리나
pub fn of(task: &str) -> Option<What> {
    match task {
        "wait17" => Some(What::Eve17),
        "wait05" => Some(What::Dawn05),
        _ => None,
    }
}

/// 다시 묻는 사이(초)
pub const EVERY_S: i64 = 30;
/// 발표 시각(또는 그 뒤에 누른 때)부터 이만큼까지
pub const MAX_MIN: i64 = 90;
/// 대표지점 18곳 가운데 이만큼 들어오면 관측이 올라온 것
const OBS_OK: usize = 15;
/// 발표 뒤 20분이 지나면 이만큼이라도(지점 장애 — 빠진 곳은 보고서가 매분자료 · 앞 정시로 메운다)
const OBS_LATE: usize = 9;

#[derive(Clone)]
pub struct Wait {
    pub what: What,
    /// 이 시각부터 묻는다(그날 17:00 · 05:00)
    pub start: NaiveDateTime,
    pub deadline: NaiveDateTime,
    /// 됐나 — 된 것은 다시 묻지 않는다. (이름, 됐나, 마지막에 본 것)
    parts: Vec<(&'static str, bool, String)>,
}

impl Wait {
    /// 지금 눌렀을 때 — None 이면 기다릴 것 없이 바로(05시 대기를 06~12시에 누름).
    /// 05시 대기를 낮 12시 넘어 누르면 다음 날 05시
    pub fn new(what: What, now: NaiveDateTime) -> Option<Self> {
        let day = now.date();
        let (start, parts) = match what {
            What::Eve17 => (day.and_hms_opt(17, 0, 0)?, vec!["통보문", "단기예보"]),
            What::Dawn05 => {
                let d = match now.hour() {
                    0..=5 => day,
                    6..=11 => return None,
                    _ => day.succ_opt()?,
                };
                (d.and_hms_opt(5, 0, 0)?, vec!["관측", "통보문", "단기예보"])
            }
        };
        Some(Wait {
            what,
            start,
            deadline: start.max(now) + Duration::minutes(MAX_MIN),
            parts: parts.into_iter().map(|n| (n, false, "?".into())).collect(),
        })
    }

    pub fn hour(&self) -> u32 {
        self.start.hour()
    }

    /// 보고서 기준 일시 YYYYMMDDHHMM
    pub fn base(&self) -> String {
        self.start.format("%Y%m%d%H%M").to_string()
    }

    /// 기준 — 그날 그 시각 뒤로 고른 것(17:30 등)은 그대로, 아니면 그 발표 시각
    pub fn base_for(&self, dt: &str) -> String {
        let b = self.base();
        if self.what == What::Eve17
            && dt.len() == 12
            && dt.get(..8) == b.get(..8)
            && dt > b.as_str()
        {
            dt.to_string()
        } else {
            b
        }
    }

    /// 묻기까지 남은 초(0 이면 지금 묻는다)
    pub fn left(&self, now: NaiveDateTime) -> i64 {
        (self.start - now).num_seconds().max(0)
    }

    pub fn before_text(&self, now: NaiveDateTime) -> String {
        let m = (self.left(now) + 59) / 60;
        let left = if m >= 60 {
            format!("{}시간 {}분", m / 60, m % 60)
        } else {
            format!("{m}분")
        };
        let day = if self.start.date() == now.date() {
            ""
        } else {
            "내일 "
        };
        format!(
            "[{:02}시 대기] {day}{:02}:00 까지 {left} 기다림 — 앱과 PC 를 켜 두세요",
            self.hour(),
            self.hour()
        )
    }

    /// 한 번 묻기 → 다 됐나. 이미 된 것은 건너뛴다
    pub fn check(&mut self, f: &mut dyn Fetch, now: NaiveDateTime) -> bool {
        let base = self.base();
        let late = (now - self.start).num_minutes() >= 20;
        for (name, ok, seen) in self.parts.iter_mut().filter(|p| !p.1) {
            if *name == "관측" {
                let n = get_text(f, &obs_url(&base)).map(|t| obs_count(&t, &base));
                *ok = n.is_some_and(|n| n >= OBS_OK || (late && n >= OBS_LATE));
                *seen = n.map_or("못 받음".into(), |n| format!("{n}/18곳"));
                continue;
            }
            let all = if *name == "통보문" {
                get_text(f, &notice_url()).map(|t| notice_issues(&t))
            } else {
                get_text(f, &short_url(self.what, self.start)).map(|t| short_issues(&t))
            };
            // 꼭 그 시각 발표가 있을 때만 — 다른 시각 발표로는 만들지 않는다
            *ok = all.as_ref().is_some_and(|v| v.contains(&base));
            *seen = if *ok {
                format!("{}시", self.start.hour())
            } else {
                all.map_or("못 받음".into(), |v| {
                    v.into_iter()
                        .max()
                        .map_or("없음".into(), |t| issue_text(&t, &base))
                })
            };
        }
        self.parts.iter().all(|p| p.1)
    }

    /// '통보문 11시 · 단기예보 17시'
    pub fn text(&self) -> String {
        self.parts
            .iter()
            .map(|(n, ok, s)| format!("{n} {s}{}", if *ok { " ✓" } else { "" }))
            .collect::<Vec<_>>()
            .join(" · ")
    }

    pub fn waiting_text(&self) -> String {
        format!(
            "[{:02}시 대기] {} — {EVERY_S}초마다 다시 확인({} 까지)",
            self.hour(),
            self.text(),
            self.deadline.format("%H:%M")
        )
    }
    pub fn ready_text(&self) -> String {
        format!("[{:02}시 대기] {} — 만든다", self.hour(), self.text())
    }
    pub fn fail_text(&self) -> String {
        format!(
            "{:02}시 자료가 {} 까지 다 올라오지 않아 만들지 않았습니다({}) — 올라온 뒤 다시 누르세요",
            self.hour(),
            self.deadline.format("%H:%M"),
            self.text()
        )
    }
}

/// '202612211700' → '17시'(그날) · '21일 17시'(다른 날)
fn issue_text(t: &str, base: &str) -> String {
    let h = t.get(8..10).unwrap_or("?").trim_start_matches('0');
    if t.get(..8) == base.get(..8) {
        format!("{h}시")
    } else {
        format!(
            "{}일 {h}시",
            t.get(6..8).unwrap_or("?").trim_start_matches('0')
        )
    }
}

/// 카톡보고 시군 기온과 같은 주소
fn obs_url(base: &str) -> String {
    format!("{HOST}/api/typ01/url/awsh.php?var=TA&tm={base}&help=0&authKey=")
}

/// 통보문 — 기상상황보고 · 카톡보고와 같은 주소
fn notice_url() -> String {
    format!(
        "{HOST}/api/typ02/openApi/VilageFcstMsgService/getWthrSituation?pageNo=1&numOfRows=10&dataType=XML&stnId=159&authKey="
    )
}

/// 육상 단기 — 17시는 기상상황보고가 발표를 고르는 주소(short::latest_issue), 05시는 카톡보고가 쓰는 전국 파일
fn short_url(what: What, start: NaiveDateTime) -> String {
    match what {
        What::Eve17 => format!(
            "{HOST}/api/typ01/url/fct_afs_dl2.php?reg=11H20301&tmfc1={}00&tmfc2={}23&disp=0&help=0&authKey=",
            (start - Duration::days(1)).format("%Y%m%d"),
            start.format("%Y%m%d")
        ),
        What::Dawn05 => format!("{HOST}/api/typ01/url/fct_afs_dl2.php?reg=&disp=0&help=0&authKey="),
    }
}

/// 그 정시에 기온이 제대로 든 대표지점 수(결측 -99 는 뺀다)
fn obs_count(t: &str, base: &str) -> usize {
    let mut seen = std::collections::BTreeSet::new();
    for l in t.lines().filter(|l| !l.starts_with('#')) {
        let p: Vec<&str> = l.split_whitespace().collect();
        if let [tm, stn, ta, ..] = p[..]
            && base.starts_with(tm.get(..10).unwrap_or("?"))
            && let Ok(stn) = stn.parse::<u32>()
            && REP_STN.contains(&stn)
            && ta.parse::<f64>().is_ok_and(|v| (-50.0..=50.0).contains(&v))
        {
            seen.insert(stn);
        }
    }
    seen.len()
}

fn notice_issues(t: &str) -> Vec<String> {
    t.split("<tmFc>")
        .skip(1)
        .filter_map(|r| r.split('<').next())
        .map(str::trim)
        .filter(|d| d.len() >= 10 && d.bytes().all(|b| b.is_ascii_digit()))
        .map(|d| format!("{d:0<12}"))
        .collect()
}

/// 창원(11H20301) 줄의 발표 시각들
fn short_issues(t: &str) -> Vec<String> {
    t.lines()
        .filter(|l| l.starts_with("11H20301"))
        .filter_map(|l| l.split_whitespace().nth(1))
        .filter(|d| d.len() >= 10)
        .map(|d| format!("{d:0<12}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M").unwrap()
    }

    struct Fake {
        obs: usize,
        notice: &'static str,
        short: &'static str,
        urls: Vec<String>,
    }
    impl Fetch for Fake {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            self.urls.push(url.into());
            Ok(if url.contains("awsh") {
                let mut s = String::from("# YYMMDDHHMI STN TA\n");
                for (i, n) in REP_STN.iter().enumerate() {
                    s += &format!(
                        "202612230500 {n} {}\n",
                        if i < self.obs { "-3.1" } else { "-99.0" }
                    );
                }
                s
            } else if url.contains("getWthrSituation") {
                format!("<item><tmFc>{}</tmFc></item>", self.notice)
            } else {
                format!(
                    "#START7777\n11H20301 {} 202612231200 A02 0 159\n",
                    self.short
                )
            }
            .into_bytes())
        }
    }

    /// 언제 눌러도 그 시각부터 센다
    #[test]
    fn plan_by_press_time() {
        // 15시에 눌러도 17시까지 기다리고 18:30 까지 본다
        let w = Wait::new(What::Eve17, at("202612221500")).unwrap();
        assert_eq!(
            (w.base().as_str(), w.left(at("202612221500"))),
            ("202612221700", 7200)
        );
        assert_eq!(w.deadline, at("202612221830"));
        // 17:40 에 누르면 바로 묻고 거기서 90분
        let w = Wait::new(What::Eve17, at("202612221740")).unwrap();
        assert_eq!(
            (w.left(at("202612221740")), w.deadline),
            (0, at("202612221910"))
        );
        // 전날 밤에 누른 05시 대기 → 다음 날 05시(달 넘김도)
        let w = Wait::new(What::Dawn05, at("202612312230")).unwrap();
        assert_eq!(
            (w.base().as_str(), w.deadline),
            ("202701010500", at("202701010630"))
        );
        assert!(
            w.before_text(at("202612312230"))
                .contains("내일 05:00 까지 6시간 30분")
        );
        let w = Wait::new(What::Dawn05, at("202612220430")).unwrap();
        assert_eq!(w.base(), "202612220500");
        assert!(Wait::new(What::Dawn05, at("202612220610")).is_none());
    }

    #[test]
    fn base_of_report() {
        let w = Wait::new(What::Eve17, at("202612221500")).unwrap();
        assert_eq!(w.base_for("202612221500"), "202612221700");
        assert_eq!(w.base_for("202612221730"), "202612221730");
        assert_eq!(
            w.base_for("202612201800"),
            "202612221700",
            "다른 날을 골라 둔 것은 쓰지 않는다"
        );
        let w = Wait::new(What::Dawn05, at("202612222200")).unwrap();
        assert_eq!(w.base_for("202612222200"), "202612230500");
    }

    /// 05시 — 관측이 결측 줄만이거나 통보문이 전날 것이면 아직
    #[test]
    fn dawn_needs_all_three() {
        let mut w = Wait::new(What::Dawn05, at("202612230450")).unwrap();
        let mut f = Fake {
            obs: 0,
            notice: "202612221700",
            short: "202612221700",
            urls: vec![],
        };
        assert!(!w.check(&mut f, at("202612230500")));
        assert_eq!(
            w.text(),
            "관측 0/18곳 · 통보문 22일 17시 · 단기예보 22일 17시"
        );
        f.obs = 18;
        assert!(
            !w.check(&mut f, at("202612230501")),
            "관측만으로는 만들지 않는다"
        );
        f.notice = "202612230500";
        f.short = "202612230500";
        f.urls.clear();
        assert!(w.check(&mut f, at("202612230507")));
        assert!(
            f.urls.iter().all(|u| !u.contains("awsh")),
            "된 것은 다시 묻지 않는다"
        );
        // 지점 장애 — 20분 뒤에는 9곳이라도
        let mut w = Wait::new(What::Dawn05, at("202612230450")).unwrap();
        f.obs = 10;
        assert!(!w.check(&mut f, at("202612230510")));
        assert!(w.check(&mut f, at("202612230521")));
    }

    #[test]
    fn eve_needs_exact_issue() {
        let mut w = Wait::new(What::Eve17, at("202612221655")).unwrap();
        let mut f = Fake {
            obs: 0,
            notice: "202612221100",
            short: "202612221700",
            urls: vec![],
        };
        assert!(!w.check(&mut f, at("202612221705")));
        assert_eq!(w.text(), "통보문 11시 · 단기예보 17시 ✓");
        assert!(w.fail_text().contains("18:30"));
        f.notice = "202612221700";
        assert!(w.check(&mut f, at("202612221706")));
    }
}
