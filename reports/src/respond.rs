//! 대처상황 보고 — 강우·결빙 · 호우 · 대설 · 한파 … 하나로(사용자 2026-12-16). 서식은 `05_대처상황보고`(강우·결빙 견본).
//!
//! 자료(통보문 · 특보 · 현재기온 · 내일 최저 · 적설 · 강수 · 다우 · 그림)는 [`gather`] 로 한 번 모으고, 고른 것
//! (특보를 표/줄로 · 어느 특보 · 나머지는 '기타' · 표 줄 · 다우 · 결빙 · 종류 글)만 바뀌면 [`fill`] 로 채우기만 — PC 앱 실시간 창.

use crate::climate::{self as c, Boxes, Env, Status};
use crate::put::Pic;
use crate::table;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use jaenan_core::{Ctx, SIGUN, natural};
use jaenan_hwp::Run;
use std::collections::BTreeMap;
use std::path::Path;

pub const TEMPLATE: &str = "template/서버/기후재난/05_대처상황보고.template";

/// 서식 견본 글 — 종류에 맞게 바꿔 넣는다(서식을 고쳐 이 글이 없으면 그대로 둔다)
const EX_ORDER: &str = "12.14.~12.15. 강수·결빙";
const EX_PLAN: &str = "제설·결빙 대응 및 취약구간 순찰 등";
const EX_ACT: &str = "도로살얼음 대비 제설제 살포·순찰 148구간 384.3km";
const EX_LABEL: &str = "(기온·강수)";

/// 자료 모으기 인자
#[derive(Default, Clone)]
pub struct GatherArgs {
    /// 기간 시작 'YYYYMMDDHHmm'(강수량 누계 · 제목). 없으면 오늘 00시
    pub start: Option<String>,
    /// 시군 강수량 — 스방 평균강수량. None 이면 기상청 AWS 대표지점
    pub rain: Option<jaenan_core::rain::Given>,
    /// 다우 지역 [(mm, 시군, 지점)] — 스방 순위. 비면 기상청 AWS 상위
    pub daw: Vec<(f64, String, String)>,
    pub pics: Vec<String>,
    pub boxes: Boxes,
}

/// 모은 자료 — 옵션만 바뀌면 이것으로 다시 채운다
#[derive(Clone)]
pub struct Data {
    pub t: NaiveDateTime,
    pub start: NaiveDateTime,
    pub wx1: String,
    pub wx2: String,
    pub precip: String,
    pub st: Option<Status>,
    pub cur: Vec<Option<f64>>,
    /// 대신 채운 현재기온 칸 · 통보문을 못 받은 칸(빨간 글씨)
    pub red: Vec<(String, String)>,
    /// 못 받은 그림 칸(작은 빨간 글)
    pub lost_pics: Vec<(String, Vec<Run>)>,
    pub used: Option<String>,
    pub d1: NaiveDate,
    pub mins: Vec<Option<f64>>,
    /// 단기예보를 받았나 — 못 받았으면 빈 칸은 '미확인'
    pub mins_ok: bool,
    pub snow: Vec<Option<f64>>,
    /// 신적설을 받았나 — 못 받았으면 빈 칸이 '-'(눈 없음) 가 아니라 '미확인'
    pub snow_ok: bool,
    pub rain: Vec<Option<f64>>,
    pub daw: Vec<(f64, String, String)>,
    /// 다우 지역을 뽑을 강수 표를 못 받았다 — 비가 없는 것과 다르다
    pub daw_lost: bool,
    pub pics: Vec<Pic>,
    pub basis: Vec<crate::Basis>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AlertMode {
    /// 표(특보 · 수준 · 발효일시 · 해당지역)
    Table,
    /// 한 줄 '(특보현황) 호우주의보(…)'
    #[default]
    Line,
    /// 넣지 않음
    None,
}

/// 고른 것 — 실시간 창 왼쪽
#[derive(Clone, Debug)]
pub struct Show {
    pub title: Option<String>,
    /// 종류 글 — 제목 · (대응시달) 줄(예: '강우·결빙', '호우')
    pub kind: String,
    /// 향후계획 글(비면 서식 그대로)
    pub plan: String,
    /// (조치사항) 글(비면 서식 그대로)
    pub act: String,
    pub alert: AlertMode,
    /// 넣을 특보 이름('호우주의보') — None 이면 모두
    pub pick: Option<Vec<String>>,
    /// 고르지 않은 특보를 '기타' 로 붙이기(끄면 뺀다)
    pub others: bool,
    /// 표 줄 — 현재기온 · 내일 최저 · 적설량 · 강수량
    pub rows: [bool; 4],
    pub daw: bool,
    pub icing: bool,
    /// 기간 끝 날(제목 · 대응시달). None 이면 기준 날
    pub end: Option<NaiveDate>,
}

impl Default for Show {
    fn default() -> Self {
        Self {
            title: None,
            kind: "강우·결빙".into(),
            plan: String::new(),
            act: String::new(),
            alert: AlertMode::Line,
            pick: None,
            others: true,
            rows: [true; 4],
            daw: true,
            icing: true,
            end: None,
        }
    }
}

/// 특보 한 줄(실시간 창 왼쪽 목록 · 표 줄)
#[derive(Clone, Debug, PartialEq)]
pub struct AlertRow {
    /// '호우주의보'
    pub name: String,
    pub wrn: String,
    pub lvl: String,
    pub ef: Option<NaiveDateTime>,
    /// 발효 예정(기준 시각 뒤)
    pub pending: bool,
    pub regions: String,
    pub sigun: usize,
}

/// 경남 특보 — 특보 차례(natural::ORDER) · 경보 먼저
pub fn alert_rows(st: &Option<Status>, t: NaiveDateTime) -> Vec<AlertRow> {
    let Some(st) = st else { return vec![] };
    let mut v: Vec<AlertRow> = st
        .iter()
        .map(|((wrn, lvl), (ef, names))| AlertRow {
            name: format!("{wrn}{lvl}"),
            wrn: wrn.clone(),
            lvl: lvl.clone(),
            ef: *ef,
            pending: ef.is_some_and(|e| e > t),
            regions: natural::runs_plain(&natural::region_runs(names, ", ")),
            sigun: c::sigun_count(names),
        })
        .collect();
    v.sort_by_key(|r| {
        (
            natural::ORDER
                .iter()
                .position(|o| *o == r.wrn)
                .unwrap_or(99),
            r.lvl != "경보",
        )
    });
    v
}

fn line_of(r: &AlertRow) -> String {
    match r.ef {
        Some(e) if r.pending => format!(
            "{} {} 발효 예정({})",
            r.name,
            natural::short_time(e),
            r.regions
        ),
        _ => format!("{}({})", r.name, r.regions),
    }
}

/// 자료 모으기 — 통보문 · 특보 · 현재기온 · 내일 최저 · 적설 · 강수(스방 평균) · 다우 · 그림
pub fn gather(ctx: &mut Ctx, env: &Env, a: &GatherArgs) -> Data {
    let t = c::base_time(ctx);
    let start = a
        .start
        .as_deref()
        .and_then(|s| NaiveDateTime::parse_from_str(&format!("{s:0<12}"), "%Y%m%d%H%M").ok())
        .unwrap_or_else(|| t.date().and_hms_opt(0, 0, 0).unwrap_or(t));
    // 기상상황 — 통보문(일일 · 기상상황보고와 같은 규칙: 부산 · 울산 빼기 · 경남 줄여 쓰기)
    let (mut sum, mut fc, mut pr, _) = crate::kakao::situation(ctx).unwrap_or_default();
    let lost = sum.is_empty() && fc.is_empty();
    crate::kakao::wx_tidy(&mut sum, &mut fc, &mut pr, None);
    let days: Vec<String> = fc
        .split('○')
        .map(|x| x.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|x| !x.is_empty())
        .collect();
    let st = c::alert_status(ctx, t);
    let (fcst, issue) = c::forecast_temps(ctx);
    let (now_t, used) = c::current_temps(ctx);
    let mut red = c::take_red();
    let (mut wx1, mut precip) = (
        days.first().cloned().unwrap_or_else(|| sum.clone()),
        c::icing_precip(&pr),
    );
    if lost {
        jaenan_core::notice::note_lost();
        wx1 = jaenan_core::notice::LOST.into();
        precip = jaenan_core::notice::LOST_PRECIP.into();
        red.push(("기상1".into(), wx1.clone()));
        red.push(("예상".into(), precip.clone()));
    }
    let cur: Vec<Option<f64>> = SIGUN
        .iter()
        .map(|s| now_t.iter().find(|x| x.0 == *s).map(|x| x.1))
        .collect();
    if now_t.is_empty() {
        c::note_temps_lost();
    }
    let d1 = t.date() + Duration::days(1);
    let mins: Vec<Option<f64>> = SIGUN
        .iter()
        .map(|s| fcst.get(&(d1, "min")).and_then(|m| m.get(s).copied()))
        .collect();
    let sn = c::new_snow(ctx, &env.root, t, c::SNOW_24H);
    let snow_ok = sn.is_some();
    if !snow_ok {
        c::note_snow_lost();
    }
    let sn = sn.unwrap_or_default();
    let snow: Vec<Option<f64>> = SIGUN.iter().map(|s| sn.get(*s).map(|x| x.0)).collect();
    let rain = c::sigun_rain(ctx, start, t, a.rain.as_ref()); // 일일상황보고와 같은 셈
    rain.note();
    let rain = rain.nums();
    let daw = if a.daw.is_empty() {
        crate::daily_daw_kma(ctx, &env.root, 1, 3)
    } else {
        Some(a.daw.clone())
    };
    let mut lost_pics = vec![];
    let pics = c::slots(
        ctx,
        t,
        &a.pics,
        ["alert", "radar", "sat"],
        &a.boxes,
        &mut lost_pics,
    );
    let basis = vec![c::temp_basis(&used), c::fc_basis(issue)];
    Data {
        t,
        start,
        wx1,
        wx2: days.get(1).cloned().unwrap_or_default(),
        precip,
        st,
        cur,
        red,
        lost_pics,
        used,
        d1,
        mins,
        mins_ok: issue.is_some(),
        snow,
        snow_ok,
        rain,
        daw_lost: daw.is_none(),
        daw: daw.unwrap_or_default(),
        pics,
        basis,
    }
}

/// '12.15.~12.16.' · 하루면 '12.16.'
fn period(a: NaiveDate, b: NaiveDate) -> String {
    let one = |d: NaiveDate| format!("{}.{}.", d.month(), d.day());
    if a >= b {
        one(b)
    } else {
        format!("{}~{}", one(a), one(b))
    }
}

/// 기본 제목 — '12.15(화)~16(수) 호우 대처 상황 보고'
pub fn title(d: &Data, s: &Show) -> String {
    let end = s.end.unwrap_or(d.t.date());
    format!(
        "{} {} 대처 상황 보고",
        c::icing_days(d.start.date(), end),
        s.kind.trim()
    )
}

fn range(vs: &[f64], dec: usize) -> Option<(f64, f64, String)> {
    if vs.is_empty() {
        return None;
    }
    let lo = vs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = vs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some((lo, hi, format!("{lo:.dec$}~{hi:.dec$}℃")))
}

/// 채우기 — 모은 자료 + 고른 것 → hwpx
pub fn fill(env: &Env, d: &Data, s: &Show, out: &Path) -> Result<(), String> {
    let _ = c::take_red(); // 같은 일꾼 스레드에 남은 지난 작업 것 — 이 보고서의 빨간 칸은 d.red
    let t = d.t;
    let mut g: BTreeMap<String, String> = BTreeMap::new();
    g.insert(
        "제목".into(),
        s.title
            .clone()
            .filter(|x| !x.trim().is_empty())
            .unwrap_or_else(|| title(d, s)),
    );
    g.insert("기준".into(), c::basis_text(t));
    g.insert("기상1".into(), d.wx1.clone());
    g.insert("기상2".into(), d.wx2.clone());
    g.insert("예상".into(), d.precip.clone());
    // 특보 — 고른 것 · 나머지(기타)
    let all = alert_rows(&d.st, t);
    let picked = |r: &AlertRow| s.pick.as_ref().is_none_or(|p| p.contains(&r.name));
    let mine: Vec<&AlertRow> = all.iter().filter(|r| picked(r)).collect();
    let rest: Vec<&AlertRow> = all.iter().filter(|r| !picked(r)).collect();
    let rest_line = (s.others && !rest.is_empty()).then(|| {
        rest.iter()
            .map(|r| line_of(r))
            .collect::<Vec<_>>()
            .join(", ")
    });
    let table_on = s.alert == AlertMode::Table && !mine.is_empty() && d.st.is_some();
    let line = if d.st.is_none() {
        crate::WRN_FAIL.to_string()
    } else if all.is_empty() {
        "발효 중인 특보 없음".to_string()
    } else {
        let mut v: Vec<String> = mine.iter().map(|r| line_of(r)).collect();
        if let Some(x) = &rest_line {
            v.push(format!("기타 {x}"));
        }
        if v.is_empty() {
            "해당 특보 없음".into()
        } else {
            v.join(", ")
        }
    };
    g.insert(
        "특보".into(),
        if table_on {
            "(특보현황)".into()
        } else {
            format!("(특보현황) {line}")
        },
    );
    let grid = table_on.then(|| {
        let mut grid = vec![vec![
            "특보".to_string(),
            "수준".into(),
            "발효일시".into(),
            format!("해당지역({})", mine.iter().map(|r| r.sigun).sum::<usize>()),
        ]];
        for r in &mine {
            grid.push(vec![
                r.wrn.clone(),
                r.lvl.clone(),
                r.ef.map(|e| {
                    format!(
                        "{} {}{}",
                        c::day_text(e.date()),
                        e.format("%H:%M"),
                        if r.pending { " 예정" } else { "" }
                    )
                })
                .unwrap_or_else(|| "-".into()),
                r.regions.clone(),
            ]);
        }
        let mut merges = vec![];
        if let Some(x) = &rest_line {
            let n = grid.len() as u16;
            grid.push(vec!["기타".into(), x.clone(), String::new(), String::new()]);
            merges.push((n, 1, n, 3));
        }
        table::Grid {
            grid,
            widths: vec![12.0, 10.0, 22.0, 56.0],
            header_rows: 1,
            merges,
            pt: Some(10.0),
            ..Default::default()
        }
    });
    // 표 — 현재기온 · 내일 최저 · 적설량 · 강수량
    for (i, v) in d.cur.iter().enumerate() {
        g.insert(
            format!("현재{}", i + 1),
            v.map(|x| format!("{x:.1}")).unwrap_or_else(|| "-".into()),
        );
    }
    g.insert("날1".into(), format!("{}일", d.d1.day()));
    for (i, v) in d.mins.iter().enumerate() {
        g.insert(
            format!("가{}", i + 1),
            v.map(|x| format!("{x:.0}")).unwrap_or_else(|| "-".into()),
        );
    }
    for (i, v) in d.snow.iter().enumerate() {
        g.insert(
            format!("적설{}", i + 1),
            v.map(|x| format!("{x:.1}")).unwrap_or_else(|| "-".into()),
        );
    }
    for (i, v) in d.rain.iter().enumerate() {
        g.insert(
            format!("강수{}", i + 1),
            v.map(|x| format!("{x:.1}")).unwrap_or_else(|| "-".into()),
        );
    }
    let tv: Vec<f64> = d.cur.iter().flatten().copied().collect();
    let rv: Vec<f64> = d.rain.iter().flatten().copied().collect();
    let tr = range(&tv, 1);
    let mut parts = vec![];
    if s.rows[0] {
        parts.push(match &tr {
            Some(x) => format!("현재기온 {}", x.2),
            None => "현재기온 받지 못함".into(),
        });
    }
    if s.rows[3] {
        parts.push(if rv.is_empty() {
            "평균강우 받지 못함".into()
        } else {
            let part = if rv.len() < SIGUN.len() {
                format!("({}곳 중 {}곳 기준)", SIGUN.len(), rv.len())
            } else {
                String::new()
            };
            format!(
                "평균강우 {:.1}mm{part}",
                rv.iter().sum::<f64>() / rv.len() as f64
            )
        });
    }
    let temp_at = |hh: &str| {
        format!(
            "{}.{}.({}){hh}{}",
            t.month(),
            t.day(),
            c::wd(t.date()),
            if s.rows[0] || s.rows[1] { " / ℃" } else { "" }
        )
    };
    let hh = d.used.as_deref().and_then(|u| u.get(8..10));
    g.insert(
        "기온기준".into(),
        match (hh, tr.is_some()) {
            (Some(h), true) => temp_at(&format!(" {h}시 기준")),
            // 못 받은 기온에 보고 시각을 적으면 받은 값처럼 읽힌다(못 받았다는 말은 바로 앞에 있다). 기온 줄이 없는 표면 강수의 시각이다
            (_, false) if s.rows[0] => temp_at(""),
            _ => temp_at(&format!(" {:02}시 기준", chrono::Timelike::hour(&t))),
        },
    );
    // 다우 지역 — 상위 셋, 지점 이름은 윗첨자('산청^삼장^ 9.0mm')
    let mut rich: Vec<(String, Vec<Run>)> = d
        .red
        .iter()
        .map(|(f, x)| {
            (
                f.clone(),
                vec![Run {
                    text: x.clone(),
                    color: Some("#ff0000".into()),
                    ..Default::default()
                }],
            )
        })
        .collect();
    rich.extend(d.lost_pics.iter().cloned());
    if d.st.is_none() {
        rich.push(("특보".into(), table::red(&g["특보"])));
    }
    rich.push((
        "기온강수".into(),
        parts
            .iter()
            .enumerate()
            .map(|(i, x)| Run {
                text: format!("{}{x}", if i > 0 { "  " } else { "" }),
                color: x.contains("받지 못함").then(|| "#ff0000".into()),
                ..Default::default()
            })
            .collect(),
    ));
    match &tr {
        None => rich.push((
            "결빙".into(),
            table::red("※ 현재기온을 받지 못함 — 직접 확인"),
        )),
        Some((lo, _, txt)) => {
            g.insert(
                "결빙".into(),
                format!("※ 현재기온 {txt}로 도로결빙 위험은 {}", c::icing_risk(*lo)),
            );
        }
    }
    // 못 받은 칸 — '-'(눈 · 비 없음, 아직 발표 전)와 다르게 작은 빨간 '미확인'
    if tr.is_none() {
        c::unknown_cells("현재", &d.cur, &mut rich);
    }
    if !d.mins_ok {
        c::unknown_cells("가", &d.mins, &mut rich);
    }
    if !d.snow_ok {
        c::unknown_cells("적설", &d.snow, &mut rich);
    }
    c::unknown_cells("강수", &d.rain, &mut rich);
    if d.daw.is_empty() && d.daw_lost {
        rich.push((
            "다우".into(),
            table::red(format!("※ 다우 지역 : {}", c::LOST_RAIN)),
        ));
    } else if d.daw.is_empty() {
        g.insert("다우".into(), "※ 다우 지역 : -".into());
    } else {
        let mut runs = vec![Run {
            text: "※ 다우 지역 : ".into(),
            ..Default::default()
        }];
        for (i, (mm, sg, stn)) in d.daw.iter().take(3).enumerate() {
            if i > 0 {
                runs.push(Run {
                    text: ", ".into(),
                    ..Default::default()
                });
            }
            let sg = sg.trim_end_matches(['시', '군']);
            runs.push(Run {
                text: sg.to_string(),
                ..Default::default()
            });
            runs.push(Run {
                text: stn.trim_start_matches(sg).to_string(),
                superscript: true,
                ..Default::default()
            });
            runs.push(Run {
                text: format!(" {mm:.1}mm"),
                ..Default::default()
            });
        }
        rich.push(("다우".into(), runs));
    }
    let any_row = s.rows.iter().any(|x| *x);
    let mut drops = vec![];
    if s.alert == AlertMode::None {
        drops.push(("특보".to_string(), 0, false));
    }
    if !s.daw {
        drops.push(("다우".into(), 0, false));
    }
    if !s.icing {
        drops.push(("결빙".into(), 0, false));
    }
    if !s.rows[0] && !s.rows[3] {
        drops.push(("기온강수".into(), 0, false));
    }
    let label = match (s.rows[0] || s.rows[1], s.rows[2] || s.rows[3]) {
        (true, true) => "(기온·강수)",
        (true, false) => "(기온)",
        _ => "(강수)",
    };
    let (start, end) = (d.start.date(), s.end.unwrap_or(t.date()));
    let order = format!("{} {}", period(start, end), s.kind.trim());
    let rows = s.rows;
    let (plan, act) = (s.plan.trim().to_string(), s.act.trim().to_string());
    c::fill_with(
        env,
        TEMPLATE,
        g,
        d.pics.clone(),
        rich,
        drops,
        move |doc, _| {
            // 표 줄 빼기 — 아래 줄부터(위 줄 번호가 그대로). 다 빼면 표째
            if let Some(tb) = doc
                .tables()
                .into_iter()
                .find(|x| doc.cell_text(x, 0, 0).replace(' ', "") == "구분")
            {
                if !any_row {
                    let _ = doc.delete_table(&tb);
                } else {
                    for (i, on) in rows.iter().enumerate().rev() {
                        if !on {
                            let _ = doc.delete_row(&tb, i as u16 + 1);
                        }
                    }
                }
            }
            let _ = doc.replace_all(EX_ORDER, &order);
            if label != EX_LABEL {
                let _ = doc.replace_all(EX_LABEL, label);
            }
            if !plan.is_empty() {
                let _ = doc.replace_all(EX_PLAN, &plan);
            }
            if !act.is_empty() {
                let _ = doc.replace_all(EX_ACT, &act);
            }
            if let Some(gr) = &grid {
                let _ = table::make(doc, "특보", gr);
            }
        },
        out,
    )
}
