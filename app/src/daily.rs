//! 일일상황보고 강수량(1강~18강 · 기준강수량) · [다우지점] 출처 고르기 — 파이썬 rhwp 길과 같은 차례(2026-12-04 파이썬 b1a27f2):
//! `server/jobs._일일스방` · `_일일다우조각`, `kma_data_processor._강수량모으기` · `보고서기준_다우지점` · `강우강풍_알림말`.
//!
//! - '강우/강풍 보고서 기준'(rain_report_basis): 스방 [강우/강풍] 화면 그대로 — 강수량 = 시군 기간누적, [다우지점] = 화면 순위 3곳.
//!   못 받으면 **기상청으로 대신하지 않는다** — 1강~18강 · 기준강수량 · [다우지점] 을 비우고 끝나고 알린다.
//! - 스방 평균강수량(precip_src avg · both): 못 받으면 기상청 AWS 로 대신하고 알린다.
//! - 다우지점 스방 데이터(daw_src bangjae, 265개소): 스방 시간강우량(dt096)으로 지점별 기간 합 → 시군당 N · 모두 M
//!   (스방 프로그램 `방재시스템.다우지점` — [`crate::rain265`]). 못 받으면 기상청 AWS 로 넣고 알린다.
//! - 기상청 지점 대조(`_강우강풍_대조`): [다우지점] 에 넣은 스방 지점 중 기상청 지점(장치코드 3자리)을 같은 기간 기상청 AWS 값과 견주어,
//!   [`crate::rain265::DIFF_MM`] 넘게 다르면 알린다. 칸은 스방 값 그대로. 기상청 값은 `local::gather` 가 받아 [`check_lines`] 로.
//!
//! '📢 ' 로 시작하는 줄은 앱이 팝업으로도 띄운다(api.rs run_job).

use crate::bangjae::RainReport;
use crate::rain265::{self, Point};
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
    /// 스방 265개소 지점별 기간 합(시간강우량 dt096) — 많이 온 차례
    fn points(&mut self, st: NaiveDateTime, en: NaiveDateTime) -> Result<Vec<Point>, String>;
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
    fn points(&mut self, st: NaiveDateTime, en: NaiveDateTime) -> Result<Vec<Point>, String> {
        crate::bangjae::rain_points(st, en)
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
    /// 기상청 지점 대조 — [다우지점] 에 스방 지점을 넣었을 때만
    pub check: Option<KmaCheck>,
}

/// [다우지점] 에 넣은 스방 지점 중 기상청 지점 — 같은 기간 기상청 AWS 값은 부르는 쪽이 받아 [`check_lines`] 로
#[derive(Clone, Debug, PartialEq)]
pub struct KmaCheck {
    pub st: NaiveDateTime,
    pub en: NaiveDateTime,
    pub items: Vec<rain265::Check>,
}

impl KmaCheck {
    /// 기상청에 물을 지점번호
    pub fn stns(&self) -> Vec<u32> {
        self.items.iter().map(|c| c.stn).collect()
    }
}

/// 기상청 지점 대조 결과 → (로그 줄 — 다른 곳이 있으면 '📢 ' 알림까지, [기상 자료] '기상청 대조' 줄 글).
/// kma = 같은 기간 기상청 AWS {지점: mm}(`jaenan_core::rain::station_sums`) — kma_data_processor.강우강풍_알림말 셋째 덩이
pub fn check_lines(c: &KmaCheck, kma: &HashMap<u32, f64>) -> (Vec<String>, String) {
    let items: Vec<rain265::Check> = c
        .items
        .iter()
        .cloned()
        .map(|mut x| {
            x.kma = kma.get(&x.stn).copied();
            x
        })
        .collect();
    let mut log = vec![];
    if items.is_empty() {
        log.push("[기상청 대조] [다우지점] 에 넣은 스방 지점 중 기상청 지점이 없다".into());
        return (log, "기상청 지점 없음".into());
    }
    let missing: Vec<String> = items
        .iter()
        .filter(|x| x.kma.is_none())
        .map(|x| format!("{} {}({})", x.sigun, x.name, x.stn))
        .collect();
    if !missing.is_empty() {
        log.push(format!(
            "[기상청 대조] 기상청 AWS 값을 못 받아 견주지 못한 곳: {}",
            missing.join(", ")
        ));
    }
    let diffs: Vec<String> = items
        .iter()
        .filter(|x| x.differs())
        .map(rain265::diff_text)
        .collect();
    let same = items.iter().filter(|x| x.kma.is_some()).count() - diffs.len();
    let row = if !diffs.is_empty() {
        log.push(format!(
            "[기상청 대조] 기상청 지점인데 스방 값이 기상청과 {}mm 넘게 다른 곳 {}: {}",
            rain265::DIFF_MM,
            diffs.len(),
            diffs.join(", ")
        ));
        log.push(format!(
            "📢 기상청 지점인데 스방 값이 기상청과 다른 곳이 있습니다({}mm 이상):\n{}\n[다우지점] 칸은 스방 값 그대로 넣었습니다 — 필요하면 기상청 값으로 고쳐 주세요(스방 'h시'는 h:00~h:59 라 끝 시각 쪽 한 시간이 어긋날 수 있습니다).",
            rain265::DIFF_MM,
            diffs.join("\n")
        ));
        format!("다른 곳 {} — {}", diffs.len(), diffs.join(", "))
    } else if same > 0 {
        log.push(format!(
            "[기상청 대조] 기상청 지점 {same}곳 모두 기상청 AWS 와 같다({}mm 안)",
            rain265::DIFF_MM
        ));
        format!("기상청 지점 {same}곳 같음")
    } else {
        "기상청 값 못 받음".into()
    };
    (log, row)
}

/// [다우지점] 에 넣은 지점 → 기상청 대조 대상(스방 지점 목록을 못 받으면 로그만)
fn check_of(
    picks: &[(f64, String, String)],
    pts: Result<&[Point], &str>,
    st: NaiveDateTime,
    en: NaiveDateTime,
    log: &mut Vec<String>,
) -> Option<KmaCheck> {
    if picks.is_empty() {
        return None;
    }
    match pts {
        Ok(pts) => Some(KmaCheck {
            st,
            en,
            items: rain265::kma_picks(picks, pts),
        }),
        Err(e) => {
            log.push(format!(
                "[기상청 대조] 스방 지점 목록(시간강우량 dt096)을 못 받아 기상청 지점 대조를 못 했다: {e}"
            ));
            None
        }
    }
}

/// 실패 · 형식 바뀜 → 끝나고 띄울 말(kma_data_processor.강우강풍_알림말 의 앞 두 덩이, 같은 글). 없으면 빈 글.
/// 셋째 덩이('기상청 지점인데 스방 값이 기상청과 다른 곳')는 기상청 값을 받은 뒤 [`check_lines`] 가 따로 띄운다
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

/// 강수량 둘째 줄부터(N일간) — 첫 줄이 스방(강우/강풍 보고서 · 평균)이면 같은 스방으로 그 기간을 받는다.
/// 보고서 기준인데 못 받으면 비운다(기상청으로 대신하지 않는다 — 사용자 2026-12-14). 기상청 AWS 면 None
pub fn more_rain(
    o: &Opts,
    tm: &str,
    rows: &[u32],
    src: &mut dyn Source,
    log: &mut Vec<String>,
) -> Vec<Option<Given>> {
    let mut out = vec![];
    for &days in rows.iter().skip(1) {
        let p = jaenan_core::rain::days_start(tm, days)
            .and_then(|s| jaenan_core::rain::period(tm, Some(&s)));
        let Some((st, en)) = p else {
            out.push(None);
            continue;
        };
        let g = if o.basis {
            match src.report(st, en) {
                Ok(r) if !r.avg.is_empty() => {
                    log.push(format!(
                        "[강수량 {days}일간] 스방 강우/강풍 보고서 기준(시군별 기간누적)"
                    ));
                    Some(Given::Avg(r.avg))
                }
                r => {
                    log.push(format!(
                        "📢 스방 강우/강풍 {days}일간({}~{})을 받지 못해 강수량 {days}일간 줄을 비웠습니다 — 스방에 자료가 올라오면 [↻ 스방 · 06시 관측 다시 받기]로 다시 받으세요{}",
                        st.format("%m-%d %H시"),
                        en.format("%m-%d %H시"),
                        r.err().map(|e| format!("({e})")).unwrap_or_default()
                    ));
                    Some(Given::Blank)
                }
            }
        } else if o.avg {
            match src.avg(st, en) {
                Ok(m) if !m.is_empty() => Some(Given::Avg(m)),
                _ => {
                    log.push(format!(
                        "📢 스방 평균 {days}일간을 받지 못해 그 줄은 기상청 AWS 로 넣었습니다"
                    ));
                    None
                }
            }
        } else {
            None
        };
        out.push(g);
    }
    out
}

/// 출처를 고른다. tm = 기준 일시, start = 강수 기간 시작(precip_start — 비면 전일 00시). 스방은 이 안에서만 부른다
pub fn plan(o: &Opts, tm: &str, start: Option<&str>, src: &mut dyn Source) -> Plan {
    let mut log = vec![];
    let Some((st, en)) = jaenan_core::rain::period(tm, start) else {
        return Plan {
            rain: None,
            daw: Daw::Kma,
            log,
            check: None,
        };
    };
    let mut check = None;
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
                let picks: Vec<(f64, String, String)> =
                    r.top.into_iter().map(|(s, n, v)| (v, s, n)).collect();
                // 화면 다우지점은 이름만 준다 — 기상청 지점인지는 스방 지점 목록(dt096 장치코드)으로 가린다
                if !picks.is_empty() {
                    let pts = rep.src.points(st, en);
                    check = check_of(
                        &picks,
                        pts.as_deref().map_err(|e| e.as_str()),
                        st,
                        en,
                        &mut log,
                    );
                }
                Daw::Picks(picks)
            }
        }
    } else if o.daw_bangjae {
        match rep.src.points(st, en) {
            Ok(pts) => {
                let picks = rain265::top(&pts, o.per, o.total);
                log.push(format!(
                    "[다우지점] 스방 265개소(시간강우량) {}~{} · 시군당 {} · 모두 {} — {}곳{}",
                    st.format("%m-%d %H시"),
                    en.format("%m-%d %H시"),
                    o.per,
                    o.total,
                    picks.len(),
                    if picks.is_empty() {
                        " (비 온 지점 없음 — 칸을 건드리지 않는다)".to_string()
                    } else {
                        format!(
                            ": {}",
                            picks
                                .iter()
                                .map(|(v, s, n)| format!("{s}-{n} {v:.1}mm"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    }
                ));
                check = check_of(&picks, Ok(&pts), st, en, &mut log);
                Daw::Picks(picks)
            }
            Err(e) => {
                log.push(format!(
                    "[다우지점] 스방 265개소를 못 받아 기상청 AWS 로 대신한다({e})"
                ));
                log.push("📢 스방 265개소 다우지점(시간강우량)을 받지 못해 이번 [다우지점] 칸을 기상청 AWS 지점으로 넣었습니다.".into());
                Daw::Kma
            }
        }
    } else {
        Daw::Kma
    };

    if o.basis {
        let n = notice(&fail, format_changed);
        if !n.is_empty() {
            log.push(format!("📢 {n}"));
        }
    }
    Plan {
        rain,
        daw,
        log,
        check,
    }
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
        pts: Option<Vec<Point>>,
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
        fn points(&mut self, st: NaiveDateTime, en: NaiveDateTime) -> Result<Vec<Point>, String> {
            self.calls.push(("points", st, en));
            self.pts.clone().ok_or_else(|| "스방 안 닿음".into())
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
            pts: Some(pts()),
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
        let (st, en) = (at("202612030000"), at("202612040700"));
        assert_eq!(f.calls, vec![("report", st, en), ("points", st, en)]); // 강수량 · 다우지점이 같은 화면 한 번 · 평균은 안 부름 · 대조용 지점 목록
        // 화면 지점 중 기상청 지점(장치코드 3자리)만 대조한다
        let c = p.check.unwrap();
        assert_eq!((c.st, c.en, c.stns()), (st, en, vec![955]));
        // 지점 목록을 못 받으면 대조만 건너뛴다(칸은 그대로)
        let mut f = Fake {
            report: Some(screen()),
            ..Default::default()
        };
        let p = plan(&o(true, false, false), TM, None, &mut f);
        assert!(matches!(p.daw, Daw::Picks(ref v) if v.len() == 2));
        assert!(p.check.is_none());
        assert!(
            p.log.iter().any(|l| l.contains("대조를 못 했다")),
            "{:?}",
            p.log
        );
        assert!(popups(&p).is_empty());
    }

    fn pts() -> Vec<Point> {
        let p = |sg: &str, n: &str, code: &str, sum: f64| Point {
            sigun: sg.into(),
            name: n.into(),
            orig: n.into(),
            code: code.into(),
            kma: code.len() <= 3,
            sum,
            max: sum,
        };
        vec![
            p("함양군", "평정", "8100", 5.5),
            p("산청군", "지리산", "955", 4.5),
            p("함양군", "함양", "264", 3.0),
            p("산청군", "산청", "8200", 0.0),
        ]
    }

    /// 다우지점 스방 265개소 — 지점 목록에서 시군당 per · 모두 total, 기상청 지점은 대조. 못 받으면 기상청 AWS + 알림
    #[test]
    fn daw_265_from_points() {
        let mut f = Fake {
            pts: Some(pts()),
            ..Default::default()
        };
        let mut opt = o(false, false, true);
        opt.per = 1;
        let p = plan(&opt, TM, None, &mut f);
        assert_eq!(
            p.daw,
            Daw::Picks(vec![
                (5.5, "함양군".into(), "평정".into()),
                (4.5, "산청군".into(), "지리산".into())
            ])
        );
        assert_eq!(p.check.as_ref().map(|c| c.stns()), Some(vec![955]));
        assert!(popups(&p).is_empty(), "{:?}", p.log);
        assert_eq!(f.calls.len(), 1);
        // 시군당 2 · 모두 3 — 비 안 온 곳(0.0)은 넣지 않는다
        opt.per = 2;
        opt.total = 3;
        let p = plan(&opt, TM, None, &mut f);
        assert!(matches!(p.daw, Daw::Picks(ref v) if v.len() == 3 && v[2].2 == "함양"));
        assert_eq!(p.check.map(|c| c.stns()), Some(vec![955, 264]));
        // 못 받으면 기상청 AWS 로 대신하고 알린다
        let mut f = Fake::default();
        let p = plan(&o(false, false, true), TM, None, &mut f);
        assert_eq!(p.daw, Daw::Kma);
        assert!(p.check.is_none());
        assert!(
            popups(&p)[0].contains("기상청 AWS 지점으로 넣었습니다"),
            "{:?}",
            p.log
        );
    }

    /// 기상청 지점 대조 — 1mm 넘게 다르면 알림(팝업) · 같으면 로그만 · 기상청 값을 못 받은 곳은 따로 적는다
    #[test]
    fn check_lines_tell_differences() {
        let at2 = (at("202612030000"), at("202612040600"));
        let c = KmaCheck {
            st: at2.0,
            en: at2.1,
            items: rain265::kma_picks(
                &[
                    (4.5, "산청군".into(), "지리산".into()),
                    (3.0, "함양군".into(), "함양".into()),
                ],
                &pts(),
            ),
        };
        let (log, row) = check_lines(&c, &[(955, 3.0), (264, 3.4)].into());
        assert_eq!(row, "다른 곳 1 — 산청 지리산 4.5mm(기상청 AWS 3.0mm)");
        let pop: Vec<&String> = log.iter().filter(|l| l.starts_with("📢 ")).collect();
        assert_eq!(pop.len(), 1);
        assert!(
            pop[0].contains("기상청 지점인데 스방 값이 기상청과 다른 곳")
                && pop[0].contains("산청 지리산 4.5mm")
        );
        let (log, row) = check_lines(&c, &[(955, 4.0), (264, 3.0)].into());
        assert_eq!(row, "기상청 지점 2곳 같음");
        assert!(log.iter().all(|l| !l.starts_with("📢 ")));
        let (log, row) = check_lines(&c, &HashMap::new());
        assert_eq!(row, "기상청 값 못 받음");
        assert!(log[0].contains("견주지 못한 곳"), "{log:?}");
        let none = KmaCheck { items: vec![], ..c };
        assert_eq!(check_lines(&none, &HashMap::new()).1, "기상청 지점 없음");
    }

    /// 강수량 둘째 줄(5일간) — 첫 줄이 스방이면 그 기간도 스방 화면으로, 못 받으면 비우고 알린다(사용자 2026-12-14)
    #[test]
    fn 둘째_줄도_스방_화면() {
        let mut f = Fake {
            report: Some(screen()),
            ..Default::default()
        };
        let mut log = vec![];
        let g = more_rain(&o(true, false, false), TM, &[1, 5], &mut f, &mut log);
        assert_eq!(g, vec![Some(Given::Avg(screen().avg))]);
        assert_eq!(
            f.calls,
            vec![("report", at("202611290000"), at("202612040700"))]
        );
        let mut f = Fake::default();
        let mut log = vec![];
        let g = more_rain(&o(true, false, false), TM, &[1, 5], &mut f, &mut log);
        assert_eq!(g, vec![Some(Given::Blank)]);
        assert!(
            log.iter()
                .any(|l| l.starts_with("📢 ") && l.contains("5일간")),
            "{log:?}"
        );
        // 기상청 AWS 를 고른 때는 스방을 부르지 않는다
        let mut f = Fake::default();
        let g = more_rain(&o(false, false, false), TM, &[1, 5], &mut f, &mut log);
        assert_eq!(g, vec![None]);
        assert!(f.calls.is_empty());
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
