//! 호우 대처상황 보고(풍수해보고) · 상황판단회의 — 서버판 `server/jobs.풍수해보고` · `상황판단회의` + `plugins/_natural_report`
//! (기간정하기 · 자료모으기 · 글값들 · 특보이력_발표 · 이력묶기 · 현재특보글 · 기상청순간최대풍속 · 풍속칸값) · `server/river`(하천 수위).
//!
//! 차례(rhwp_pictures.mjs 와 같다): 그림 → 조각 글자 → 문단 목록 → 문단 지우기 → 표(누름틀 자리에 새로) → 글자 칸 → 예시 글 바꾸기.
//! shortcut: 특보 이력은 기상청 '특보자료'(wrn_met_data) 길만 — 두 번 다 못 받으면 현황 훑기 대신 '받지 못함'으로 적는다.
//! 강우 · 풍속은 기상청 AWS 가 기본. 상황판단회의는 이 PC(행망)에서 만들 때 스방 [강우/강풍] 기간누적 · 강풍 목록을 고를 수 있다(MeetingArgs.rain_bangjae · wind_bangjae, 서버판은 늘 기상청).
//! shortcut: 옛 서식의 3시간 예상강우 16칸([예상강우N] · [예상범례])은 없다 — 지금 서식은 [분포도] 한 칸.

use crate::climate::{self, Env, ViewArgs};
use crate::put::{self, Pic, PicFit};
use crate::table::{self, Grid};
use chrono::{Datelike, Duration, NaiveDateTime, Timelike};
use jaenan_core::natural::{self, Row};
use jaenan_core::steps::step;
use jaenan_core::{Ctx, SIGUN, alerts, kma, rtable};
use jaenan_hwp::{Doc, ParaRun, Run};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

const WD: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];
const BLANK: &str = " ";
const WIND_STN: [u32; 18] = [
    155, 192, 162, 917, 253, 288, 294, 257, 263, 920, 919, 918, 295, 932, 289, 264, 284, 285,
];
/// 풍수해보고 서식에 박힌 예시 글(담당자가 채우는 칸) → '(작성)'
const EXAMPLES: [(&str, &str); 4] = [
    ("6건(배수불량), 2건(주택누수)", "(작성)"),
    (
        "초기대응10.18. 22\u{3a}40 ~ 10.19. 02\u{3a}00 → 상시대비10.19. 02\u{3a}00",
        "(작성)",
    ),
    (
        "상황관리 및 대응철저(공문 2회, PS\u{2d}LTE\u{2007}5회,\u{2007}유선,\u{2007}오픈채팅방\u{2007}등) 시달, 재난문자3회 등",
        "(작성)",
    ),
    (
        "상황판단\u{ff65}대책회의(1회) 공문발송(2회) , 전광판(10개소), 재난문자(1회), 펌프장 가동점검(10개소), 야영장 점검(34개소), 해안저지대(1회) 등",
        "(작성)",
    ),
];

fn wd(t: NaiveDateTime) -> &'static str {
    WD[t.weekday().num_days_from_monday() as usize]
}
fn order_idx(w: &str) -> usize {
    natural::ORDER.iter().position(|o| *o == w).unwrap_or(99)
}
fn now_min(ctx: &Ctx, t: NaiveDateTime) -> NaiveDateTime {
    t.min(ctx.now)
}

/// (시작, 끝) — 끝 = 기간 끝(없으면 기준 일시), 시작이 없으면 전일 00시(기간정하기)
pub fn period(
    ctx: &Ctx,
    start: Option<NaiveDateTime>,
    end: Option<NaiveDateTime>,
) -> Result<(NaiveDateTime, NaiveDateTime), String> {
    let end = end.unwrap_or_else(|| climate::base_time(ctx));
    let start = start.unwrap_or_else(|| {
        (end - Duration::days(1))
            .date()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    });
    if start >= end {
        return Err(format!(
            "기간이 거꾸로입니다: {} ~ {}",
            natural::short_time(start),
            natural::short_time(end)
        ));
    }
    Ok((start, end.with_second(0).unwrap()))
}

/// 상황판단회의 제목 — '「11. 26.~27. 호우·강풍 대비」'
pub fn meeting_title(start: NaiveDateTime, end: NaiveDateTime, kinds: &[String]) -> String {
    let day = format!("{}. {}.", start.month(), start.day())
        + &if end.date() != start.date() && end.month() == start.month() {
            format!("~{}.", end.day())
        } else if end.date() != start.date() {
            format!("~{}. {}.", end.month(), end.day())
        } else {
            String::new()
        };
    format!("「{day} {} 대비」", kinds.join("·"))
}

/// '10.18~19일 호우 대처상황보고(최종)'. 달이 바뀌면 '10.31~11.1일'
pub fn title_text(a: NaiveDateTime, b: NaiveDateTime, kind: &str, tail: &str) -> String {
    let d = if (a.year(), a.month()) == (b.year(), b.month()) {
        format!(
            "{}.{}{}",
            a.month(),
            a.day(),
            if b.day() != a.day() {
                format!("~{}", b.day())
            } else {
                String::new()
            }
        )
    } else {
        format!("{}.{}~{}.{}", a.month(), a.day(), b.month(), b.day())
    };
    format!("{d}일 {kind} 대처상황보고{tail}")
}
/// '2026. 10. 19.(월) 02:00'
pub fn basis_text(t: NaiveDateTime) -> String {
    format!(
        "{}. {}. {}.({}) {}",
        t.year(),
        t.month(),
        t.day(),
        wd(t),
        t.format("%H:%M")
    )
}

// ── 특보 이력 ──────────────────────────────────────────────────────────────

/// 구역 하나의 한 차례 발효
#[derive(Clone, Debug)]
pub struct Hist {
    pub wrn: String,
    pub lvl: String,
    pub reg_id: String,
    pub name: String,
    pub tm_fc: String,
    pub tm_ef: String,
    /// 해제(None = 끝까지)
    pub off: Option<NaiveDateTime>,
    /// 다른 수준으로 바뀐 것(주의보 → 경보)
    pub change: String,
}

pub struct History {
    pub lines: Vec<Hist>,
    /// 끝 시각 경남 발효 현황(조회 실패 None)
    pub now: Option<Vec<Row>>,
    /// -1 = 이력을 못 받음
    pub fail: i32,
}

/// 같은 시각에 함께 발표 · 해제된 구역을 한 줄로
#[derive(Clone, Debug)]
pub struct Group {
    pub wrn: String,
    pub lvl: String,
    pub fc: Option<NaiveDateTime>,
    pub ef: Option<NaiveDateTime>,
    pub off: Option<NaiveDateTime>,
    pub change: String,
    pub regions: Vec<String>,
}

const WRN_CODE: [(&str, &str); 13] = [
    ("W", "강풍"),
    ("R", "호우"),
    ("C", "한파"),
    ("D", "건조"),
    ("O", "해일"),
    ("N", "지진해일"),
    ("V", "풍랑"),
    ("T", "태풍"),
    ("S", "대설"),
    ("Y", "황사"),
    ("H", "폭염"),
    ("F", "안개"),
    ("K", "열대야"),
];
const LVL_CODE: [(&str, &str); 3] = [("2", "주의보"), ("3", "경보"), ("4", "중대경보")];

/// 특보구역 코드 → (상위 구역명, 구역명) — wrn_reg, t 에 유효한 것만
fn region_table(ctx: &mut Ctx, t: NaiveDateTime) -> Option<HashMap<String, (String, String)>> {
    let txt = kma::get_text(
        ctx.fetch,
        &format!(
            "{}/typ01/url/wrn_reg.php?tmfc=0&help=0&authKey=",
            natural::API
        ),
    )?;
    let key = t.format("%Y%m%d%H%M").to_string();
    let rows: Vec<Vec<&str>> = txt
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .filter(|v| v.len() >= 7 && v[1] <= key.as_str() && key.as_str() <= v[2])
        .collect();
    let names: HashMap<&str, &str> = rows.iter().map(|v| (v[0], v[6])).collect();
    let out: HashMap<String, (String, String)> = rows
        .iter()
        .map(|v| {
            (
                v[0].to_string(),
                (names.get(v[4]).unwrap_or(&"").to_string(), v[6].to_string()),
            )
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

/// 시작 현황 + 기간 동안 발표 · 변경 · 해제 명령(특보이력_발표)
#[allow(clippy::type_complexity)]
fn history_cmds(
    ctx: &mut Ctx,
    start: NaiveDateTime,
    end: NaiveDateTime,
    kinds: &[String],
) -> Option<History> {
    let endv = end.min(ctx.now);
    let regs = region_table(ctx, endv)?;
    let first = natural::status(ctx, &start.format("%Y%m%d%H%M").to_string())?;
    let url = format!(
        "{}/typ01/url/wrn_met_data.php?reg=0&wrn=A&tmfc1={}&tmfc2={}&disp=0&help=0&authKey=",
        natural::API,
        start.format("%Y%m%d%H%M"),
        endv.format("%Y%m%d%H%M")
    );
    let txt = kma::get_text(ctx.fetch, &url)?;
    let mut cmds: Vec<(
        String,
        String,
        String,
        String,
        String,
        String,
        String,
        String,
    )> = vec![];
    for l in txt.lines() {
        let v: Vec<&str> = l.trim_end_matches('=').split(',').map(str::trim).collect();
        if l.starts_with('#')
            || v.len() < 8
            || v[0].is_empty()
            || !v[0].chars().all(|c| c.is_ascii_digit())
        {
            continue;
        }
        let (Some(w), Some(lv)) = (
            WRN_CODE.iter().find(|x| x.0 == v[5]).map(|x| x.1),
            LVL_CODE.iter().find(|x| x.0 == v[6]).map(|x| x.1),
        ) else {
            continue;
        };
        let (up, nm) = regs.get(v[4]).cloned().unwrap_or_default();
        if !kinds.iter().any(|k| k == w) || nm.is_empty() || !alerts::is_gn(&up, &nm) {
            continue;
        }
        cmds.push((
            v[1].into(),
            v[2].into(),
            v[0].into(),
            v[4].into(),
            w.into(),
            lv.into(),
            v[7].into(),
            natural::detail_name(&up, &nm),
        ));
    }
    cmds.sort();
    type Key = (String, String, String);
    let mut live: Vec<(Key, Hist)> = vec![];
    let mut lines = vec![];
    for r in &first {
        if kinds.contains(&r.wrn) {
            let k = (r.wrn.clone(), r.lvl.clone(), r.reg_id.clone());
            if !live.iter().any(|x| x.0 == k) {
                live.push((
                    k,
                    Hist {
                        wrn: r.wrn.clone(),
                        lvl: r.lvl.clone(),
                        reg_id: r.reg_id.clone(),
                        name: r.name.clone(),
                        tm_fc: r.tm_fc.clone(),
                        tm_ef: r.tm_ef.clone(),
                        off: None,
                        change: String::new(),
                    },
                ));
            }
        }
    }
    let close =
        |live: &mut Vec<(Key, Hist)>, lines: &mut Vec<Hist>, k: &Key, when: &str, change: &str| {
            if let Some(i) = live.iter().position(|x| &x.0 == k) {
                let (_, mut h) = live.remove(i);
                h.off = natural::parse_time(when);
                h.change = change.to_string();
                lines.push(h);
            }
        };
    for (tm_ef, _, tm_fc, reg_id, wrn, lvl, cmd, name) in &cmds {
        let k = (wrn.clone(), lvl.clone(), reg_id.clone());
        let others: Vec<Key> = live
            .iter()
            .map(|x| x.0.clone())
            .filter(|x| &x.0 == wrn && &x.2 == reg_id && &x.1 != lvl)
            .collect();
        if ["3", "4", "7"].contains(&cmd.as_str()) {
            close(&mut live, &mut lines, &k, tm_ef, "");
            continue;
        }
        if ["1", "2", "6"].contains(&cmd.as_str()) {
            for o in &others {
                close(&mut live, &mut lines, o, tm_ef, lvl);
            }
        }
        if !live.iter().any(|x| x.0 == k) && ["1", "2", "5", "6"].contains(&cmd.as_str()) {
            live.push((
                k,
                Hist {
                    wrn: wrn.clone(),
                    lvl: lvl.clone(),
                    reg_id: reg_id.clone(),
                    name: name.clone(),
                    tm_fc: tm_fc.clone(),
                    tm_ef: tm_ef.clone(),
                    off: None,
                    change: String::new(),
                },
            ));
        }
    }
    lines.extend(live.into_iter().map(|x| x.1));
    let now = natural::status(ctx, &endv.format("%Y%m%d%H%M").to_string());
    Some(History {
        lines,
        now,
        fail: 0,
    })
}

/// 기간 동안 발표 · 발효 · 해제된 특보(특보이력) — 특보자료로 두 번까지
pub fn history(
    ctx: &mut Ctx,
    start: NaiveDateTime,
    end: NaiveDateTime,
    kinds: &[String],
) -> History {
    for _ in 0..2 {
        if let Some(h) = history_cmds(ctx, start, end, kinds) {
            return h;
        }
    }
    jaenan_core::temps::push_note(
        "특보 이력을 받지 못함 — 특보 발표 · 발효 · 해제를 날씨누리에서 직접 확인해 주세요".into(),
    );
    History {
        lines: vec![],
        now: None,
        fail: -1,
    }
}

/// 이력묶기 — 특보 · 수준(주의보 먼저) · 발표 · 발효 순
pub fn group_history(lines: &[Hist]) -> Vec<Group> {
    let mut g: Vec<Group> = vec![];
    for h in lines {
        let (fc, ef) = (natural::parse_time(&h.tm_fc), natural::parse_time(&h.tm_ef));
        match g.iter_mut().find(|x| {
            x.wrn == h.wrn
                && x.lvl == h.lvl
                && x.fc == fc
                && x.ef == ef
                && x.off == h.off
                && x.change == h.change
        }) {
            Some(x) => x.regions.push(h.name.clone()),
            None => g.push(Group {
                wrn: h.wrn.clone(),
                lvl: h.lvl.clone(),
                fc,
                ef,
                off: h.off,
                change: h.change.clone(),
                regions: vec![h.name.clone()],
            }),
        }
    }
    g.sort_by_key(|x| {
        (
            order_idx(&x.wrn),
            x.lvl != "주의보",
            x.fc.unwrap_or(NaiveDateTime::MIN),
            x.ef.unwrap_or(NaiveDateTime::MIN),
        )
    });
    g
}

/// 끝 시각 '(기상특보)' 자리 — '호우특보 없음' / '호우주의보(사천, 고성)' / 조회 실패(현재특보글)
#[allow(clippy::type_complexity)]
pub fn now_alert_text(now: &Option<Vec<Row>>, kinds: &[String], end: NaiveDateTime) -> String {
    let Some(rows) = now else {
        return crate::WRN_FAIL.into();
    };
    let mut g: Vec<((String, String, bool, Option<NaiveDateTime>), Vec<String>)> = vec![];
    for r in rows.iter().filter(|r| kinds.contains(&r.wrn)) {
        let ef = natural::parse_time(&r.tm_ef);
        let soon = ef.is_some_and(|e| e > end);
        let k = (
            r.wrn.clone(),
            r.lvl.clone(),
            soon,
            if soon { ef } else { None },
        );
        match g.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.1.push(r.name.clone()),
            None => g.push((k, vec![r.name.clone()])),
        }
    }
    if g.is_empty() {
        let mut other: Vec<String> = rows
            .iter()
            .filter(|r| !kinds.contains(&r.wrn))
            .map(|r| format!("{}{}", r.wrn, r.lvl))
            .collect();
        other.sort();
        other.dedup();
        other.sort_by_key(|x| order_idx(&x.chars().take(2).collect::<String>()));
        return format!("{}특보 없음", kinds.join("·"))
            + &if other.is_empty() {
                String::new()
            } else {
                format!(" · 그 밖에 {} 발효 중", other.join(", "))
            };
    }
    g.sort_by_key(|x| (order_idx(&x.0.0), x.0.2));
    g.iter()
        .map(|((w, l, soon, ef), names)| {
            let reg = natural::runs_plain(&natural::region_runs(names, ", "));
            if *soon {
                format!(
                    "{w}{l} {} 발효 예정({reg})",
                    natural::short_time(ef.unwrap())
                )
            } else {
                format!("{w}{l}({reg})")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 특보 이력을 통째로 못 받은 칸
const HIST_FAIL: &str = "특보 이력을 받지 못함 — 직접 확인";

fn fail_text(h: &History) -> String {
    match h.fail {
        // 통째로 못 받았으면(-1) 이 줄은 '특보 조회 실패', 이력 칸에도 적혀 있다 — 같은 말을 거듭하지 않는다
        n if n > 0 => {
            format!(" ※ 특보 조회 {n}번 실패 — 빠진 발표·해제가 있을 수 있어 기상청에서 직접 확인")
        }
        _ => String::new(),
    }
}

/// 특보 이력 표 — 특보 | 수준 | 발표 | 발효 | 해제 | 해당 지역 | 비상단계(server/jobs._이력표)
pub fn history_grid(g: &[Group], stage: &str) -> Grid {
    let mut grid = vec![
        [
            "특보",
            "수준",
            "발표시각",
            "발효시각",
            "해제시각",
            "해당 지역",
            "비상단계",
        ]
        .map(String::from)
        .to_vec(),
    ];
    let mut sups = vec![];
    let mut prev: (Option<&str>, Option<&str>) = (None, None);
    let st = |t: Option<NaiveDateTime>| t.map(natural::short_time).unwrap_or_else(|| "-".into());
    for (i, h) in g.iter().enumerate() {
        let i = i + 1;
        let mut off = h
            .off
            .map(natural::short_time)
            .unwrap_or_else(|| "발효 중".into());
        if h.off.is_some() && !h.change.is_empty() {
            off += &format!("({})", h.change);
        }
        let (mut txt, mut at) = (String::new(), 0);
        for (t, sup) in natural::region_runs(&h.regions, ", ") {
            let n = t.chars().count();
            if sup {
                sups.push((i, 5, at, at + n));
            }
            txt += &t;
            at += n;
        }
        grid.push(vec![
            if prev.0 != Some(h.wrn.as_str()) {
                h.wrn.clone()
            } else {
                String::new()
            },
            if prev != (Some(h.wrn.as_str()), Some(h.lvl.as_str())) {
                h.lvl.clone()
            } else {
                String::new()
            },
            st(h.fc),
            st(h.ef),
            off,
            txt,
            if i == 1 {
                stage.trim().to_string()
            } else {
                String::new()
            },
        ]);
        prev = (Some(h.wrn.as_str()), Some(h.lvl.as_str()));
    }
    let runs = |key: &dyn Fn(usize) -> (String, String)| -> Vec<(usize, usize)> {
        let (mut out, mut s) = (vec![], 1);
        for r in 2..=grid.len() {
            if r == grid.len() || key(r) != key(s) {
                if r - 1 > s {
                    out.push((s, r - 1));
                }
                s = r;
            }
        }
        out
    };
    let n = grid.len() - 1;
    let mut merges: Vec<(u16, u16, u16, u16)> = vec![];
    if n > 1 {
        merges.push((1, 6, n as u16, 6));
    }
    merges.extend(
        runs(&|r| (g[r - 1].wrn.clone(), g[r - 1].lvl.clone()))
            .into_iter()
            .rev()
            .map(|(a, b)| (a as u16, 1, b as u16, 1)),
    );
    merges.extend(
        runs(&|r| (g[r - 1].wrn.clone(), String::new()))
            .into_iter()
            .rev()
            .map(|(a, b)| (a as u16, 0, b as u16, 0)),
    );
    Grid {
        grid,
        widths: vec![0.8, 0.8, 1.35, 1.35, 1.35, 1.6, 1.75],
        header_rows: 1,
        sups,
        merges,
        ..Default::default()
    }
}

// ── 순간최대 풍속 ──────────────────────────────────────────────────────────

/// 기상청 AWS 대표지점 일 최대순간풍속(sfc_aws_day ws_ins_max), 기간 날짜 중 가장 큰 값 — 시군 차례. 모두 못 받으면 None
pub fn wind_max(
    ctx: &mut Ctx,
    start: NaiveDateTime,
    end: NaiveDateTime,
) -> Option<Vec<Option<f64>>> {
    let url = format!(
        "https://apihub-pub.kma.go.kr/api/typ01/url/sfc_aws_day.php?tm1={}&tm2={}&obs=ws_ins_max&stn=0&disp=0&help=0&authKey=",
        start.format("%Y%m%d"),
        end.format("%Y%m%d")
    );
    let txt = kma::get_text(ctx.fetch, &url)?;
    let mut mx: HashMap<u32, f64> = HashMap::new();
    for l in txt.lines() {
        let p: Vec<&str> = l.split_whitespace().collect();
        if p.len() < 6 || l.starts_with('#') {
            continue;
        }
        let (Ok(stn), Ok(v)) = (p[1].parse::<u32>(), p[5].parse::<f64>()) else {
            continue;
        };
        if v >= 0.0 {
            let e = mx.entry(stn).or_insert(0.0);
            *e = e.max(v);
        }
    }
    (!mx.is_empty()).then(|| WIND_STN.iter().map(|s| mx.get(s).copied()).collect())
}

/// [1풍]~[18풍] · [풍속순위](풍속칸값)
pub fn wind_fields(w: &Option<Vec<Option<f64>>>, g: &mut BTreeMap<String, String>) {
    for (i, _) in SIGUN.iter().enumerate() {
        let v = w.as_ref().and_then(|x| x[i]);
        g.insert(
            format!("{}풍", i + 1),
            v.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into()),
        );
    }
    let Some(w) = w else {
        g.insert(
            "풍속순위".into(),
            "※ 순간최대풍속을 받지 못함 — 기상청에서 직접 확인".into(),
        );
        return;
    };
    let mut top: Vec<(String, f64)> = SIGUN
        .iter()
        .zip(w)
        .filter_map(|(s, v)| v.map(|v| (climate::sigun_full(s), v)))
        .collect();
    top.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    top.truncate(3);
    let missing = w.iter().filter(|v| v.is_none()).count();
    let head = if top.is_empty() {
        "※ 풍속순위 : -".to_string()
    } else {
        format!(
            "※ 풍속순위 : {}",
            top.iter()
                .map(|(s, v)| format!("{s} {v:.1}m/s"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    g.insert(
        "풍속순위".into(),
        head + &if missing > 0 {
            format!(" (※ {missing}개 시군 못 받음 — 직접 확인)")
        } else {
            String::new()
        },
    );
}

// ── 채우기 ────────────────────────────────────────────────────────────────

/// 글자 칸 채우기 — 빈 글 · none 은 빈칸 하나(서식채우기)
fn fill_text(doc: &mut Doc, text: &BTreeMap<String, String>) -> Result<(), String> {
    let names = doc.field_names();
    for (k, v) in text {
        if names.contains(k) {
            let v = if v.is_empty() || v.trim().eq_ignore_ascii_case("none") {
                BLANK
            } else {
                v.as_str()
            };
            doc.fill(k, &v.replace("\r\n", "\n"))?;
        }
    }
    Ok(())
}

fn plain(t: &str) -> Run {
    Run {
        text: t.into(),
        ..Default::default()
    }
}

/// 3시간 강수량 분포도(사흘, 칸 폭 꽉) — 분포도그림. 앞으로의 칸을 하나도 못 받으면 None(칸에 그렇게 적는다)
fn dist_map(ctx: &mut Ctx, end: NaiveDateTime, days: i64) -> (Option<Vec<u8>>, NaiveDateTime) {
    climate::dist_map(ctx, end, "R06", "3", days)
}

/// 쓴 기상청 자료의 시각 — 특보 훑기 · 통보문 · 분포도 · (풍수해보고만) 강우(jobs.자연기준)
fn nature_basis(
    ctx: &Ctx,
    (start, end): (NaiveDateTime, NaiveDateTime),
    groups: &[Group],
    fail: i32,
    issue: Option<NaiveDateTime>,
    dist: Option<NaiveDateTime>,
    rain: Option<(&climate::SigunRain, &Option<rtable::Table>)>,
) -> Vec<crate::Basis> {
    let m = |t: NaiveDateTime| t.format("%m.%d. %H:%M").to_string();
    let last = groups.iter().filter_map(|g| g.fc).max();
    let mut out = vec![
        crate::Basis::new(
            "특보",
            if fail == -1 {
                "특보 이력을 받지 못함 — 직접 확인".into()
            } else {
                format!(
                    "{} ~ {} 훑음{}",
                    m(start),
                    m(now_min(ctx, end)),
                    match last {
                        Some(t) => format!(" · 마지막 발표 {}", natural::short_time(t)),
                        None => " · 기간 중 발표 없음".into(),
                    }
                )
            },
        ),
        crate::Basis::new(
            "동네예보 통보문",
            issue.map_or_else(
                || "발표 시각을 받지 못함 — 직접 확인".into(),
                |t| format!("{} 발표", m(t)),
            ),
        ),
    ];
    if let Some(t) = dist {
        out.push(crate::Basis::new(
            "단기예보 3시간 강수량 분포도",
            t.format("%m.%d. %H시 발표").to_string(),
        ));
    }
    if let Some((r, tb)) = rain {
        let mut at = if r.lost().len() == SIGUN.len() {
            "못 받음".to_string()
        } else {
            format!("{} ~ {}", m(start), m(r.end))
        };
        if let Some(t) = tb {
            at += " · 시·군별 표 기상청 AWS";
            if t.latest - end > Duration::minutes(15) {
                at += &format!(" · 강수 표는 {} 기준(지금 자료)", m(t.latest));
            }
        }
        out.push(crate::Basis::new("강우(기상청 AWS 대표지점)", at));
    }
    out
}

/// 통보문 줄(기상전망줄)
fn outlook_lines(
    ctx: &mut Ctx,
    end: NaiveDateTime,
) -> (Vec<String>, String, Option<NaiveDateTime>) {
    let o = jaenan_core::notice::outlook(ctx, end.date());
    let precip = jaenan_core::notice::precip_text(&o);
    (o.lines, precip, natural::parse_time(&o.issue))
}

// ── 호우 대처상황 보고 ─────────────────────────────────────────────────────

pub struct NatureArgs {
    pub start: Option<NaiveDateTime>,
    pub end: Option<NaiveDateTime>,
    /// 제목의 재난 이름
    pub kind: String,
    /// 제목 꼬리 — (1보) · (최종)
    pub tail: String,
    /// 직접 쓴 제목(옵션 창 머리 칸 — 비면 기간 · 이름 · 꼬리로 만든다)
    pub title: Option<String>,
    /// 특보 이력에 넣을 종류
    pub wrn: Vec<String>,
    /// 특보 이력 표 '비상단계'
    pub stage: String,
    /// [다우지점] — point(다우지점 셋) · sigun(다우시군 셋)
    pub daw_mode: String,
    /// [분포도] 며칠(1~3)
    pub dist_days: i64,
    pub view: ViewArgs,
}
impl Default for NatureArgs {
    fn default() -> Self {
        Self {
            start: None,
            end: None,
            kind: "호우".into(),
            tail: String::new(),
            title: None,
            wrn: vec!["호우".into()],
            stage: String::new(),
            daw_mode: "point".into(),
            dist_days: 3,
            view: ViewArgs::default(),
        }
    }
}

/// [다우지점] 셋 — [(값, 시군, 지점|None)](다우뽑기, 스방 없이)
fn daw_pick(
    mode: &str,
    tb: &Option<rtable::Table>,
    vals: &[String],
) -> Vec<(f64, String, Option<String>)> {
    if mode == "sigun" {
        let mut v: Vec<(f64, String, Option<String>)> = SIGUN
            .iter()
            .zip(vals)
            .filter_map(|(s, x)| {
                x.parse::<f64>()
                    .ok()
                    .filter(|x| *x > 0.0)
                    .map(|x| (x, s.to_string(), None))
            })
            .collect();
        v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        v.truncate(3);
        return v;
    }
    tb.as_ref()
        .map(|t| {
            rtable::top_stations(t, 3, 3)
                .into_iter()
                .map(|(v, s, n)| (v, s, Some(n)))
                .collect()
        })
        .unwrap_or_default()
}

/// [다우지점] 조각 — 시군 두 글자 윗첨자 + 지점 + ' 12.5mm'(_다우런)
fn daw_runs(p: &[(f64, String, Option<String>)]) -> Vec<Run> {
    let mut runs = vec![];
    for (i, (v, sg, at)) in p.iter().enumerate() {
        if i > 0 {
            runs.push(plain(", "));
        }
        let s2: String = sg.chars().take(2).collect();
        match at {
            None => runs.push(plain(&format!("{} {v:.1}mm", climate::sigun_full(&s2)))),
            Some(n) => {
                runs.push(Run {
                    text: s2,
                    superscript: true,
                    ..Default::default()
                });
                runs.push(plain(&format!("{n} {v:.1}mm")));
            }
        }
    }
    runs
}

fn wind_wanted(kinds: &[String]) -> bool {
    kinds.iter().any(|k| k == "태풍" || k == "강풍")
}

/// 호우 대처상황 보고 — 특보 이력 · 기상전망 · 강우 현황 · 그림 넷 · 특보 이력 표 · 시군별 강우량 표
/// 돌려주는 것: 쓴 자료의 발표 · 기준 시각([`crate::Basis`] — 서버 응답 `basis`)
pub fn nature(
    ctx: &mut Ctx,
    env: &Env,
    a: &NatureArgs,
    out: &Path,
) -> Result<Vec<crate::Basis>, String> {
    let (start, end) = period(ctx, a.start, a.end)?;
    step("특보 이력");
    let hist = history(ctx, start, end, &a.wrn);
    let wind_on = wind_wanted(&a.wrn);
    step("풍속");
    let wind = if wind_on {
        wind_max(ctx, start, end)
    } else {
        None
    };
    step("3시간 강수량 분포도");
    let (dist, dist_issue) = dist_map(ctx, end, a.dist_days.clamp(1, 3));
    step("시군 강우");
    let rain = climate::sigun_rain(ctx, start, end, None);
    rain.note();
    step("시군별 강수 표");
    let tb = climate::rain_table(ctx, &env.root, start, end);
    let basis = now_min(ctx, end);
    step("그림(특보 · 누적강수 · 레이더)");
    let pic_alert = climate::boxed(
        "n_alert",
        climate::alert_map_at(ctx, basis, "128.25", "35.4", 95, 1),
    );
    let pic_acc = climate::boxed(
        "acc",
        climate::acc_rain_map(ctx, start, end, &a.view.acc_view),
    );
    let pic_radar = climate::boxed(
        "n_radar",
        climate::radar(
            ctx,
            end,
            "cmp=HSR&qcd=HSLP&obs=ECHD&acc=",
            &climate::radar_zoom(&a.view.radar_view),
        ),
    );
    step("통보문");
    let (lines, precip, issue) = outlook_lines(ctx, end);

    let mut g: BTreeMap<String, String> = BTreeMap::new();
    g.insert(
        "제목".into(),
        a.title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| title_text(start, end, &a.kind, &a.tail)),
    );
    g.insert("기준시각".into(), basis_text(end));
    g.insert("연도".into(), end.year().to_string());
    g.insert("분포기준".into(), natural::short_time(basis));
    let mut rich: Vec<(String, Vec<Run>)> = vec![];
    let now_t = now_alert_text(&hist.now, &a.wrn, end) + &fail_text(&hist);
    if hist.now.is_none() {
        rich.push(("현재특보".into(), table::red(now_t)));
    } else {
        g.insert("현재특보".into(), now_t);
    }
    rain.put_avg("누적평균강우량", start, &mut g, &mut rich);
    g.insert(
        "기상전망1".into(),
        lines.first().cloned().unwrap_or_else(|| "-".into()),
    );
    g.insert(
        "기상전망2".into(),
        lines.get(1).cloned().unwrap_or_else(|| "-".into()),
    );
    g.insert("예상강수량".into(), precip);
    // 못 받은 시군 — 빈칸이면 비가 없던 것으로 읽힌다
    for (i, (v, n)) in rain.vals.iter().zip(rain.nums()).enumerate() {
        if n.is_some() {
            g.insert(format!("{}강", i + 1), v.clone());
        } else {
            rich.push((format!("{}강", i + 1), climate::unknown_run()));
        }
    }
    if wind_on {
        wind_fields(&wind, &mut g);
        if wind.is_none() {
            rich.push(("풍속순위".into(), table::red(&g["풍속순위"])));
        }
    }
    let mut pics = vec![];
    let mut lost = vec![];
    for (f, name, p) in [
        ("특보", "특보 지도", pic_alert),
        ("누적강수", "누적강수 분포도", pic_acc),
        ("레이더", "레이더 영상", pic_radar),
    ] {
        match p {
            Some(p) => pics.push(Pic {
                field: f.into(),
                png: p,
                fit: PicFit::Cover(None),
            }),
            None => lost.push((f.to_string(), name)),
        }
    }
    climate::lost_pics(lost, &mut rich);
    step("한글 채우기");
    let mut doc = Doc::open_path(crate::tpl(
        &env.root,
        "template/서버/풍수해/01_자연재난과호우.template",
    ))?;
    let names = doc.field_names();
    let basis = nature_basis(
        ctx,
        (start, end),
        &group_history(&hist.lines),
        hist.fail,
        issue,
        dist.is_some().then_some(dist_issue),
        Some((&rain, &tb)),
    );
    match dist {
        Some(p) => pics.push(Pic {
            field: "분포도".into(),
            png: p,
            fit: PicFit::Width(None),
        }),
        None => rich.push(("분포도".into(), climate::red_run(climate::DIST_FAIL))),
    }
    if names.contains("로고")
        && let Some(l) = &env.logo
    {
        pics.push(Pic {
            field: "로고".into(),
            png: std::fs::read(l).map_err(|e| e.to_string())?,
            fit: PicFit::Width(Some(11.0)),
        });
    }
    if lines.len() > 2 {
        rich.push(("기상전망2".into(), vec![plain(&lines[1..].join("\n"))]));
    }
    if lines.is_empty() {
        rich.push(("기상전망1".into(), table::red(jaenan_core::notice::LOST)));
        rich.push(("예상강수량".into(), table::red(&g["예상강수량"])));
    }
    let picked = daw_pick(&a.daw_mode, &tb, &rain.vals);
    let dr = daw_runs(&picked);
    // 받지 못한 것 — 고르는 데 쓴 값이 하나도 없거나(시군), 표의 총계가 결측(지점)
    let daw_lost = if a.daw_mode == "sigun" {
        rain.lost().len() == SIGUN.len()
    } else {
        tb.as_ref().is_none_or(|t| t.avg.total.is_nan())
    };
    rich.push((
        "다우지점".into(),
        if !dr.is_empty() {
            dr
        } else if daw_lost {
            table::red(climate::LOST_RAIN)
        } else {
            vec![plain("-")]
        },
    ));

    let pics: Vec<Pic> = pics
        .into_iter()
        .filter(|p| names.contains(&p.field))
        .collect();
    let (placed, _) = put::place(&mut doc, &pics);
    for p in placed {
        g.remove(&p);
    }
    for (f, runs) in rich {
        if doc.rich(&f, &runs).unwrap_or(0) > 0 {
            g.remove(&f);
        }
    }
    if !wind_on {
        let _ = doc.drop_paras("1풍", 1, true); // 태풍 · 강풍이 아니면 풍속 제목 · 표를 지운다
    }
    let groups = group_history(&hist.lines);
    if !groups.is_empty() {
        table::make(&mut doc, "특보이력", &history_grid(&groups, &a.stage))?;
        g.insert("특보이력".into(), String::new());
    } else if hist.fail == -1 {
        doc.rich("특보이력", &table::red(HIST_FAIL))?;
    } else {
        g.insert(
            "특보이력".into(),
            format!("기간 중 발표된 {} 특보 없음", a.wrn.join("·"))
                + &if hist.fail > 0 {
                    format!(" — 다만 기상청 조회 {}번 실패, 직접 확인", hist.fail)
                } else {
                    String::new()
                },
        );
    }
    match &tb {
        Some(t) => {
            table::make(
                &mut doc,
                "표_강수량",
                &Grid {
                    fill_mm: Some(247.0),
                    ..table::rain_grid(t)
                },
            )?;
            g.insert("표_강수량".into(), String::new());
        }
        None => {
            doc.rich("표_강수량", &table::red(climate::LOST_RAIN))?;
        }
    }
    fill_text(&mut doc, &g)?;
    for (f, t) in EXAMPLES {
        let _ = doc.replace_all(f, t);
    }
    std::fs::write(out, doc.export_hwpx()?).map_err(|e| e.to_string())?;
    Ok(basis)
}

// ── 상황판단회의 ───────────────────────────────────────────────────────────

/// 중점유의사항 · 조치계획 · 특보지역현황 … 항목 하나 — 본문 + 세부 줄
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub text: String,
    pub subs: Vec<String>,
}

#[derive(Default)]
pub struct MeetingArgs {
    pub title: Option<String>,
    pub start: Option<NaiveDateTime>,
    pub end: Option<NaiveDateTime>,
    /// 재난 종류(호우 · 태풍 · 강풍 · 풍랑 · 대설 · 한파 · 폭염)
    pub kinds: Vec<String>,
    pub focus: Vec<Item>,
    pub actions: Vec<Item>,
    /// 특보지역현황 · 과거사례 · 조위현황 · 적설현황 — 온 것(Some)은 줄로(빈 목록이면 '해당 없음'), 안 온 것은 소제목째 지운다
    pub sets: HashMap<String, Vec<Item>>,
    /// 하천 수위 — 지도 서버 /api/river(rows: kind=wl …) 또는 기상 서버 /api/river?names=…(표 행 꼴) 주소. 없으면 '-'
    pub river_url: Option<String>,
    pub view: ViewArgs,
    /// 회의 개최 — 장소 · 회의주재 · 참석대상(비우면 자연재난과 기본값)
    pub place: Option<String>,
    pub chair: Option<String>,
    pub attend: Option<String>,
    /// 강우 현황 표를 스방에서 — 이 PC(행망)가 스방 [강우/강풍] 기간누적 {시군: mm} 를 주는 함수. None 이면 기상청 AWS.
    /// 못 받으면 기상청 AWS 로 채우고 알린다
    pub rain_bangjae: Option<BangjaeRain>,
    /// 순간최대 풍속 표를 스방에서 — 스방 [강우/강풍] 강풍 목록 {시군: m/s}. None 이면 기상청 AWS(못 받으면 기상청으로 채우고 알린다)
    pub wind_bangjae: Option<BangjaeRain>,
    /// 기상 글 AI 다듬기 — {now · d1 · d2 · d3 · prc: 규칙 글} → 다듬은 글(못 하면 None). None 이면 규칙만(사용자 2026-12-15)
    pub polish: Option<WxPolish>,
    /// 조판 — 넘어간 글 끌어올리기 장평 · 자간 한도. None 이면 [`crate::FIT_DEFAULT`]
    pub fit: Option<(i32, i32)>,
}

/// 기상 글 AI 다듬기 함수(PC 는 보고서 서버 /api/daily-ai 로)
pub type WxPolish = fn(&BTreeMap<String, String>) -> Option<BTreeMap<String, String>>;

/// 상황판단회의 [기상 상황] 칸(종합 · 기상전망1~3 · 예상강수량) 다듬기 — 일일 · 기상상황보고와 같은 규칙
/// (부산 · 울산만인 마디 빼기 · 경남 줄여 쓰기 · 예상 강수량은 경남 것만), 그다음 AI(있으면). 강수량은 AI 글에도 규칙 한 번 더
pub fn wx_polish(g: &mut BTreeMap<String, String>, ai: Option<WxPolish>) {
    use jaenan_core::notice::{gn_precip, gn_rules};
    const KEYS: [(&str, &str); 5] = [
        ("종합", "now"),
        ("기상전망1", "d1"),
        ("기상전망2", "d2"),
        ("기상전망3", "d3"),
        ("예상강수량", "prc"),
    ];
    let ok = |s: &str| !s.trim().is_empty() && s.trim() != "-";
    let put = |g: &mut BTreeMap<String, String>, f: &str, t: String| {
        g.insert(f.into(), if t.trim().is_empty() { BLANK.into() } else { t });
    };
    let mut rule = BTreeMap::new();
    for (f, k) in KEYS {
        let Some(v) = g.get(f).filter(|v| ok(v)).cloned() else {
            continue;
        };
        let t = if k == "prc" {
            gn_precip(&v)
        } else {
            gn_rules(&v)
        };
        rule.insert(k.to_string(), t.clone());
        put(g, f, t);
    }
    let Some(f) = ai.filter(|_| !rule.is_empty()) else {
        return;
    };
    let Some(out) = f(&rule) else { return };
    for (fld, k) in KEYS {
        if rule.contains_key(k)
            && let Some(t) = out.get(k).filter(|t| !t.trim().is_empty())
        {
            put(g, fld, if k == "prc" { gn_precip(t) } else { t.clone() });
        }
    }
}

/// (기간 시작, 끝) → 스방 시군 기간누적 {시군 이름: mm}
pub type BangjaeRain = fn(NaiveDateTime, NaiveDateTime) -> Result<HashMap<String, f64>, String>;

/// 상황판단회의 개최 문단 — 사유(특보 첫 줄) · 일시 · 장소 · 회의주재 · 참석대상(2026-07-18 회의 원본 꼴)
pub fn meeting_open_lines(
    a: &MeetingArgs,
    groups: &[Group],
    kinds: &[String],
    end: NaiveDateTime,
) -> Vec<Vec<ParaRun>> {
    let run = |t: String, bold: bool, pt: f64| ParaRun {
        text: t,
        bold,
        pt: Some(pt),
        spacing: -5,
        font: None,
        color: None,
    };
    let st = |t: Option<NaiveDateTime>| t.map(natural::short_time).unwrap_or_else(|| "-".into());
    let kind = kinds.join("·");
    let (why, star) = match groups.first() {
        Some(h) => {
            let regions = natural::runs_plain(&natural::region_runs(&h.regions, ","));
            (
                format!("{} {} 발표* 및 {kind} 대비 상황판단회의 개최", h.wrn, h.lvl),
                Some(format!(
                    "* {} {} 발표({}) {}개 시군[{regions}] {} 발효({})",
                    h.wrn,
                    h.lvl,
                    st(h.fc),
                    h.regions.len(),
                    h.lvl,
                    st(h.ef)
                )),
            )
        }
        None => (format!("{kind} 대비 상황판단회의 개최"), None),
    };
    let or = |v: &Option<String>, d: &str| {
        v.as_deref()
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .unwrap_or(d)
            .to_string()
    };
    let mut out = vec![vec![run(format!(" 사    유 : {why}"), false, 15.0)]];
    if let Some(s) = star {
        out.push(vec![run(format!("    {s}"), false, 12.0)]);
    }
    let day = format!(
        "'{:02}. {}. {}.({}) {}",
        end.year() % 100,
        end.month(),
        end.day(),
        wd(end),
        end.format("%H:%M")
    );
    for (k, v) in [
        ("일    시", day),
        ("장    소", or(&a.place, "자연재난과")),
        ("회의주재", or(&a.chair, "자연재난과장")),
        ("참석대상", or(&a.attend, "자연재난과, 재난상황과, 도로과")),
    ] {
        out.push(vec![run(format!(" {k} : {v}"), false, 15.0)]);
    }
    out
}

/// 상황판단회의 결정사항 표(원본 꼴 — 칸은 회의에서 고른다, [  ] 비움)
pub fn meeting_decision_grid() -> crate::table::Grid {
    let rows = [
        ["결정 항목", "결  정  사  항", "비고"],
        [
            "① 대책본부 운영",
            "[  ] 상시대비단계 / [  ] 초기대응단계 / [  ] 비상1,2,3단계",
            "",
        ],
        [
            "② 근무편성",
            "[  ] 자연재난과, [  ] 재난상황과, [  ] 도로과,\n[  ] 그 외 부서(                    )",
            "",
        ],
        [
            "③ 현장상황관리관 파견",
            "[  ] 선제적 파견실시 / [  ] 추후 재난상황에 따라 파견 결정",
            "",
        ],
        ["④ 관계 협업기관 협력", "협업기관 상시연락체계 가동", ""],
        ["⑤ 기타사항", "", ""],
    ];
    crate::table::Grid {
        grid: rows
            .iter()
            .map(|r| r.iter().map(|x| x.to_string()).collect())
            .collect(),
        widths: vec![27.0, 61.0, 12.0],
        header_rows: 1,
        fills: vec![],
        sups: vec![],
        merges: vec![],
        fill_mm: None,
        pt: Some(10.5),
    }
}

const MEETING_KINDS: [&str; 5] = ["호우", "태풍", "강풍", "풍랑", "대설"];
const RIVER_NAMES: [&str; 10] = [
    "성하리",
    "적포교",
    "남포동",
    "삼랑진교",
    "소랑교",
    "덕오리",
    "대사교",
    "황강교",
    "일중리",
    "읍내리",
];
const RIVER_ROWS: [&str; 4] = ["수위관심", "수위주의", "수위경계", "수위심각"];
const STAGE_WORD: [&str; 5] = ["정상", "관심", "주의", "경계", "심각"];

/// 하천 수위 표 행 {name, v, st, t, late, thr}
#[derive(Clone, Debug, Default)]
pub struct RiverRow {
    pub name: String,
    pub v: Option<f64>,
    pub st: String,
    pub t: String,
    pub late: bool,
    pub thr: Vec<Option<f64>>,
}

fn jf(v: &serde_json::Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

/// 0~4(정상~심각), 제원이 비면 -1(river.단계)
fn stage(wl: f64, thr: &[Option<f64>]) -> i32 {
    if !thr.iter().any(|t| t.is_some_and(|x| x != 0.0)) {
        return -1;
    }
    let mut s = 0;
    for (i, t) in thr.iter().enumerate() {
        if let Some(t) = t
            && *t != 0.0
            && wl >= *t
        {
            s = i as i32 + 1;
        }
    }
    s
}

/// /api/river 응답 → 표 행(지도 서버 rows 면 회의 지점 열 차례로 골라 늦은 값(90분)은 비운다 — river._행고르기)
pub fn river_rows(ctx: &mut Ctx, url: &str) -> Option<Vec<RiverRow>> {
    let b = ctx.fetch.get(url).ok()?;
    let j: serde_json::Value = serde_json::from_slice(&b).ok()?;
    let rows = j["rows"].as_array()?;
    if rows.iter().any(|x| x.get("kind").is_some()) {
        let wl: Vec<&serde_json::Value> = rows.iter().filter(|x| x["kind"] == "wl").collect();
        if wl.is_empty() {
            return None;
        }
        let mut out = vec![];
        for n in RIVER_NAMES {
            let x = wl
                .iter()
                .find(|x| x["name"].as_str().unwrap_or("").contains(&format!("({n})")))
                .copied();
            let null = serde_json::Value::Null;
            let x = x.unwrap_or(&null);
            let t = match &x["t"] {
                serde_json::Value::Null => String::new(),
                serde_json::Value::String(s) => s.clone(),
                v => v.to_string(),
            };
            let thr: Vec<Option<f64>> = x["thr"]
                .as_array()
                .map(|a| a.iter().map(jf).collect())
                .unwrap_or_default();
            let late = !t.is_empty()
                && NaiveDateTime::parse_from_str(&t, "%Y%m%d%H%M")
                    .is_ok_and(|tt| (ctx.now - tt).num_seconds() > 90 * 60);
            let v = if late { None } else { jf(&x["v"]) };
            let st = v
                .map(|v| {
                    STAGE_WORD
                        .get(stage(v, &thr) as usize)
                        .copied()
                        .unwrap_or("-")
                        .to_string()
                })
                .unwrap_or_else(|| "-".into());
            let st = if v.is_some_and(|v| stage(v, &thr) < 0) {
                "-".into()
            } else {
                st
            };
            out.push(RiverRow {
                name: n.into(),
                v,
                st,
                t,
                late,
                thr,
            });
        }
        return Some(out);
    }
    Some(
        rows.iter()
            .map(|x| RiverRow {
                name: x["name"].as_str().unwrap_or("").into(),
                v: jf(&x["v"]),
                st: x["st"].as_str().unwrap_or("-").into(),
                t: x["t"].as_str().unwrap_or("").into(),
                late: x["late"].as_bool().unwrap_or(false),
                thr: x["thr"]
                    .as_array()
                    .map(|a| a.iter().map(jf).collect())
                    .unwrap_or_default(),
            })
            .collect(),
    )
}

/// 하천 수위 칸 — 현수위N · 수위상태N · 기준 수위 · 수위기준 · 수위각주(jobs.수위칸)
pub fn river_fields(rows: &Option<Vec<RiverRow>>) -> BTreeMap<String, String> {
    let ok = |v: Option<f64>| v.filter(|x| -50.0 < *x && *x < 200.0);
    let mut g = BTreeMap::new();
    g.insert("수위기준".to_string(), BLANK.to_string());
    g.insert("수위각주".to_string(), String::new());
    let empty = vec![];
    let rows = rows.as_ref().unwrap_or(&empty);
    let (mut ts, mut when): (Vec<String>, Vec<(String, String)>) = (vec![], vec![]);
    for i in 1..=10 {
        let x = rows.get(i - 1);
        let v = x.and_then(|x| ok(x.v));
        g.insert(
            format!("현수위{i}"),
            v.map(|v| format!("{v:.2}")).unwrap_or_else(|| "-".into()),
        );
        let st: String = x
            .map(|x| {
                if x.st.is_empty() {
                    "-".to_string()
                } else {
                    x.st.clone()
                }
            })
            .unwrap_or_else(|| "-".into())
            .chars()
            .take(4)
            .collect();
        g.insert(
            format!("수위상태{i}"),
            if v.is_some() { st } else { "-".into() },
        );
        for (k, name) in RIVER_ROWS.iter().enumerate() {
            let w = x
                .and_then(|x| x.thr.get(k).copied().flatten())
                .and_then(|w| ok(Some(w)));
            g.insert(
                format!("{name}{i}"),
                w.map(|w| format!("{w:.2}")).unwrap_or_else(|| "-".into()),
            );
        }
        let Some(x) = x else { continue };
        let t: String =
            x.t.chars()
                .filter(|c| c.is_ascii_digit())
                .take(12)
                .collect();
        let nm: String = if x.name.is_empty() {
            format!("{i}번")
        } else {
            x.name.chars().take(10).collect()
        };
        if v.is_some() && t.len() == 12 {
            ts.push(t.clone());
            when.push((nm, t));
        } else if x.late {
            when.push((
                nm,
                format!(
                    "늦음{}",
                    if t.len() == 12 {
                        format!(" {}:{}", &t[8..10], &t[10..12])
                    } else {
                        String::new()
                    }
                ),
            ));
        } else {
            when.push((nm, "없음".into()));
        }
    }
    if let Some(t) = ts.iter().max() {
        g.insert(
            "수위기준".into(),
            format!(
                "({}.{}. {}:{} 기준)",
                t[4..6].parse::<u32>().unwrap_or(0),
                t[6..8].parse::<u32>().unwrap_or(0),
                &t[8..10],
                &t[10..12]
            ),
        );
        let other: Vec<String> = when
            .iter()
            .filter(|(_, v)| v != t)
            .map(|(nm, v)| {
                if v.starts_with(|c: char| c.is_ascii_digit()) {
                    format!("{nm} {}:{}", &v[8..10], &v[10..12])
                } else if v == "없음" {
                    format!("{nm} 자료 없음('-')")
                } else {
                    format!("{nm} 자료 {v}(90분 넘게 — '-')")
                }
            })
            .collect();
        if !other.is_empty() {
            g.insert(
                "수위각주".into(),
                format!(
                    "※ 홍수통제소 실시간 수위(원시값) — 기준 시각과 다른 지점: {}",
                    other.join(" · ")
                ),
            );
        }
    }
    g
}

/// 항목 → 문단 목록(줄마다 문단 하나) — 글머리(U+F06D) + 15pt, '**…**' 굵게, 세부 15pt · 주석('※') 12pt(jobs.항목줄)
pub fn item_lines(items: &[Item]) -> Vec<Vec<ParaRun>> {
    let sp = -12;
    let pieces = |t: &str, pt: f64, sp: i32| -> Vec<ParaRun> {
        t.split("**")
            .enumerate()
            .filter(|(_, x)| !x.is_empty())
            .map(|(k, x)| ParaRun {
                text: x.into(),
                bold: k % 2 == 1,
                pt: Some(pt),
                spacing: sp,
                font: None,
                color: None,
            })
            .collect()
    };
    let mut out = vec![];
    for it in items {
        if it.text.starts_with('※') {
            out.push(pieces(&format!("  {}", it.text), 12.0, 0));
            continue;
        }
        let mut l = vec![ParaRun {
            text: "\u{f06d} ".into(),
            bold: false,
            pt: Some(15.0),
            spacing: sp,
            font: None,
            color: None,
        }];
        l.extend(pieces(&it.text, 15.0, sp));
        out.push(l);
        for s in &it.subs {
            let small = s.trim_start().starts_with('※');
            out.push(pieces(
                &format!("{}{}", if small { "  " } else { " " }, s.trim()),
                if small { 12.0 } else { 15.0 },
                if small { 0 } else { sp },
            ));
        }
    }
    out
}

/// 기상전망줄 → [종합] · [전망일1~3] · [기상전망1~3] — 넷째 줄부터 [기상전망3] 아래 줄로(jobs.전망칸)
pub fn outlook_cells(lines: &[String]) -> BTreeMap<String, String> {
    let re = regex::Regex::new(r"^\((.+?)\)\s*(.*)").unwrap();
    let mut g = BTreeMap::new();
    g.insert("종합".to_string(), BLANK.to_string());
    let mut days: Vec<(String, String)> = vec![];
    for l in lines {
        let (h, b) = match re.captures(l) {
            Some(c) => (c[1].to_string(), c[2].to_string()),
            None => (String::new(), l.clone()),
        };
        if h == "종합" {
            g.insert("종합".into(), if b.is_empty() { BLANK.into() } else { b });
        } else {
            days.push((h, b));
        }
    }
    if days.len() > 3 {
        let mut body = vec![days[2].1.clone()];
        body.extend(days[3..].iter().map(|(h, b)| {
            if h.is_empty() {
                b.clone()
            } else {
                format!("({h}) {b}")
            }
        }));
        let h = days[2].0.clone();
        days.truncate(2);
        days.push((h, body.join("\n")));
    }
    for i in 1..=3 {
        let (h, b) = days
            .get(i - 1)
            .cloned()
            .unwrap_or((String::new(), "-".into()));
        g.insert(
            format!("전망일{i}"),
            if h.is_empty() {
                BLANK.into()
            } else {
                format!("({h})")
            },
        );
        g.insert(
            format!("기상전망{i}"),
            if b.is_empty() { "-".into() } else { b },
        );
    }
    g
}

/// 시군 18곳 표 — 구분/값 두 벌 + 맨 아래 합친 줄(jobs.시군표)
pub fn sigun_grid(vals: &[String], head: &str, last: &str) -> Grid {
    let mut grid = vec![];
    for i in [0, 9] {
        grid.push(
            std::iter::once("구분".to_string())
                .chain(SIGUN[i..i + 9].iter().map(|s| s.to_string()))
                .collect(),
        );
        grid.push(
            std::iter::once(head.to_string())
                .chain(vals[i..i + 9].iter().map(|v| {
                    if ["", "none", "None"].contains(&v.as_str()) {
                        crate::UNKNOWN.to_string() // 못 받은 칸 — '-' 면 비가 없던 것으로 읽힌다
                    } else {
                        v.clone()
                    }
                }))
                .collect(),
        );
    }
    grid.push(
        std::iter::once(last.to_string())
            .chain(std::iter::repeat_n(String::new(), 9))
            .collect(),
    );
    let gray = Some([217u8, 217, 217]);
    Grid {
        grid,
        widths: std::iter::once(2.0)
            .chain(std::iter::repeat_n(1.0, 9))
            .collect(),
        header_rows: 1,
        fills: vec![
            vec![None; 10],
            vec![gray; 10],
            vec![None; 10],
            vec![None; 10],
        ],
        merges: vec![(4, 0, 4, 9)],
        ..Default::default()
    }
}

/// 특보 표 '해당 지역' — 첫 줄과 같은 특보 · 수준의 구역 모두, 세부 구역 윗첨자 · 해제 구역 가로줄 + '(… 해제)'(회의특보지역런)
fn meeting_region_runs(g: &[Group]) -> Vec<Run> {
    let h0 = &g[0];
    let mut runs: Vec<Run> = vec![];
    for h in g
        .iter()
        .filter(|h| (h.wrn.as_str(), h.lvl.as_str()) == (h0.wrn.as_str(), h0.lvl.as_str()))
    {
        if !runs.is_empty() {
            runs.push(plain(", "));
        }
        let off = h.off.is_some();
        for (t, sup) in natural::region_runs(&h.regions, ", ") {
            runs.push(Run {
                text: t,
                superscript: sup,
                strike: off,
                ..Default::default()
            });
        }
        if let Some(o) = h.off {
            runs.push(plain(&format!(
                "({} {}",
                natural::short_time(o),
                if h.change.is_empty() {
                    "해제)".to_string()
                } else {
                    format!("{}로 변경)", h.change)
                }
            )));
        }
    }
    runs
}

/// 상황판단회의 — 기상전망 · 3시간 강수량 분포도 · 특보 표 첫 줄 · 강우 · 순간최대 풍속 표 · 하천 수위 · 받은 항목(중점유의사항 · 조치계획 …)
/// 돌려주는 것: 쓴 자료의 발표 · 기준 시각([`crate::Basis`])
pub fn meeting(
    ctx: &mut Ctx,
    env: &Env,
    a: &MeetingArgs,
    out: &Path,
) -> Result<Vec<crate::Basis>, String> {
    let kinds: Vec<String> = {
        let k: Vec<String> = a
            .kinds
            .iter()
            .filter(|k| MEETING_KINDS.contains(&k.as_str()))
            .cloned()
            .collect();
        if k.is_empty() {
            vec!["호우".into()]
        } else {
            k
        }
    };
    let (start, end) = period(ctx, a.start, a.end)?;
    let mut doc = Doc::open_path(crate::tpl(
        &env.root,
        "template/서버/풍수해/02_상황판단회의.template",
    ))?;
    let names = doc.field_names();
    step("특보 이력");
    let hist = history(ctx, start, end, &kinds);
    step("풍속");
    let want_wind = names.contains("표_풍속") || wind_wanted(&kinds);
    let wind_bj = a
        .wind_bangjae
        .filter(|_| want_wind)
        .and_then(|f| match f(start, end) {
            Ok(m) if !m.is_empty() => Some(
                SIGUN
                    .iter()
                    .map(|s| jaenan_core::rain::find(&m, s))
                    .collect::<Vec<_>>(),
            ),
            Ok(_) => {
                jaenan_core::temps::push_note(
                    "스방 풍속이 비어 와 순간최대 풍속을 기상청 AWS 로 채웠다".into(),
                );
                None
            }
            Err(e) => {
                jaenan_core::temps::push_note(format!(
                    "스방 풍속을 못 받아 순간최대 풍속을 기상청 AWS 로 채웠다 — {e}"
                ));
                None
            }
        });
    let wind_by = if wind_bj.is_some() { "(스방)" } else { "" };
    let wind = match wind_bj {
        Some(w) => Some(w),
        None if want_wind => wind_max(ctx, start, end),
        None => None,
    };
    step("3시간 강수량 분포도");
    let (dist, dist_issue) = if names.contains("분포도") {
        dist_map(ctx, end, 3)
    } else {
        (None, end)
    };
    step("시군 강우");
    let given = a.rain_bangjae.and_then(|f| match f(start, end) {
        Ok(m) if !m.is_empty() => Some(jaenan_core::rain::Given::Avg(m)),
        Ok(_) => {
            jaenan_core::temps::push_note(
                "스방 강우가 비어 와 강우 현황을 기상청 AWS 로 채웠다".into(),
            );
            None
        }
        Err(e) => {
            jaenan_core::temps::push_note(format!(
                "스방 강우를 못 받아 강우 현황을 기상청 AWS 로 채웠다 — {e}"
            ));
            None
        }
    });
    // 기본(기상청 AWS)은 원래 글 그대로 — 스방일 때만 꼬리 줄에 (스방)
    let rain_by = if given.is_some() { "(스방)" } else { "" };
    let rain = climate::sigun_rain(ctx, start, end, given.as_ref());
    rain.note();
    step("통보문");
    let (lines, precip, issue) = outlook_lines(ctx, end);
    step("산사태 · 조위");
    // 산사태(산림청 지금 판) · 조위(해양조사원 예측 — 호우 · 태풍 · 풍랑일 때)
    let slide = (names.contains("산사태그림") || names.contains("산사태위험도"))
        .then(|| crate::slide::slide_map(ctx, &env.root));
    let tides = (names.contains("조위현황")
        && kinds
            .iter()
            .any(|k| ["호우", "태풍", "풍랑"].contains(&k.as_str())))
    .then(|| crate::tide::peaks(ctx, end));
    if let Some((_, errs)) = &tides
        && !errs.is_empty()
    {
        jaenan_core::temps::push_note(format!(
            "조위 {}곳 못 받음 — {}",
            errs.len(),
            errs.join(" · ")
        ));
    }
    let tide_peaks: Vec<crate::tide::Peak> = tides.map(|t| t.0).unwrap_or_default();

    let mut g: BTreeMap<String, String> = BTreeMap::new();
    let mut seen = vec![];
    for k in if a.kinds.is_empty() { &kinds } else { &a.kinds } {
        if !seen.contains(k) {
            seen.push(k.clone());
        }
    }
    g.insert(
        "회의제목".into(),
        a.title
            .clone()
            .unwrap_or_else(|| meeting_title(start, end, &seen)),
    );
    g.insert(
        "날짜".into(),
        format!(
            "{}. {}. {}.({})",
            end.year(),
            end.month(),
            end.day(),
            wd(end)
        ),
    );
    g.insert("연도".into(), end.year().to_string());
    g.insert(
        "전망기준".into(),
        match issue {
            Some(t) => format!("({}.{}. {}시 발표 통보문)", t.month(), t.day(), t.hour()),
            None => format!("({}.{}. {}시 기준)", end.month(), end.day(), end.hour()),
        },
    );
    let no_notice = lines.is_empty(); // 통보문을 못 받음 — 그 글은 다듬기(AI) 뒤에 넣는다
    g.insert(
        "예상강수량".into(),
        if precip.is_empty() || no_notice {
            BLANK.into()
        } else {
            precip.clone()
        },
    );
    g.extend(outlook_cells(&lines));
    step("기상 글 다듬기");
    wx_polish(&mut g, a.polish);
    let mut rich: Vec<(String, Vec<Run>)> = vec![];
    if no_notice {
        rich.push(("종합".into(), table::red(jaenan_core::notice::LOST)));
        rich.push(("예상강수량".into(), table::red(precip)));
    }
    let groups = group_history(&hist.lines);
    let basis = nature_basis(
        ctx,
        (start, end),
        &groups,
        hist.fail,
        issue,
        dist.is_some().then_some(dist_issue),
        None,
    );
    let st = |t: Option<NaiveDateTime>| t.map(natural::short_time).unwrap_or_else(|| "-".into());
    match groups.first() {
        Some(h) => {
            for (k, v) in [
                ("특보종류", h.wrn.clone()),
                ("특보수준", h.lvl.clone()),
                ("특보발표", st(h.fc)),
                ("특보발효", st(h.ef)),
                (
                    "특보지역",
                    natural::runs_plain(&natural::region_runs(&h.regions, ", ")),
                ),
                ("특보지역상세", BLANK.into()),
            ] {
                g.insert(k.into(), v);
            }
        }
        None => {
            for k in ["특보종류", "특보수준", "특보발표", "특보발효"] {
                g.insert(k.into(), "-".into());
            }
            if hist.fail != 0 {
                rich.push(("특보지역".into(), table::red(HIST_FAIL)));
            }
            g.insert(
                "특보지역".into(),
                format!("기간 중 {} 특보 없음", kinds.join("·")),
            );
            g.insert("특보지역상세".into(), BLANK.into());
        }
    }
    g.insert("강수집중예상".into(), BLANK.into());
    match &slide {
        Some(Ok(sl)) => {
            let l = sl.lines().join("\n");
            g.insert(
                "산사태위험도".into(),
                format!(
                    "{}(산림청 {} 분석)",
                    l.trim_start_matches("- "),
                    sl.at_short()
                ),
            );
        }
        Some(Err(e)) => {
            jaenan_core::temps::push_note(format!("산사태 그림 못 받음 — {e}"));
            g.insert(
                "산사태위험도".into(),
                format!("산림청 산사태정보시스템에서 직접 확인({e})"),
            );
        }
        None => {
            g.insert("산사태위험도".into(), BLANK.into());
        }
    }
    step("하천 수위");
    let river_url = a
        .river_url
        .as_deref()
        .filter(|_| names.iter().any(|k| k.starts_with("현수위")));
    let river = river_url.and_then(|u| river_rows(ctx, u));
    g.extend(river_fields(&river));
    // 물었는데 한 곳도 못 받음 — 표가 모두 '-' 인 까닭을 각주로(수위를 묻지 않는 회의는 지금처럼 비운다)
    let river_lost = river_url.is_some() && g["수위기준"] == BLANK;
    if river_lost {
        jaenan_core::temps::push_note(
            "홍수통제소 하천 수위를 받지 못함 — 수위 표가 비었습니다. 직접 확인해 주세요".into(),
        );
        g.insert(
            "수위각주".into(),
            "※ 홍수통제소 수위를 받지 못함 — 낙동강홍수통제소 누리집에서 직접 확인".into(),
        );
    }

    let mut pics = vec![];
    step("한글 채우기");
    if names.contains("로고")
        && let Some(l) = &env.logo
    {
        pics.push(Pic {
            field: "로고".into(),
            png: std::fs::read(l).map_err(|e| e.to_string())?,
            fit: PicFit::Width(Some(11.0)),
        });
    }
    if let Some(Ok(sl)) = &slide
        && let Ok((pw, ph)) = jaenan_hwp::png_size(&sl.png)
    {
        let h = (165.0 * ph as f64 / pw as f64).min(110.0); // 본문 폭(약 165mm) 안 · 높이 110mm 까지
        pics.push(Pic {
            field: "산사태그림".into(),
            png: sl.png.clone(),
            fit: PicFit::Height(h),
        });
    }
    match dist {
        Some(p) => pics.push(Pic {
            field: "분포도".into(),
            png: p,
            fit: PicFit::Width(None),
        }),
        None => rich.push(("분포도".into(), climate::red_run(climate::DIST_FAIL))),
    }
    let mut paras: Vec<(String, Vec<Vec<ParaRun>>)> =
        [("중점유의사항", &a.focus), ("조치계획", &a.actions)]
            .into_iter()
            .map(|(k, v)| (k.to_string(), item_lines(v)))
            .filter(|(k, l)| !l.is_empty() && names.contains(k))
            .collect();
    let mut drops: Vec<(String, usize)> = vec![];
    if !tide_peaks.is_empty() {
        g.insert("조위현황".into(), crate::tide::title(end)); // 표는 아래에서 이 칸 뒤에
    }
    if names.contains("회의개최") {
        let mut open = meeting_open_lines(a, &groups, &kinds, end);
        if groups.is_empty() && hist.fail != 0 {
            // 사유에 특보 줄이 없는 까닭 — '특보 없음' 으로 읽히지 않게
            let mut l = open[0][0].clone();
            l.text = format!("    * {HIST_FAIL}");
            l.pt = Some(12.0);
            l.color = Some("#ff0000".into());
            open.insert(1, vec![l]);
        }
        paras.push(("회의개최".into(), open));
    }
    for k in ["특보지역현황", "과거사례", "조위현황", "적설현황"] {
        if !names.contains(k) || (k == "조위현황" && !tide_peaks.is_empty()) {
            continue;
        }
        match a.sets.get(k) {
            Some(v) => {
                let v = if v.is_empty() {
                    vec![Item {
                        text: "해당 없음".into(),
                        subs: vec![],
                    }]
                } else {
                    v.clone()
                };
                paras.push((k.into(), item_lines(&v)));
            }
            None => drops.push((k.into(), 2)),
        }
    }
    let note = g.remove("수위각주").unwrap_or_default();
    if names.contains("수위각주") {
        if note.is_empty() {
            drops.push(("수위각주".into(), 0));
        } else {
            paras.push((
                "수위각주".into(),
                vec![vec![ParaRun {
                    text: note,
                    bold: false,
                    pt: Some(11.0),
                    spacing: 0,
                    font: Some("맑은 고딕".into()),
                    color: river_lost.then(|| "#ff0000".into()),
                }]],
            ));
        }
    }
    if g["기상전망3"].contains('\n') {
        rich.push(("기상전망3".into(), vec![plain(&g["기상전망3"])]));
    }
    if !groups.is_empty() {
        rich.push(("특보지역".into(), meeting_region_runs(&groups)));
    }
    for k in ["중점유의사항", "조치계획", "산사태그림"] {
        g.entry(k.into()).or_insert_with(|| BLANK.into());
    }
    let pics: Vec<Pic> = pics
        .into_iter()
        .filter(|p| names.contains(&p.field))
        .collect();
    let (placed, _) = put::place(&mut doc, &pics);
    for p in placed {
        g.remove(&p);
    }
    for (f, runs) in rich.into_iter().filter(|r| names.contains(&r.0)) {
        if doc.rich(&f, &runs).unwrap_or(0) > 0 {
            g.remove(&f);
        }
    }
    for (f, l) in paras {
        if doc.para_lines(&f, &l).is_ok() {
            g.remove(&f);
        }
    }
    for (f, before) in drops {
        if doc.drop_paras(&f, before, false).unwrap_or(false) {
            g.remove(&f);
        }
    }
    let mut wf = BTreeMap::new();
    wind_fields(&wind, &mut wf);
    let winds: Vec<String> = (1..=18).map(|i| wf[&format!("{i}풍")].clone()).collect();
    // 하나도 못 받았으면 '-' 가 아니라 그렇게 — 표가 빨갛게 찍는다([`table::make`])
    let avg_t = rain
        .avg_text(start)
        .unwrap_or_else(|| climate::LOST_RAIN.into());
    for (f, head, v, last) in [
        (
            "표_강우",
            "강우(㎜)",
            rain.vals.clone(),
            format!("※ 누적 평균강우량{rain_by} : {avg_t}"),
        ),
        (
            "표_풍속",
            "풍속(m/s)",
            winds,
            wf["풍속순위"].replacen("※ 풍속순위", &format!("※ 풍속순위{wind_by}"), 1),
        ),
    ] {
        if !names.contains(f) {
            continue;
        }
        let t = match table::make(&mut doc, f, &sigun_grid(&v, head, &last)) {
            Ok(()) => BLANK.to_string(),
            Err(_) => "표를 만들지 못했습니다".into(),
        };
        g.insert(f.into(), t);
    }
    if !tide_peaks.is_empty()
        && let Err(e) = table::make(&mut doc, "조위현황", &crate::tide::grid(&tide_peaks))
    {
        jaenan_core::temps::push_note(format!("조위 표를 못 만듦 — {e}"));
    }
    if names.contains("회의결정") {
        if let Err(e) = table::make(&mut doc, "회의결정", &meeting_decision_grid()) {
            jaenan_core::temps::push_note(format!("결정사항 표를 못 만듦 — {e}"));
        }
        g.insert("회의결정".into(), BLANK.into());
    }
    let g: BTreeMap<String, String> = g.into_iter().filter(|(k, _)| names.contains(k)).collect();
    fill_text(&mut doc, &g)?;
    // 조판 — 끝줄에 한두 글자만 넘어간 문단은 자간 · 장평으로 한 줄 덜(전역 설정 한도, 사용자 2026-12-15)
    let (r, s) = a.fit.unwrap_or(crate::FIT_DEFAULT);
    if let Err(e) = doc.squeeze_widows(r, s) {
        jaenan_core::temps::push_note(format!("끝줄 끌어올리기 못 함 — {e}"));
    }
    std::fs::write(out, doc.export_hwpx()?).map_err(|e| e.to_string())?;
    Ok(basis)
}

#[cfg(test)]
mod wx_tests {
    use super::*;

    fn ai(t: &BTreeMap<String, String>) -> Option<BTreeMap<String, String>> {
        let mut o = t.clone();
        o.insert("d1".into(), "AI 글".into());
        o.insert(
            "prc".into(),
            "* 예상 강수량- 부산: 10mm, 경상남도: 5~30mm".into(),
        );
        Some(o)
    }

    #[test]
    fn 회의_기상_글은_규칙_다음_ai() {
        let mut g = BTreeMap::new();
        g.insert(
            "종합".into(),
            "오늘 오전까지 울산 가끔 비, 부산, 경상남도 빗방울.".into(),
        );
        g.insert("기상전망1".into(), "대체로 흐림".into());
        g.insert("기상전망2".into(), "-".into());
        g.insert(
            "예상강수량".into(),
            "* 예상 강수량- 부산: 10mm, 경상남도: 5~30mm".into(),
        );
        let mut r = g.clone();
        wx_polish(&mut r, None);
        assert_eq!(r["종합"], "오늘 오전까지 도내 빗방울.");
        assert!(!r["예상강수량"].contains("부산"));
        assert_eq!(r["기상전망2"], "-");
        wx_polish(&mut g, Some(ai));
        assert_eq!(g["기상전망1"], "AI 글");
        assert!(!g["예상강수량"].contains("부산"));
        assert_eq!(g["기상전망2"], "-");
    }
}
