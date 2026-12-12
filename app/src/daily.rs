//! 일일상황보고 강수량(1강~18강 · 기준강수량) · [다우지점] 출처 고르기 — 파이썬 rhwp 길과 같은 차례(2026-12-04 파이썬 b1a27f2):
//! `server/jobs._일일스방` · `_일일다우조각`, `kma_data_processor._강수량모으기` · `보고서기준_다우지점` · `강우강풍_알림말`.
//!
//! - '강우/강풍 보고서 기준'(rain_report_basis): 스방 [강우/강풍] 화면 그대로 — 강수량 = 시군 기간누적, [다우지점] = 화면 순위 3곳.
//!   못 받으면 **기상청으로 대신하지 않는다** — 1강~18강 · 기준강수량 · [다우지점] 을 비우고 끝나고 알린다.
//! - 스방 평균강수량(precip_src avg · both): 못 받으면 기상청 AWS 로 대신하고 알린다.
//! - 다우지점 스방 데이터(daw_src bangjae, 265개소): ⚠️ Rust 판에 없다(스방 프로그램 bangjae 안 코드) — 기상청 AWS 로 넣고 알린다.
//! - 기상청 지점 대조(`_강우강풍_대조` — 스방 값이 기상청과 다른 곳 알림): ⚠️ Rust 판에 없다(같은 까닭) — 로그에 그렇다고 적는다.
//!
//! '📢 ' 로 시작하는 줄은 앱이 팝업으로도 띄운다(api.rs run_job).

use crate::bangjae::RainReport;
use chrono::NaiveDateTime;
use jaenan_core::rain::Given;
use serde_json::{Map, Value};
use std::collections::HashMap;

/// 일일상황보고 날씨(강수량 · 다우지점) 자료 — 스방 강우/강풍(기본) · 기상청 AWS. `daily_rain_src` 가 없으면 옛 `rain_report_basis`, 그것도 없으면 스방.
/// 스방에 닿지 않으면 [`crate::panels::mask_bangjae`] 가 기상청으로 돌린다(설정은 그대로)
pub fn rain_basis(p: &Map<String, Value>) -> bool {
    match p.get("daily_rain_src").and_then(|v| v.as_str()) {
        Some("kma") => false,
        Some("bangjae") => true,
        _ => p
            .get("rain_report_basis")
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
    }
}

/// 일일상황보고 ⚙ 의 스방 선택(실행용 — 스방에 못 닿으면 `panels::run_prefs` 가 이미 기상청 쪽으로 가린 값)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opts {
    pub basis: bool,
    pub avg: bool,
    pub daw_bangjae: bool,
    pub per: usize,
    pub total: usize,
}

impl Opts {
    /// 런처 설정 → 서버판 인자와 같은 뜻(webui/app._일일스방인자 · jobs.인자정의['daily'] — daw_per 1~5, daw_total 1~30, 밖이면 기본값)
    pub fn from_prefs(p: &Map<String, Value>) -> Self {
        let int = |k: &str, lo: i64, hi: i64, d: usize| {
            let v = p.get(k).and_then(|v| {
                v.as_i64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            });
            v.filter(|n| (lo..=hi).contains(n))
                .map(|n| n as usize)
                .unwrap_or(d)
        };
        Self {
            basis: rain_basis(p),
            avg: matches!(
                p.get("precip_src").and_then(|v| v.as_str()),
                Some("avg" | "both")
            ), // 병기도 칸이 하나라 평균
            daw_bangjae: p.get("daw_src").and_then(|v| v.as_str()) == Some("bangjae"),
            per: int("daw_per_sigun", 1, 5, 2),
            total: int("daw_total", 1, 30, 10),
        }
    }
    pub fn uses_bangjae(&self) -> bool {
        self.basis || self.avg || self.daw_bangjae
    }
    pub fn kma_only(self) -> Self {
        Self {
            basis: false,
            avg: false,
            daw_bangjae: false,
            ..self
        }
    }
}

/// 스방에서 받기 — 앱은 [`Live`](진짜 스방), 시험은 가짜
pub trait Source {
    fn report(&mut self, st: NaiveDateTime, en: NaiveDateTime) -> Result<RainReport, String>;
    fn avg(&mut self, st: NaiveDateTime, en: NaiveDateTime)
    -> Result<HashMap<String, f64>, String>;
}

pub struct Live;
impl Source for Live {
    fn report(&mut self, st: NaiveDateTime, en: NaiveDateTime) -> Result<RainReport, String> {
        crate::bangjae::rain_report(st, en)
    }
    fn avg(
        &mut self,
        st: NaiveDateTime,
        en: NaiveDateTime,
    ) -> Result<HashMap<String, f64>, String> {
        crate::bangjae::sigun_avg(st, en)
    }
}

/// [다우지점] 칸을 어떻게
#[derive(Clone, Debug, PartialEq)]
pub enum Daw {
    /// 이 지점들 그대로 [(mm, 시군, 지점)](스방 화면 순위)
    Picks(Vec<(f64, String, String)>),
    /// 기상청 AWS 이틀 누계 상위(시군당 per · 모두 total — `jaenan_reports::daily_daw_kma`)
    Kma,
    /// 칸을 건드리지 않는다(보고서 기준인데 못 받음 · 형식이 바뀐 듯)
    Leave,
}

pub struct Plan {
    /// None = 기상청 AWS(core 기본)
    pub rain: Option<Given>,
    pub daw: Daw,
    pub log: Vec<String>,
}

/// 실패 · 형식 바뀜 → 끝나고 띄울 말(kma_data_processor.강우강풍_알림말 의 앞 두 덩이, 같은 글). 없으면 빈 글.
/// shortcut: 셋째 덩이('기상청 지점인데 스방 값이 기상청과 다른 곳')는 대조를 옮기지 않아 없다
pub fn notice(fail: &[&str], format_changed: bool) -> String {
    let mut l: Vec<String> = vec![];
    if !fail.is_empty() {
        l.push(format!(
            "스방 [강우/강풍] 보고서를 받지 못해 {} 칸을 넣지 않았습니다.",
            fail.join("·")
        ));
        l.push("(보고서 기준 옵션이라 기상청 값으로 대신하지 않았습니다)".into());
    }
    if format_changed {
        if !l.is_empty() {
            l.push(String::new());
        }
        l.push("시군 평균에는 비가 있는데 다우지점을 하나도 읽지 못해 다우지점 칸을 그대로 두었습니다.".into());
        l.push(
            "스방 [강우/강풍] 화면(응답) 형식이 바뀌었을 수 있습니다 — 화면을 직접 확인해 주세요."
                .into(),
        );
    }
    l.join("\n")
}

/// 스방 [강우/강풍] 화면 — 같은 기간은 한 번만(성공만 기억 — 실패면 다음 칸에서 다시 해 본다, kp.강우강풍보고 와 같다)
struct Report<'a> {
    src: &'a mut dyn Source,
    got: Option<RainReport>,
    st: NaiveDateTime,
    en: NaiveDateTime,
}
impl Report<'_> {
    fn get(&mut self, log: &mut Vec<String>) -> Option<RainReport> {
        if self.got.is_none() {
            match self.src.report(self.st, self.en) {
                Ok(r) => self.got = Some(r),
                Err(e) => log.push(format!("[강우/강풍] 스방 조회 실패: {e}")),
            }
        }
        self.got.clone()
    }
}

/// 출처를 고른다. tm = 기준 일시, start = 강수 기간 시작(precip_start — 비면 전일 00시). 스방은 이 안에서만 부른다
pub fn plan(o: &Opts, tm: &str, start: Option<&str>, src: &mut dyn Source) -> Plan {
    let mut log = vec![];
    let Some((st, en)) = jaenan_core::rain::period(tm, start) else {
        return Plan {
            rain: None,
            daw: Daw::Kma,
            log,
        };
    };
    let mut rep = Report {
        src,
        got: None,
        st,
        en,
    };
    let mut fail: Vec<&str> = vec![];
    let mut format_changed = false;

    // 강수량 — kp._강수량모으기: 보고서 기준 → 스방 평균 → 기상청
    let rain = if o.basis {
        match rep.get(&mut log) {
            Some(r) if !r.avg.is_empty() => {
                log.push("[강수량] 스방 강우/강풍 보고서 기준(시군별 기간누적)".into());
                Some(Given::Avg(r.avg))
            }
            _ => {
                fail.push("강수량");
                log.push("[강수량] 스방 강우/강풍 보고서를 못 받아 강수량을 넣지 않는다(보고서 기준 — 기상청으로 대신하지 않음)".into());
                Some(Given::Blank)
            }
        }
    } else if o.avg {
        match rep.src.avg(st, en) {
            Ok(m) if !m.is_empty() => {
                log.push(format!(
                    "[강수량] 스마트통합방재시스템 평균 {}~{}",
                    st.format("%m-%d %H시"),
                    en.format("%m-%d %H시")
                ));
                Some(Given::Avg(m))
            }
            r => {
                log.push(format!(
                    "[강수량] 스방 평균을 못 받아 기상청 AWS 로 대신한다({})",
                    r.err().unwrap_or_else(|| "비어 옴".into())
                ));
                log.push("📢 스방 평균강수량을 받지 못해 강수량(1강~18강)을 기상청 AWS 지점 값으로 넣었습니다(파이썬 판과 같다).".into());
                None
            }
        }
    } else {
        None
    };

    // [다우지점] — server/jobs._일일다우조각: 보고서 기준 → 스방 265개소 → 기상청
    let daw = if o.basis {
        match rep.get(&mut log) {
            None => {
                fail.push("다우지점");
                log.push("[다우지점] 스방 강우/강풍 보고서를 못 받아 넣지 않는다(보고서 기준 — 기상청으로 대신하지 않음)".into());
                Daw::Leave
            }
            // 시군 평균엔 비가 있는데 다우지점이 하나도 없다면 '비가 안 왔다'가 아니라 못 읽은 것 — 칸을 그대로 두고 알린다
            Some(r) if r.top.is_empty() && r.avg.values().any(|v| *v > 0.0) => {
                format_changed = true;
                log.push("[다우지점] 시군 평균엔 비가 있는데 다우지점을 하나도 읽지 못했다 — 스방 화면(응답) 형식이 바뀌었을 수 있다. 칸을 그대로 둔다".into());
                Daw::Leave
            }
            Some(r) => {
                if !r.top.is_empty() {
                    log.push(format!(
                        "[다우지점] 스방 강우/강풍 보고서 {}곳: {}",
                        r.top.len(),
                        r.top
                            .iter()
                            .map(|(s, n, v)| format!("{s}-{n} {v:.1}mm"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                log.push("[강우/강풍] 기상청 지점 대조(스방 값이 기상청과 다른 곳 알림)는 Rust 판에 아직 없다 — 스방 화면 값 그대로".into());
                Daw::Picks(r.top.into_iter().map(|(s, n, v)| (v, s, n)).collect())
            }
        }
    } else if o.daw_bangjae {
        log.push("[다우지점] 스방 265개소는 Rust 판에 아직 없다 — 기상청 AWS 로 대신한다".into());
        log.push("📢 Rust 판은 아직 스방 265개소 다우지점을 받지 못해 이번 [다우지점] 칸을 기상청 AWS 지점으로 넣었습니다(일일상황보고 ⚙ 다우지점을 '기상청 AWS 만'으로 두면 이 알림은 뜨지 않습니다).".into());
        Daw::Kma
    } else {
        Daw::Kma
    };

    if o.basis {
        let n = notice(&fail, format_changed);
        if !n.is_empty() {
            log.push(format!("📢 {n}"));
        }
    }
    Plan { rain, daw, log }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TM: &str = "202612040700";

    /// 가짜 스방 — 부른 횟수 · 기간을 적는다
    #[derive(Default)]
    struct Fake {
        report: Option<RainReport>,
        avg: Option<HashMap<String, f64>>,
        calls: Vec<(&'static str, NaiveDateTime, NaiveDateTime)>,
    }
    impl Source for Fake {
        fn report(&mut self, st: NaiveDateTime, en: NaiveDateTime) -> Result<RainReport, String> {
            self.calls.push(("report", st, en));
            self.report.clone().ok_or_else(|| "스방 안 닿음".into())
        }
        fn avg(
            &mut self,
            st: NaiveDateTime,
            en: NaiveDateTime,
        ) -> Result<HashMap<String, f64>, String> {
            self.calls.push(("avg", st, en));
            self.avg.clone().ok_or_else(|| "스방 안 닿음".into())
        }
    }

    fn o(basis: bool, avg: bool, daw: bool) -> Opts {
        Opts {
            basis,
            avg,
            daw_bangjae: daw,
            per: 2,
            total: 10,
        }
    }
    fn screen() -> RainReport {
        let t = |s: &str, n: &str, v: f64| (s.to_string(), n.to_string(), v);
        RainReport {
            avg: [("함양군", 5.0), ("산청군", 4.0)]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
            top: vec![t("함양군", "평정", 5.5), t("산청군", "지리산", 4.5)],
            per_sigun: vec![t("함양군", "평정", 5.5), t("산청군", "지리산", 4.5)],
        }
    }
    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M").unwrap()
    }
    fn popups(p: &Plan) -> Vec<&String> {
        p.log.iter().filter(|l| l.starts_with("📢 ")).collect()
    }

    /// tests/test_rhwp_daily_bangjae.py test_report_basis_uses_screen_top3 — 보고서 기준이 다우지점 스방보다 먼저, 화면 한 번
    #[test]
    fn basis_uses_screen_values() {
        let mut f = Fake {
            report: Some(screen()),
            ..Default::default()
        };
        let p = plan(&o(true, true, true), TM, None, &mut f);
        assert_eq!(p.rain, Some(Given::Avg(screen().avg)));
        assert_eq!(
            p.daw,
            Daw::Picks(vec![
                (5.5, "함양군".into(), "평정".into()),
                (4.5, "산청군".into(), "지리산".into())
            ])
        );
        assert!(popups(&p).is_empty(), "{:?}", p.log);
        assert_eq!(
            f.calls,
            vec![("report", at("202612030000"), at("202612040700"))]
        ); // 강수량 · 다우지점이 같은 화면 한 번 · 평균은 안 부름
    }

    /// test_report_basis_failure_leaves_blank_and_tells — 기상청으로 대신하지 않고 비우고 알린다(실패는 기억하지 않아 다우지점에서 한 번 더)
    #[test]
    fn basis_failure_blank_and_tell() {
        let mut f = Fake::default();
        let p = plan(&o(true, false, false), TM, Some("2026-12-03 06"), &mut f);
        assert_eq!(p.rain, Some(Given::Blank));
        assert_eq!(p.daw, Daw::Leave);
        let pop = popups(&p);
        assert_eq!(pop.len(), 1);
        assert!(
            pop[0].contains("강수량·다우지점 칸을 넣지 않았습니다")
                && pop[0].contains("기상청 값으로 대신하지 않았습니다"),
            "{}",
            pop[0]
        );
        assert_eq!(f.calls.len(), 2);
        assert_eq!(
            (f.calls[0].1, f.calls[0].2),
            (at("202612030600"), at("202612040700"))
        ); // 기간 시작 그대로(스방은 날짜만 쓴다 — bangjae.rs)
    }

    /// test_report_basis_format_changed_keeps_field — 평균엔 비가 있는데 다우지점이 없다
    #[test]
    fn basis_format_changed() {
        let mut f = Fake {
            report: Some(RainReport {
                top: vec![],
                ..screen()
            }),
            ..Default::default()
        };
        let p = plan(&o(true, false, false), TM, None, &mut f);
        assert_eq!(p.daw, Daw::Leave);
        assert!(matches!(p.rain, Some(Given::Avg(_))));
        assert!(popups(&p)[0].contains("형식이 바뀌었을 수 있습니다"));
        // 정말 비가 없으면 빈 순위가 맞다(칸은 건드리지 않음 · 알림 없음)
        let mut f = Fake {
            report: Some(RainReport {
                top: vec![],
                avg: [("함양군".to_string(), 0.0)].into(),
                per_sigun: vec![],
            }),
            ..Default::default()
        };
        let p = plan(&o(true, false, false), TM, None, &mut f);
        assert_eq!(p.daw, Daw::Picks(vec![]));
        assert!(popups(&p).is_empty());
    }

    /// 평균강수량 — 받으면 그 값, 못 받으면 기상청 AWS 로 대신하고 알린다(파이썬 rhwp 길과 같다)
    #[test]
    fn avg_then_fallback() {
        let m: HashMap<String, f64> = [("창원시".to_string(), 1.5)].into();
        let mut f = Fake {
            avg: Some(m.clone()),
            ..Default::default()
        };
        let p = plan(&o(false, true, false), TM, None, &mut f);
        assert_eq!(p.rain, Some(Given::Avg(m)));
        assert_eq!(p.daw, Daw::Kma);
        assert!(popups(&p).is_empty());
        let mut f = Fake::default();
        let p = plan(&o(false, true, false), TM, None, &mut f);
        assert_eq!(p.rain, None);
        assert!(popups(&p)[0].contains("기상청 AWS 지점 값으로 넣었습니다"));
    }

    /// 다우지점 스방 265개소 — Rust 판에 없다: 스방을 부르지 않고 기상청 AWS + 알림
    #[test]
    fn daw_265_not_ported_tells() {
        let mut f = Fake {
            report: Some(screen()),
            avg: Some(HashMap::new()),
            ..Default::default()
        };
        let p = plan(&o(false, false, true), TM, None, &mut f);
        assert_eq!(p.daw, Daw::Kma);
        assert!(f.calls.is_empty());
        assert!(
            popups(&p)[0].contains("기상청 AWS 지점으로 넣었습니다"),
            "{:?}",
            p.log
        );
    }

    /// test_no_options_is_kma_as_before — 아무것도 안 고르면 스방을 부르지 않는다
    #[test]
    fn no_options_is_kma() {
        let mut f = Fake::default();
        let p = plan(&o(false, false, false), TM, None, &mut f);
        assert_eq!((p.rain, p.daw), (None, Daw::Kma));
        assert!(f.calls.is_empty() && p.log.is_empty());
    }

    #[test]
    fn opts_from_prefs_like_server_args() {
        let p: Map<String, Value> = serde_json::from_value(serde_json::json!({"rain_report_basis": true, "precip_src": "both", "daw_src": "bangjae", "daw_per_sigun": 9, "daw_total": "7"})).unwrap();
        assert_eq!(
            Opts::from_prefs(&p),
            Opts {
                basis: true,
                avg: true,
                daw_bangjae: true,
                per: 2,
                total: 7
            }
        ); // 1~5 밖이면 기본 2
        assert!(!Opts::from_prefs(&p).kma_only().uses_bangjae());
        // 기본은 스방 강우/강풍(2026-12-13) — 새 키가 옛 키보다 먼저
        assert_eq!(Opts::from_prefs(&Map::new()), o(true, false, false));
        let m = |j: Value| serde_json::from_value::<Map<String, Value>>(j).unwrap();
        assert!(!rain_basis(&m(
            serde_json::json!({"daily_rain_src": "kma"})
        )));
        assert!(!rain_basis(&m(
            serde_json::json!({"rain_report_basis": false})
        )));
        assert!(rain_basis(&m(
            serde_json::json!({"daily_rain_src": "bangjae", "rain_report_basis": false})
        )));
        // 스방에 못 닿으면 기상청 AWS 로 — 기본값이어도
        let mut q = Map::new();
        assert!(crate::panels::mask_bangjae(&mut q).contains(&"rain_report_basis"));
        assert!(!rain_basis(&q));
    }

    #[test]
    fn notice_text_like_python() {
        assert_eq!(notice(&[], false), "");
        assert_eq!(
            notice(&["강수량"], false),
            "스방 [강우/강풍] 보고서를 받지 못해 강수량 칸을 넣지 않았습니다.\n(보고서 기준 옵션이라 기상청 값으로 대신하지 않았습니다)"
        );
    }
}
