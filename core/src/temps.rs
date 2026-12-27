//! 시군 현재기온 — 파이썬 collect_current_temperatures(일일상황보고의 시군 칸)
//!
//! 요청 정시를 매분자료(nph-aws2_min)에서 먼저 — 정시자료(awsh)는 정시 직후 몇 분 비어 이전 정시로 폴백되며 엉뚱한 시각이 들어갔다.
//! 매분자료에 없으면 정시자료로 지금 정시 → -1 → -2 → -3시간.

use crate::{Ctx, REP_STN, SIGUN, Values, kma, py_float};
use chrono::{Duration, NaiveDateTime, Timelike};
use std::collections::HashMap;

/// 매분자료 tm 한 시각 → {지점: 기온}. 열: YYMMDDHHMI STN WD1 WS1 WDS WSS WD10 WS10 TA …
fn from_min(ctx: &mut Ctx, tm: &str) -> HashMap<u32, f64> {
    let url = format!(
        "{}/api/typ01/cgi-bin/url/nph-aws2_min?tm2={tm}&stn=0&disp=0&help=0&authKey=",
        kma::HOST
    );
    let mut out = HashMap::new();
    let Some(t) = kma::get_text(ctx.fetch, &url) else {
        return out;
    };
    for ln in t.lines() {
        if ln.trim().is_empty() || ln.starts_with('#') {
            continue;
        }
        let p: Vec<&str> = ln.split_whitespace().collect();
        if p.len() < 9 {
            continue;
        }
        let (Ok(stn), Ok(ta)) = (p[1].parse::<u32>(), p[8].parse::<f64>()) else {
            continue;
        };
        if REP_STN.contains(&stn) && ta > -50.0 {
            out.insert(stn, ta);
        }
    }
    out
}

/// 정시자료 awsh(var=TA) — 열: YYMMDDHHMI STN TA (파이썬 _get_kma_weather_data_once)
fn from_awsh(ctx: &mut Ctx, tm: &str) -> HashMap<u32, f64> {
    let url = format!(
        "{}/api/typ01/url/awsh.php?var=TA&tm={tm}&help=0&authKey=",
        kma::HOST
    );
    let mut out = HashMap::new();
    let Some(t) = kma::get_text(ctx.fetch, &url) else {
        return out;
    };
    for ln in t.lines() {
        if ln.trim().is_empty() || ln.starts_with('#') {
            continue;
        }
        let p: Vec<&str> = ln.split_whitespace().collect();
        if p.len() < 3 {
            continue;
        }
        let (Ok(stn), Ok(ta)) = (p[1].parse::<u32>(), p[2].parse::<f64>()) else {
            continue;
        };
        if REP_STN.contains(&stn) {
            out.insert(stn, ta);
        }
    }
    out
}

/// 대표지점이 빠진 시군 — 같은 지점의 직전 정시(최대 3시간 앞) 값으로 채웠으면 at = (YYYYMMDDHHMM, 값), 그래도 없으면 None.
/// 보고서는 그 칸을 빨간 글씨로, 작업은 팝업으로 알린다(행망 시험 2026-11-27 — 의령 263 이 10:29 부터 결측이라 칸이 비었다)
#[derive(Clone, Debug)]
pub struct Sub {
    pub sigun: &'static str,
    pub stn: u32,
    pub at: Option<(String, f64)>,
}
impl Sub {
    /// 팝업 · 로그 한 줄
    pub fn note(&self) -> String {
        match &self.at {
            Some((tm, _)) => format!(
                "{} 현재기온: 대표지점({}) 자료 없음 — {}시 정시 값으로 대신함(보고서는 빨간 글씨)",
                self.sigun,
                self.stn,
                tm.get(8..10).unwrap_or("?")
            ),
            None => format!(
                "{} 현재기온: 대표지점({}) 자료 없음 — 대신할 값도 없어 '자료없음'",
                self.sigun, self.stn
            ),
        }
    }
    /// 칸에 넣을 글(소수 dec 자리) — 없으면 '자료없음'
    pub fn cell(&self, dec: usize) -> String {
        self.at
            .as_ref()
            .map(|(_, v)| format!("{v:.dec$}"))
            .unwrap_or_else(|| "자료없음".into())
    }
}

thread_local! {
    /// 이번 작업에서 사람이 꼭 봐야 할 것(대신 채운 현재기온 등) — 앱이 작업 끝에 `take_notes` 로 꺼내 팝업
    static NOTES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// 알아 두면 되는 것(두어 시군만 못 받은 강수량 등) — 팝업 없이 로그 줄로만
    static LOGS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
pub fn push_note(s: String) {
    NOTES.with(|n| {
        let mut n = n.borrow_mut();
        if !n.contains(&s) {
            n.push(s);
        }
    });
}
/// 로그에만 남길 줄 — 거의 늘 있는 작은 빠짐까지 팝업을 띄우면 정작 볼 것을 안 보게 된다(사용자 2026-12-27)
pub fn push_log(s: String) {
    LOGS.with(|n| {
        let mut n = n.borrow_mut();
        if !n.contains(&s) {
            n.push(s);
        }
    });
}
/// [`push_log`] 줄을 꺼낸다 — [`take_notes`] 보다 먼저(거기서 비운다)
pub fn take_logs() -> Vec<String> {
    LOGS.with(|n| std::mem::take(&mut *n.borrow_mut()))
}
/// 18개 시군 가운데 이만큼부터 빠져야 팝업 — 한두 곳의 관측 장비는 거의 늘 비어 있다
pub const LOST_MANY: usize = 4;
/// 시군 몇 곳이 빠졌다 — 많으면 팝업, 두어 곳이면 로그 줄로만
pub fn push_lost(n: usize, s: String) {
    if n >= LOST_MANY {
        push_note(s);
    } else if n > 0 {
        push_log(s);
    }
}
pub fn take_notes() -> Vec<String> {
    take_logs();
    let mut v = merge_notes(NOTES.with(|n| std::mem::take(&mut *n.borrow_mut())));
    v.extend(crate::source::take_old()); // 기한 지난 자료로 만든 것 — 보고서 하나에 한 줄
    v
}

/// 같은 까닭의 현재기온 줄을 한 줄로 — 「창원 현재기온: 대표지점(155) 자료 없음 — 21시 정시 값으로 대신함…」 18줄 →
/// 「현재기온 18개 시군 대표지점 자료 없음 — 21시 정시 값으로 대신함…: 창원(155) · 진주(192) …」(팝업이 화면을 넘지 않게)
fn merge_notes(v: Vec<String>) -> Vec<String> {
    const MID: &str = " 현재기온: 대표지점(";
    const TAIL: &str = ") 자료 없음 — ";
    let mut out: Vec<String> = vec![];
    // 까닭 → (out 의 자리, [시군(지점)])
    let mut groups: Vec<(String, usize, Vec<String>)> = vec![];
    for s in v {
        let parsed = s.split_once(MID).and_then(|(sigun, rest)| {
            rest.split_once(TAIL)
                .map(|(stn, why)| (format!("{sigun}({stn})"), why.to_string()))
        });
        match parsed {
            Some((who, why)) => match groups.iter_mut().find(|g| g.0 == why) {
                Some(g) => g.2.push(who),
                None => {
                    out.push(String::new());
                    groups.push((why, out.len() - 1, vec![who]));
                }
            },
            None => out.push(s),
        }
    }
    for (why, i, who) in groups {
        out[i] = if who.len() == 1 {
            let (sigun, stn) = who[0].split_once('(').unwrap_or((&who[0], ""));
            format!("{sigun}{MID}{}{TAIL}{why}", stn.trim_end_matches(')'))
        } else {
            let all = if who.len() == SIGUN_N {
                " — 모든 시군이라 기상청 현재 자료가 아직 안 올라왔을 수 있습니다"
            } else {
                ""
            };
            format!(
                "현재기온 {}개 시군 대표지점 자료 없음 — {why}{all}: {}",
                who.len(),
                who.join(" · ")
            )
        };
    }
    out
}

const SIGUN_N: usize = 18;

/// 빠진 (시군, 대표지점) → 정시자료 awsh 로(그 정시부터 3시간 앞까지). 메모도 남긴다
pub fn backfill(ctx: &mut Ctx, used: &str, missing: &[(&'static str, u32)]) -> Vec<Sub> {
    let mut subs: Vec<Sub> = missing
        .iter()
        .map(|(c, s)| Sub {
            sigun: c,
            stn: *s,
            at: None,
        })
        .collect();
    if let Ok(t) = NaiveDateTime::parse_from_str(used.get(..12).unwrap_or(""), "%Y%m%d%H%M") {
        let t = t.with_minute(0).unwrap();
        for h in 0..=3 {
            if subs.iter().all(|s| s.at.is_some()) {
                break;
            }
            // 그 정시 정시자료(awsh)부터 — 매분자료에 없어도 정시자료엔 있을 수 있다. 이어 1~3시간 앞
            let tm = (t - Duration::hours(h)).format("%Y%m%d%H%M").to_string();
            let got = from_awsh(ctx, &tm);
            for s in subs.iter_mut().filter(|s| s.at.is_none()) {
                if let Some(v) = got.get(&s.stn).filter(|v| **v > -50.0) {
                    s.at = Some((tm.clone(), *v));
                }
            }
        }
    }
    for s in &subs {
        push_note(s.note());
    }
    subs
}

/// 시군 현재기온 + 빠진 대표지점 메움(Sub). 값들에는 메운 값도 들어 있다
pub fn collect_full(ctx: &mut Ctx) -> (Vec<(&'static str, f64)>, Option<String>, Vec<Sub>) {
    let (mut out, used) = collect(ctx);
    let Some(u) = used.clone() else {
        return (out, used, vec![]);
    };
    if out.is_empty() || out.len() == SIGUN.len() {
        return (out, used, vec![]); // 통째로 못 받은 건 메울 일이 아니다
    }
    let missing: Vec<(&'static str, u32)> = SIGUN
        .iter()
        .zip(REP_STN)
        .filter(|(c, _)| !out.iter().any(|x| x.0 == **c))
        .map(|(c, s)| (*c, s))
        .collect();
    let subs = backfill(ctx, &u, &missing);
    for s in &subs {
        if let Some((_, v)) = s.at {
            out.push((s.sigun, v));
        }
    }
    out.sort_by_key(|x| SIGUN.iter().position(|c| *c == x.0));
    (out, used, subs)
}

/// 시군 현재기온(관제순, -50 이하 결측은 빠짐)과 쓴 정시 — 파이썬 collect_current_temperatures 의 (city_temps, used_tm)
pub fn collect(ctx: &mut Ctx) -> (Vec<(&'static str, f64)>, Option<String>) {
    let Ok(base) = NaiveDateTime::parse_from_str(ctx.tm.get(..12).unwrap_or(""), "%Y%m%d%H%M")
    else {
        return (vec![], None);
    };
    let base = base.with_minute(0).unwrap();
    let cands: Vec<String> = (0..4)
        .map(|h| (base - Duration::hours(h)).format("%Y%m%d%H%M").to_string())
        .collect();
    let mut got = from_min(ctx, &cands[0]);
    let mut used = (!got.is_empty()).then(|| cands[0].clone());
    if got.is_empty() {
        for tm in &cands {
            got = from_awsh(ctx, tm);
            if !got.is_empty() {
                used = Some(tm.clone());
                break;
            }
        }
    }
    let out = SIGUN
        .iter()
        .zip(REP_STN)
        .filter_map(|(c, stn)| got.get(&stn).filter(|t| **t > -50.0).map(|t| (*c, *t)))
        .collect();
    (out, used)
}

/// 칸 채우기 — 대신 채운 시군(Sub, 보고서가 빨간 글씨로)과 실제로 쓴 정시(하나도 못 받았으면 None).
/// 기준 정시 자료가 아직 없어 앞 정시 값을 넣었으면 메모 한 줄(사용자 2026-12-27 "그냥 쓴 자료의 시각을 써").
/// 메모에 '모든 시군' 을 적지 않는다 — 아침 자동은 그 말이 있으면 보내지 않고 미룬다(server autodaily::not_yet)
pub fn fill(ctx: &mut Ctx, v: &mut Values) -> (Vec<Sub>, Option<String>) {
    for c in SIGUN {
        v.insert(c.into(), "none".into());
    }
    if ctx.kind.skip("현재기온") {
        return (vec![], None);
    }
    let (out, used, subs) = collect_full(ctx);
    let used = used.filter(|_| !out.is_empty());
    if let Some(u) = used.as_deref().filter(|u| u.get(..10) != ctx.tm.get(..10)) {
        let hh = |s: &str| s.get(8..10).unwrap_or("?").to_string();
        push_note(format!(
            "현재기온 — {}시 자료를 받지 못해 {}시 값을 넣었습니다(보고서 기온표 위 기준 글에 적음)",
            hh(&ctx.tm),
            hh(u)
        ));
    }
    for (c, t) in out {
        v.insert(c.into(), py_float(t));
    }
    (subs, used)
}

#[cfg(test)]
mod merge_tests {
    /// 두어 곳은 로그로만, 많으면 팝업으로 — 지난 작업의 로그는 다음 작업에 섞이지 않는다
    #[test]
    fn 두어_시군이_빠진_것은_팝업하지_않는다() {
        use super::*;
        take_notes();
        push_lost(0, "없음".into());
        push_lost(3, "세 곳".into());
        push_lost(3, "세 곳".into());
        push_lost(4, "네 곳".into());
        assert_eq!(take_logs(), vec!["세 곳"]);
        assert_eq!(take_notes(), vec!["네 곳"]);
        push_log("남은 줄".into());
        take_notes();
        assert!(take_logs().is_empty());
    }

    #[test]
    fn 같은_까닭의_현재기온_줄은_한_줄로() {
        let n = |c: &str, s: u32, h: &str| {
            format!(
                "{c} 현재기온: 대표지점({s}) 자료 없음 — {h}시 정시 값으로 대신함(보고서는 빨간 글씨)"
            )
        };
        let v = super::merge_notes(vec![
            "특보 없음".into(),
            n("창원", 155, "21"),
            n("진주", 192, "21"),
            n("통영", 162, "20"),
        ]);
        assert_eq!(v.len(), 3, "{v:?}");
        assert_eq!(v[0], "특보 없음");
        assert_eq!(
            v[1],
            "현재기온 2개 시군 대표지점 자료 없음 — 21시 정시 값으로 대신함(보고서는 빨간 글씨): 창원(155) · 진주(192)"
        );
        assert_eq!(v[2], n("통영", 162, "20"), "하나면 그대로");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 11시 정시엔 의령(263)이 결측(-99), 10시엔 있다
    struct F;
    impl crate::Fetch for F {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            if url.contains("tm=202611271100") {
                Ok(b"# YYMMDDHHMI STN TA\n202611271100 263 -99.0\n".to_vec())
            } else if url.contains("tm=202611271000") {
                Ok(b"# YYMMDDHHMI STN TA\n202611271000 263 15.9\n".to_vec())
            } else {
                Err("없음".into())
            }
        }
    }
    #[test]
    fn 결측은_직전_정시로_메운다() {
        let mut f = F;
        let mut ctx = Ctx {
            tm: "202611271100".into(),
            now: chrono::NaiveDate::from_ymd_opt(2026, 11, 27)
                .unwrap()
                .and_hms_opt(11, 5, 0)
                .unwrap(),
            kind: crate::Kind::Daily,
            fetch: &mut f,
        };
        take_notes();
        let subs = backfill(&mut ctx, "202611271100", &[("의령", 263), ("산청", 289)]);
        assert_eq!(subs[0].at, Some(("202611271000".into(), 15.9)));
        assert_eq!(subs[0].cell(1), "15.9");
        assert!(subs[1].at.is_none() && subs[1].cell(1) == "자료없음");
        let n = take_notes();
        assert!(n[0].contains("의령") && n[0].contains("10시"), "{n:?}");
        assert!(n[1].contains("자료없음"));
    }

    /// `at` 정시에만 정시자료가 있다(빈 글이면 하나도 없음)
    struct At(&'static str);
    impl crate::Fetch for At {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            if self.0.is_empty() || !url.contains("var=TA") || !url.contains(self.0) {
                return Err("없음".into());
            }
            let rows: String = REP_STN
                .iter()
                .map(|s| format!("{} {s} 1.5\n", self.0))
                .collect();
            Ok(format!("# YYMMDDHHMI STN TA\n{rows}").into_bytes())
        }
    }
    fn used_at(at: &'static str) -> (Values, Option<String>, Vec<String>) {
        let mut f = At(at);
        let mut ctx = Ctx {
            tm: "202612270600".into(),
            now: chrono::NaiveDate::from_ymd_opt(2026, 12, 27)
                .unwrap()
                .and_hms_opt(6, 5, 0)
                .unwrap(),
            kind: crate::Kind::Daily,
            fetch: &mut f,
        };
        let mut v = Values::new();
        take_notes();
        let (_, used) = fill(&mut ctx, &mut v);
        (v, used, take_notes())
    }
    #[test]
    fn 앞_정시_값을_썼으면_그_시각을_알린다() {
        // 06시 자료가 있으면 알림 없음
        let (v, used, n) = used_at("202612270600");
        assert_eq!(
            (v["창원"].as_str(), used.as_deref()),
            ("1.5", Some("202612270600"))
        );
        assert!(n.is_empty(), "{n:?}");
        // 06시가 비어 05시 값 — 쓴 시각을 돌려주고 한 줄로 알린다
        let (v, used, n) = used_at("202612270500");
        assert_eq!(
            (v["창원"].as_str(), used.as_deref()),
            ("1.5", Some("202612270500"))
        );
        assert_eq!(n.len(), 1, "{n:?}");
        assert!(n[0].contains("06시") && n[0].contains("05시"), "{n:?}");
        assert!(
            !n[0].contains("모든 시군"),
            "아침 자동을 미루게 하면 안 된다: {n:?}"
        );
        // 하나도 없으면 쓴 시각도 없다
        let (v, used, _) = used_at("");
        assert_eq!((v["창원"].as_str(), used), ("none", None));
    }
}
