//! 경남 기상특보 — 기상청 `wrn_now_data` 원문 읽기(받기는 부르는 쪽).
//!
//! - [`items`]: 오른쪽 칸 특보 목록 — 파이썬 `weather_report_generator.get_weather_alerts` + webui Api.alerts
//! - [`report_text`]: 기상 · 일일상황보고 [특보] 칸 글 — 파이썬 `kma_data_processor.get_gyeongnam_weather_alerts`
//!   (process_weather_alert_data · create_weather_alert_pivot_and_text · kma_alerts._pending_runs · _alert_region_runs)
//!
//! 경남만: 육상(상위구역 경상남도 · 세분화 군) + 해상(남해동부전해상 · 남해동부앞바다, 부산 · 전남 빼고). 강원 고성 빼기.
//! ⚠️ 상향 예고(CMD=변경 + 미래 발효)로 응답에서 사라진 '지금 발효 중' 행은 [`pending`] 시각을 다시 물어 [`restore`] 로 되살린다
//!    (2026-08-20 폭염 오독). 받기가 부르는 쪽이라, 그 두 단계도 부르는 쪽이 이어 준다.

use crate::SIGUN;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const SEA: [&str; 5] = ["바다", "해상", "연안", "근해", "먼바다"];
const NO_SPLIT: [&str; 1] = ["고성"];
pub const NONE_TEXT: &str = "기상특보 없음";
/// '발효 예정' 안내 글자색(파랑) — kma_alerts.ALERT_PENDING_RGB (0, 90, 200)
pub const PENDING_RGB: &str = "#005ac8";

/// 칸 조각 글자 하나 — 서버판 rhwp_pictures `rich.runs` 의 [글자, 윗첨자, 색, 굵게]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub sup: bool,
    pub color: Option<String>,
    pub bold: bool,
    /// 특보 줄 끝 ' 해제 15일 밤(21~24)' — 보고서가 덧말 · 위첨자로 바꿀 수 있게 표시
    pub end: bool,
}
impl Run {
    pub fn plain(t: &str) -> Self {
        Run {
            text: t.to_string(),
            ..Default::default()
        }
    }
}
fn concat(rs: &[Run]) -> String {
    rs.iter().map(|r| r.text.as_str()).collect()
}
// 열: REG_UP(0) REG_UP_KO(1) REG_ID(2) REG_KO(3) TM_FC(4) TM_EF(5) WRN(6) LVL(7) CMD(8) ED_TM(9)
const UP: usize = 1;
const REG: usize = 3;
const TMFC: usize = 4;
const TMEF: usize = 5;
const WRN: usize = 6;
const LVL: usize = 7;
const CMD: usize = 8;
const ED: usize = 9;

fn strip_sigun(s: &str) -> String {
    s.replace(['시', '군'], "")
}
fn sea(s: &str) -> bool {
    SEA.iter().any(|k| s.contains(k))
}

/// 경남 대상 구역인가(파이썬 wrg.경남구역)
pub fn is_gn(up: &str, reg: &str) -> bool {
    let norm = strip_sigun(up);
    let land =
        up == "경상남도" || (SIGUN.contains(&norm.as_str()) && !NO_SPLIT.contains(&norm.as_str()));
    let sea = (up == "남해동부전해상" || up == "남해동부앞바다")
        && !reg.contains("부산")
        && !reg.contains("전남");
    land || sea
}

/// 세분화 구역 → 부모 시군(파이썬 wrg.시군으로). 해상 · 광역구역명은 그대로
pub fn sigun_of(up: &str, reg: &str) -> String {
    if sea(reg) {
        return reg.to_string();
    }
    let u = strip_sigun(up);
    if SIGUN.contains(&u.as_str()) {
        return u;
    }
    let base = strip_sigun(reg);
    if SIGUN.contains(&base.as_str()) {
        return base;
    }
    for sg in SIGUN {
        if base.starts_with(sg) || reg.starts_with(sg) {
            return sg.to_string();
        }
    }
    base
}

/// 원문 → 데이터 행(주석 · 빈 줄 빼고 '=' 가 있는 줄)
pub fn data_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && l.contains('='))
        .map(String::from)
        .collect()
}

fn cols(line: &str) -> Vec<String> {
    line.split(',').map(|x| x.trim().to_string()).collect()
}

/// 상향 예고로 사라진 현재 행을 되살릴 때 다시 물을 시각들 → {변경 발표 1분 전: {(구역, 특보명)}}
pub fn pending(lines: &[String], base: &str) -> BTreeMap<String, BTreeSet<(String, String)>> {
    let mut out: BTreeMap<String, BTreeSet<(String, String)>> = BTreeMap::new();
    for l in lines {
        let v = cols(l);
        if v.len() <= CMD || !is_gn(&v[UP], &v[REG]) {
            continue;
        }
        if v[CMD].contains("변경") && v[TMEF].as_str() > base {
            let Ok(t) = chrono::NaiveDateTime::parse_from_str(&v[TMFC], "%Y%m%d%H%M") else {
                continue;
            };
            let before = (t - chrono::Duration::minutes(1))
                .format("%Y%m%d%H%M")
                .to_string();
            out.entry(before)
                .or_default()
                .insert((v[REG].clone(), v[WRN].clone()));
        }
    }
    out
}

/// 그때 이미 발효 중이던 그 구역 · 그 특보 행만
pub fn restore(
    before_lines: &[String],
    keys: &BTreeSet<(String, String)>,
    base: &str,
) -> Vec<String> {
    before_lines
        .iter()
        .filter(|l| {
            let v = cols(l);
            v.len() > CMD
                && keys.contains(&(v[REG].clone(), v[WRN].clone()))
                && v[TMEF].as_str() <= base
        })
        .cloned()
        .collect()
}

/// 데이터 행 → 화면 목록 [{name, regions, warn}] (경보 먼저, 이름 차례)
pub fn items(lines: &[String]) -> Vec<Value> {
    let mut by: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for l in lines {
        let v = cols(l.trim_end_matches('='));
        if v.len() < 10 || !is_gn(&v[UP], &v[REG]) {
            continue;
        }
        by.entry(format!("{}{}", v[WRN], v[LVL]))
            .or_default()
            .insert(sigun_of(&v[UP], &v[REG]));
    }
    let mut out: Vec<(bool, String, Vec<String>)> = by
        .into_iter()
        .map(|(k, r)| (!k.contains("경보"), k, r.into_iter().collect()))
        .collect();
    out.sort();
    out.into_iter()
        .map(|(nw, name, regions)| json!({"name": name, "regions": regions, "warn": !nw}))
        .collect()
}

// ═══ [특보] 칸 글 ═══════════════════════════════════════════════════════

/// 그 시군의 세부구역들(SUBZONES) — 전부 들어 있으면 시군명만 쓴다(wrg.fold_subs_for)
fn subzone_count(sigun: &str) -> usize {
    match sigun {
        "합천" | "산청" => 3,
        "함양" | "거창" | "하동" => 2,
        _ => 0,
    }
}

/// ['북부','남부'] → '북·남부' (wrg.fold_subs)
fn fold_subs(subs: &[String]) -> String {
    let s: Vec<&String> = subs.iter().filter(|x| !x.is_empty()).collect();
    match s.len() {
        0 => String::new(),
        1 => s[0].clone(),
        _ if s
            .iter()
            .all(|x| x.ends_with('부') && x.chars().count() >= 2) =>
        {
            s.iter()
                .map(|x| x.trim_end_matches('부').to_string())
                .collect::<Vec<_>>()
                .join("·")
                + "부"
        }
        _ => s.iter().map(|x| x.as_str()).collect::<Vec<_>>().join("·"),
    }
}

/// 바깥(natural · 보고서)에서 쓰는 이름
pub fn fold_subs_for_pub(sigun: &str, subs: &[String]) -> String {
    fold_subs_for(sigun, subs)
}

fn fold_subs_for(sigun: &str, subs: &[String]) -> String {
    let n = subzone_count(sigun);
    let uniq: BTreeSet<&String> = subs.iter().filter(|x| !x.is_empty()).collect();
    if n > 0 && uniq.len() >= n {
        String::new()
    } else {
        fold_subs(subs)
    }
}

/// 특보 지역 → 조각 [(글자, 윗첨자)]. 같은 시군의 세부구역은 시군명 한 번 + 세부만 윗첨자(kma_alerts._alert_region_runs)
fn region_runs(siguns: &[String], regions: &[String]) -> Vec<Run> {
    let mut order: Vec<String> = vec![];
    let mut buckets: HashMap<String, Vec<String>> = HashMap::new();
    for (sg, rg) in siguns.iter().zip(regions) {
        let (key, sub) = if !sg.is_empty() && rg.starts_with(sg.as_str()) && rg.len() > sg.len() {
            (sg.clone(), rg[sg.len()..].to_string())
        } else {
            (
                if rg.is_empty() {
                    sg.clone()
                } else {
                    rg.clone()
                },
                String::new(),
            )
        };
        if !buckets.contains_key(&key) {
            buckets.insert(key.clone(), vec![]);
            order.push(key.clone());
        }
        if !sub.is_empty() {
            buckets.get_mut(&key).unwrap().push(sub);
        }
    }
    let mut out = vec![];
    for (i, k) in order.iter().enumerate() {
        if i > 0 {
            out.push(Run::plain(", "));
        }
        out.push(Run::plain(k));
        let f = fold_subs_for(k, &buckets[k]);
        if !f.is_empty() {
            out.push(Run {
                text: f,
                sup: true,
                ..Default::default()
            });
        }
    }
    out
}

/// '폭염중대경보' → ('폭염', 3) — 꼬리는 긴 것부터(kma_alerts._종류등급)
fn kind_level(lvlwrn: &str) -> (String, u8) {
    for (tail, n) in [
        ("중대경보", 3),
        ("주의보", 1),
        ("경보", 2),
        ("주의", 1),
        ("예비", 0),
    ] {
        if let Some(k) = lvlwrn.strip_suffix(tail) {
            return (k.to_string(), n);
        }
    }
    (lvlwrn.to_string(), 0)
}

/// 정렬용 레벨(심각한 것 먼저) — wrg.alert_level_rank(parse_alert_type 의 접미사 차례)
fn level_rank(a: &str) -> u8 {
    for suf in ["중대경보", "주의보", "경보", "중대", "주의", "경"] {
        if a.ends_with(suf) {
            return if suf.contains("중대") {
                0
            } else if suf.contains("주의") {
                2
            } else {
                1
            };
        }
    }
    3
}
fn base_name(a: &str) -> String {
    for suf in ["중대경보", "주의보", "경보", "중대", "주의", "경"] {
        if let Some(k) = a.strip_suffix(suf) {
            return k.to_string();
        }
    }
    a.to_string()
}
/// 같은 종류끼리 묶어 — 그 종류의 가장 심각한 레벨 먼저, 같으면 기상청 관례(WRN_CODES) → 이름 → 레벨(wrg.sort_alert_types)
fn sort_key(all: &[String], a: &str) -> (u8, usize, String, u8) {
    const CONV: [&str; 12] = [
        "강풍",
        "호우",
        "한파",
        "건조",
        "해일",
        "지진해일",
        "풍랑",
        "태풍",
        "대설",
        "황사",
        "폭염",
        "안개",
    ];
    let nm = base_name(a);
    let best = all
        .iter()
        .filter(|x| base_name(x) == nm)
        .map(|x| level_rank(x))
        .min()
        .unwrap_or(9);
    (
        best,
        CONV.iter().position(|x| *x == nm).unwrap_or(999),
        nm,
        level_rank(a),
    )
}

/// 특보 이름들을 같은 종류끼리 묶어 차례로(wrg.sort_alert_types)
pub fn sort_alert_types(v: &[String]) -> Vec<String> {
    let mut o = v.to_vec();
    o.sort_by_key(|a| sort_key(v, a));
    o
}

/// 'YYYYMMDDHHMM' → '8/2 11시'(분이 있으면 '8/2 11:30'). 예비특보 시간대 코드면 '8/6 새벽(00~06시)'
fn fmt_ef(s: &str) -> String {
    if s.len() < 12 || !s[..12].chars().all(|c| c.is_ascii_digit()) {
        return String::new();
    }
    let n = |a: usize, b: usize| s[a..b].parse::<u32>().unwrap_or(0);
    let (mm, dd, hh, mi) = (n(4, 6), n(6, 8), n(8, 10), n(10, 12));
    let prelim = match &s[8..12] {
        "0259" => Some("새벽(00~03시)"),
        "0559" => Some("새벽(03~06시)"),
        "0859" => Some("아침(06~09시)"),
        "1159" => Some("오전(09~12시)"),
        "1459" => Some("낮(12~15시)"),
        "1759" => Some("늦은 오후(15~18시)"),
        "2059" => Some("저녁(18~21시)"),
        "2359" => Some("밤(21~24시)"),
        "1158" => Some("오전(06~12시)"),
        "1758" | "1458" => Some("오후(12~18시)"),
        "0558" => Some("새벽(00~06시)"),
        "2358" => Some("밤(18~24시)"),
        _ => None,
    };
    match prelim {
        Some(p) => format!("{mm}/{dd} {p}"),
        None if mi == 0 => format!("{mm}/{dd} {hh}시"),
        None => format!("{mm}/{dd} {hh}:{mi:02}"),
    }
}

#[derive(Clone)]
struct Row {
    cleaned: String,
    base: String,
    is_sea: bool,
    lvlwrn: String,
    ed: String,
    tm_ef: String,
}

/// 특보 칸 옵션 — 파이썬 kp.ALERT_VALID_ONLY · wrg.ALERT_SOON_HOURS · wrg.SHOW_PLACES(전체설정) · kp.alert_pre(보고서 옵션)
#[derive(Clone, Copy, Debug)]
pub struct TextOpts {
    pub valid_only: bool,
    pub soon_hours: i64,
    pub show_places: bool,
    /// 예비특보 포함(보고서 옵션 `alert_pre_weather` · `alert_pre_daily`, 보고서 기본 켬 — 이 구조체 기본만 끔) — 켜면 예비특보를 특보와 같은 꼴의
    /// 제 줄(`<호우예비특보2개시군> 김해, 양산 예상 8/16 오후(12~18시)`)로 특보 줄들 아래에. 끄면 예비특보 줄은 없다
    pub pre: bool,
    /// 지역 축약(`hwp_alert_compact` · 서버 `alert_compact` + `alert_compact_n`) — `Some(n)` 이면 육상 특보에서 빠진 구역이
    /// n개 이하일 때 '전 시군 (제외 : 함양^서북부^, 거창^북부^)'로 적는다(kp._maybe_compact_regions). `None` = 끔
    pub compact: Option<usize>,
    /// 특보는 지금 시각으로 묻고 가른다(보고서 기준 일시 말고) — 일일상황보고는 기온 · 강수만 06시, 특보는 만드는 때(사용자 2026-12-16)
    pub now: bool,
}
impl Default for TextOpts {
    fn default() -> Self {
        Self {
            valid_only: true,
            soon_hours: 0,
            show_places: true,
            pre: false,
            compact: None,
            now: false,
        }
    }
}

/// 세분화 시군의 세부구역(wrg.SUBZONES) — 축약의 '전 시군' 기준
const SUBZONES: [(&str, &[&str]); 5] = [
    ("합천", &["합천서북부", "합천중부", "합천남부"]),
    ("산청", &["산청북부", "산청서남부", "산청동남부"]),
    ("함양", &["함양중부", "함양서북부"]),
    ("거창", &["거창북부", "거창남부"]),
    ("하동", &["하동북부", "하동남부"]),
];

/// 경남 육상 특보구역 전체(세분화 반영 25곳, 관제 차례) — main._land_universe
pub fn land_universe() -> Vec<String> {
    SIGUN
        .iter()
        .flat_map(|c| match SUBZONES.iter().find(|s| s.0 == *c) {
            Some((_, subs)) => subs.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            None => vec![c.to_string()],
        })
        .collect()
}

/// '합천북부' → '합천'(kma_alerts._sigun_of). 맞는 시군이 없으면 그대로
fn sigun_prefix(region: &str) -> String {
    SIGUN
        .iter()
        .find(|c| region.starts_with(*c))
        .map(|c| c.to_string())
        .unwrap_or_else(|| region.to_string())
}

/// 지역 축약 — 빠진 구역이 `threshold` 개 이하면 '전 시군 (제외 : …)' 조각, 아니면 None(원래 나열 그대로).
/// 해상 특보 · 축약 끔은 부르는 쪽이 거른다(kp._maybe_compact_regions)
fn compact_runs(regions: &[String], threshold: usize) -> Option<Vec<Run>> {
    let have: BTreeSet<&str> = regions.iter().map(String::as_str).collect();
    let excluded: Vec<String> = land_universe()
        .into_iter()
        .filter(|u| !have.contains(u.as_str()))
        .collect();
    if have.is_empty() || excluded.len() > threshold {
        return None;
    }
    let mut runs = vec![Run::plain("전 시군")];
    if !excluded.is_empty() {
        let sg: Vec<String> = excluded.iter().map(|u| sigun_prefix(u)).collect();
        runs.push(Run::plain(" (제외 : "));
        runs.extend(region_runs(&sg, &excluded));
        runs.push(Run::plain(")"));
    }
    Some(runs)
}

/// 예비특보 행인가(LVL '예비' → LVLWRN '호우예비')
fn is_pre(lvlwrn: &str) -> bool {
    lvlwrn.ends_with("예비")
}

/// 예비특보 줄들 — (특보 종류, 예상 시간대)마다 한 줄, 특보 줄과 같은 꼴(머리 굵게 · 집계 윗첨자) + ' 예상 <시간대>'.
/// 머리를 '호우예비특보'로 적어 발표된 특보와 헷갈리지 않게
fn pre_lines(rows: &[Row], show_places: bool) -> Vec<Vec<Run>> {
    const CONV: [&str; 12] = [
        "강풍",
        "호우",
        "한파",
        "건조",
        "해일",
        "지진해일",
        "풍랑",
        "태풍",
        "대설",
        "황사",
        "폭염",
        "안개",
    ];
    let mut groups: BTreeMap<(usize, String, String), Vec<&Row>> = BTreeMap::new();
    for r in rows {
        let kind = kind_level(&r.lvlwrn).0;
        let ef: String = r.tm_ef.trim().chars().take(12).collect();
        groups
            .entry((
                CONV.iter().position(|x| *x == kind).unwrap_or(999),
                kind,
                ef,
            ))
            .or_default()
            .push(r);
    }
    let bold = |t: String, sup: bool| Run {
        text: t,
        sup,
        color: None,
        bold: true,
        end: false,
    };
    groups
        .into_iter()
        .map(|((_, kind, ef), rs)| {
            let n_places = rs.len();
            let n_sigun = rs.iter().map(|r| &r.base).collect::<BTreeSet<_>>().len();
            let is_sea = rs.iter().any(|r| r.is_sea);
            let cnt = count_label(
                if is_sea { 0 } else { n_sigun },
                n_places,
                is_sea,
                show_places,
            );
            let sg: Vec<String> = rs.iter().map(|r| r.base.clone()).collect();
            let rg: Vec<String> = rs.iter().map(|r| r.cleaned.clone()).collect();
            let mut line = vec![
                bold(format!("<{kind}예비특보"), false),
                bold(cnt, true),
                bold(">".into(), false),
                Run::plain(" "),
            ];
            line.extend(region_runs(&sg, &rg));
            let when = fmt_ef(&ef);
            if !when.is_empty() {
                line.push(Run::plain(&format!(" 예상 {when}")));
            }
            line
        })
        .collect()
}

fn count_label(n_sigun: usize, n_places: usize, is_sea: bool, show_places: bool) -> String {
    if is_sea || n_sigun == 0 {
        format!("{n_places}개소")
    } else if n_sigun == n_places || !show_places {
        format!("{n_sigun}개시군")
    } else {
        format!("{n_sigun}개시군 {n_places}개소")
    }
}

/// [특보] 칸 글 — 특보마다 한 줄(CRLF), 발효 예정 · 예상 안내는 그 특보 아래(LF). 없으면 '기상특보 없음'.
/// `lines` 는 받은 원문의 데이터 행(복원한 행까지 이어 붙인 것), `base_tm` 은 보고서 기준 일시
pub fn report_text(lines: &[String], base_tm: &str, o: TextOpts) -> String {
    let rl = report_lines(lines, base_tm, o);
    if rl.is_empty() {
        NONE_TEXT.into()
    } else {
        rl.iter()
            .map(|l| concat(l))
            .collect::<Vec<_>>()
            .join("\r\n")
    }
}

/// [특보] 칸 줄별 조각(파이썬 특보_runs_lines) — 머리 '<호우경보' 굵게 · 집계 윗첨자 굵게 · 세부구역 윗첨자 · 예정 안내 파랑.
/// 특보가 없으면 빈 목록
pub fn report_lines(lines: &[String], base_tm: &str, o: TextOpts) -> Vec<Vec<Run>> {
    report_lines_for(lines, base_tm, o, false)
}

// 일일상황보고의 풍랑주의보는 해제 시각이 달라도 제목을 한 번만 쓴다.
// 해역 셋이 실제로 모두 있을 때만 먼바다 이름을 줄인다.
fn daily_wave(rs: &[Row]) -> (Vec<Run>, String) {
    const OFFSHORE: [(&str, &str); 3] = [
        ("남해동부안쪽먼바다", "안쪽"),
        ("남해동부중간먼바다", "중간"),
        ("남해동부바깥먼바다", "바깥"),
    ];
    let rank = |name: &str| OFFSHORE.iter().position(|&(area, _)| area == name);
    let mut areas: Vec<_> = rs.iter().map(|r| r.cleaned.as_str()).collect();
    areas.sort_by_key(|name| rank(name).unwrap_or(OFFSHORE.len()));
    areas.dedup();
    let compact = OFFSHORE.iter().all(|(name, _)| areas.contains(name));
    let mut times: Vec<(&str, Vec<&str>)> = vec![];
    for &name in &areas {
        let label = match rank(name) {
            Some(i) => OFFSHORE[i].1,
            _ => name,
        };
        for r in rs.iter().filter(|r| r.cleaned == name) {
            let end = r.ed.trim();
            if let Some((_, group)) = times.iter_mut().find(|(t, _)| *t == end) {
                group.push(label);
            } else {
                times.push((end, vec![label]));
            }
        }
    }
    if compact {
        areas.splice(..OFFSHORE.len(), ["남해동부먼바다(안쪽,중간,바깥)"]);
    }
    let end = if times.len() == 1 {
        times[0].0.to_string()
    } else {
        times
            .iter()
            .map(|(time, names)| {
                // 해제 덧말이 길어지지 않게 '17일 늦은 오후(15시~18시)'는 '17일 15~18시'로.
                let short = time.split_once("일 ").and_then(|(date, part)| {
                    let (_, range) = part.strip_suffix(')')?.rsplit_once('(')?;
                    let (from, to) = range.split_once('~')?;
                    let from = from.trim_end_matches('시');
                    let to = to.trim_end_matches('시');
                    (from.parse::<u8>().is_ok() && to.parse::<u8>().is_ok())
                        .then(|| format!("{date}일 {from}~{to}시"))
                });
                let time =
                    short
                        .as_deref()
                        .unwrap_or(if time.is_empty() { "미정" } else { time });
                format!("{} {time}", names.join("·"))
            })
            .collect::<Vec<_>>()
            .join(" / ")
    };
    (vec![Run::plain(&areas.join(", "))], end)
}

fn report_lines_for(lines: &[String], base_tm: &str, o: TextOpts, daily: bool) -> Vec<Vec<Run>> {
    if lines.is_empty() {
        return vec![];
    }
    let ncol = cols(lines[0].trim_end_matches('=')).len();
    let mut rows: Vec<(usize, usize, String, Row)> = vec![];
    for l in lines {
        let v = cols(l.trim_end_matches('='));
        if v.len() != ncol || v.len() < 10 || !is_gn(&v[UP], &v[REG]) {
            continue;
        }
        let (up, reg) = (&v[UP], &v[REG]);
        let clean = |n: &str| {
            if sea(n) {
                n.to_string()
            } else {
                strip_sigun(n)
            }
        };
        let base = if sea(reg) || sea(up) {
            if sea(up) { up.clone() } else { reg.clone() }
        } else if up == "경상남도" || up == "남해동부전해상" {
            clean(reg)
        } else {
            clean(up)
        };
        let cleaned = if NO_SPLIT.contains(&base.as_str()) {
            base.clone()
        } else {
            clean(reg)
        };
        let key = SIGUN
            .iter()
            .position(|s| *s == base)
            .map(|i| (0, i))
            .unwrap_or((1, 999));
        rows.push((
            key.0,
            key.1,
            reg.clone(),
            Row {
                cleaned,
                base,
                is_sea: sea(reg),
                lvlwrn: format!("{}{}", v[WRN], v[LVL]),
                ed: v[ED].clone(),
                tm_ef: v[TMEF].clone(),
            },
        ));
    }
    if rows.is_empty() {
        return vec![];
    }
    rows.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    let mut seen = BTreeSet::new();
    let rows: Vec<Row> = rows
        .into_iter()
        .map(|x| x.3)
        .filter(|r| seen.insert((r.cleaned.clone(), r.lvlwrn.clone(), r.ed.clone())))
        .collect();
    // 예비 행은 늘 발효 중 · 예정 가르기에서 뺀다 — 예비특보 포함이면 제 줄로, 끄면 아예 넣지 않는다
    // (2026-12-08 사용자 결정. 예전엔 '<호우예비> 발효 중 없음 ※ … 예상' 줄로 섞여 들어갔다)
    let (pre, rows): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| is_pre(&r.lvlwrn));
    let pre = if o.pre {
        pre_lines(&pre, o.show_places)
    } else {
        vec![]
    };
    // 발효 중 / 발효 예정(기준 일시 + 곧 발효 시간 뒤)
    let cutoff = if o.soon_hours > 0 {
        chrono::NaiveDateTime::parse_from_str(base_tm, "%Y%m%d%H%M")
            .map(|t| {
                (t + chrono::Duration::hours(o.soon_hours))
                    .format("%Y%m%d%H%M")
                    .to_string()
            })
            .unwrap_or_else(|_| base_tm.into())
    } else {
        base_tm.to_string()
    };
    let (active, pend): (Vec<Row>, Vec<Row>) = if o.valid_only {
        rows.into_iter().partition(|r| {
            let ef: String = r.tm_ef.trim().chars().take(12).collect();
            !(!ef.is_empty() && ef.chars().all(|c| c.is_ascii_digit()) && ef > cutoff)
        })
    } else {
        (rows, vec![])
    };
    if active.is_empty() && pend.is_empty() {
        // 발표된 특보가 없으면 '기상특보 없음' 을 먼저 적고 예비특보 줄을 — 예비만 있어도 특보가 있는 것처럼 읽히지 않게.
        // 발효 예정 특보가 있으면 아래 '<풍랑주의> 발효 중 없음 ※ … 발효 예정' 줄로 간다(예전엔 발효 중이 없으면 예정도 버렸다, 사용자 2026-12-16)
        return if pre.is_empty() {
            vec![]
        } else {
            std::iter::once(vec![Run::plain(NONE_TEXT)])
                .chain(pre)
                .collect()
        };
    }
    // 묶음 — (group_key, LVLWRN, ED_TM) 차례(pandas groupby 정렬) 뒤 특보 차례로
    let mut groups: BTreeMap<(String, String, String), Vec<Row>> = BTreeMap::new();
    let merge_wave = |name: &str| daily && matches!(name, "풍랑주의" | "풍랑주의보");
    for r in &active {
        let end = if merge_wave(&r.lvlwrn) { "" } else { &r.ed };
        let gk = if end.is_empty() {
            r.lvlwrn.clone()
        } else {
            format!("{}_{}", r.lvlwrn, r.ed)
        };
        groups
            .entry((gk, r.lvlwrn.clone(), end.to_string()))
            .or_default()
            .push(r.clone());
    }
    let names: Vec<String> = groups.keys().map(|k| k.1.clone()).collect();
    let mut gs: Vec<((String, String, String), Vec<Row>)> = groups.into_iter().collect();
    let mut order: Vec<String> = names.clone();
    order.sort_by_key(|a| sort_key(&names, a));
    let ord = |a: &str| order.iter().position(|x| x == a).unwrap_or(999);
    gs.sort_by(|a, b| (ord(&a.0.1), &a.0.2).cmp(&(ord(&b.0.1), &b.0.2)));
    // 발효 예정 안내 — {특보명: 글}
    let cur: HashMap<(String, String), u8> = active.iter().fold(HashMap::new(), |mut m, r| {
        let (k, n) = kind_level(&r.lvlwrn);
        if !r.cleaned.trim().is_empty() && n > 0 {
            let e = m.entry((k, r.cleaned.trim().to_string())).or_insert(0);
            *e = (*e).max(n);
        }
        m
    });
    let mut pend_text: BTreeMap<String, Vec<Run>> = BTreeMap::new();
    let mut by_name: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    for r in &pend {
        by_name.entry(r.lvlwrn.clone()).or_default().push(r.clone());
    }
    for (lvlwrn, rs) in by_name {
        let prelim = lvlwrn.contains("예비");
        let (kind, lvl) = kind_level(&lvlwrn);
        let mut by_ef: BTreeMap<String, Vec<Row>> = BTreeMap::new();
        for r in rs {
            by_ef
                .entry(r.tm_ef.chars().take(12).collect())
                .or_default()
                .push(r);
        }
        let mut parts: Vec<Run> = vec![];
        let blue = |t: String, sup: bool| Run {
            text: t,
            sup,
            color: Some(PENDING_RGB.into()),
            bold: false,
            end: false,
        };
        for (ef, rs) in by_ef {
            let mut branch: [(&str, Vec<Row>); 3] =
                [("격상", vec![]), ("완화", vec![]), ("신규", vec![])];
            for r in rs {
                let now = cur
                    .get(&(kind.clone(), r.cleaned.trim().to_string()))
                    .copied()
                    .unwrap_or(0);
                let i = if prelim || lvl == 0 || now == 0 || now == lvl {
                    2
                } else if lvl > now {
                    0
                } else {
                    1
                };
                branch[i].1.push(r);
            }
            for (name, rs) in branch {
                if rs.is_empty() {
                    continue;
                }
                let word = if prelim {
                    "예상".to_string()
                } else if name == "신규" {
                    "발효 예정".to_string()
                } else {
                    format!("{name} 예정")
                };
                let sg: Vec<String> = rs.iter().map(|r| r.base.clone()).collect();
                let rg: Vec<String> = rs.iter().map(|r| r.cleaned.clone()).collect();
                if !parts.is_empty() {
                    parts.push(blue(" / ".into(), false));
                }
                parts.push(blue(format!("※ {} {word} : ", fmt_ef(&ef)), false));
                parts.extend(
                    region_runs(&sg, &rg)
                        .into_iter()
                        .map(|r| blue(r.text, r.sup)),
                );
            }
        }
        pend_text.insert(lvlwrn, parts);
    }
    let mut out: Vec<Vec<Run>> = vec![];
    let mut used = BTreeSet::new();
    let bold = |t: String, sup: bool| Run {
        text: t,
        sup,
        color: None,
        bold: true,
        end: false,
    };
    for ((_, lvlwrn, ed), rs) in gs {
        let n_places = rs.iter().map(|r| &r.cleaned).collect::<BTreeSet<_>>().len();
        let n_sigun = rs.iter().map(|r| &r.base).collect::<BTreeSet<_>>().len();
        let is_sea = rs.iter().any(|r| r.is_sea);
        let cnt = count_label(
            if is_sea { 0 } else { n_sigun },
            n_places,
            is_sea,
            o.show_places,
        );
        let sg: Vec<String> = rs.iter().map(|r| r.base.clone()).collect();
        let rg: Vec<String> = rs.iter().map(|r| r.cleaned.clone()).collect();
        let mut line = vec![
            bold(format!("<{lvlwrn}"), false),
            bold(cnt, true),
            bold(">".into(), false),
            Run::plain(" "),
        ];
        let (areas, ed) = if merge_wave(&lvlwrn) {
            daily_wave(&rs)
        } else {
            let folded = o
                .compact
                .filter(|_| !is_sea)
                .and_then(|n| compact_runs(&rg, n));
            (folded.unwrap_or_else(|| region_runs(&sg, &rg)), ed)
        };
        line.extend(areas);
        if !ed.is_empty() {
            line.push(Run {
                end: true,
                ..Run::plain(&format!(
                    " 해제 {}",
                    ed.replace("시~", "~").replace("시)", ")")
                ))
            });
        }
        if let Some(p) = pend_text.get(&lvlwrn).filter(|p| !p.is_empty())
            && !used.contains(&lvlwrn)
        {
            line.push(Run::plain("\n"));
            line.extend(p.iter().cloned());
        }
        used.insert(lvlwrn);
        out.push(line);
    }
    for (lvlwrn, p) in &pend_text {
        if !used.contains(lvlwrn) {
            // '<풍랑주의' 를 제 조각으로 — 보고서가 특보 이름을 끝까지('<풍랑주의보') 적는다
            let mut line = vec![
                Run::plain(&format!("<{lvlwrn}")),
                Run::plain("> 발효 중 없음"),
                Run::plain("\n"),
            ];
            line.extend(p.iter().cloned());
            out.push(line);
        }
    }
    out.extend(pre);
    out
}

/// 보고서 [특보] 칸 — 원문을 받아(보고서 기준 일시가 '지금' 뒤면 지금 것) 복원 · 글까지
pub fn fill(ctx: &mut crate::Ctx, v: &mut crate::Values, o: TextOpts) -> Vec<Vec<Run>> {
    let now = ctx.now.format("%Y%m%d%H%M").to_string();
    let tm: String = if o.now {
        now.clone()
    } else {
        ctx.tm.chars().take(12).collect()
    };
    let q = if tm >= now { String::new() } else { tm.clone() };
    let url = |t: &str| {
        format!(
            "{}/api/typ01/url/wrn_now_data.php?fe=f&tm={t}&disp=0&help=0&authKey=",
            crate::kma::HOST
        )
    };
    let Some(text) = crate::kma::get_text(ctx.fetch, &url(&q)) else {
        v.insert("특보".into(), "none".into());
        return vec![];
    };
    let mut lines = data_lines(&text);
    let base = if q.is_empty() { now } else { q };
    for (before, keys) in pending(&lines, &base) {
        if let Some(t) = crate::kma::get_text(ctx.fetch, &url(&before)) {
            lines.extend(restore(&data_lines(&t), &keys, &base));
        }
    }
    let rl = report_lines_for(&lines, &tm, o, ctx.kind == crate::Kind::Daily);
    v.insert(
        "특보".into(),
        if rl.is_empty() {
            NONE_TEXT.into()
        } else {
            rl.iter()
                .map(|l| concat(l))
                .collect::<Vec<_>>()
                .join("\r\n")
        },
    );
    rl
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn 일일_풍랑주의보_해역별_해제시각() {
        let row = |area: &str, end: &str| {
            format!(
                "L0,남해동부전해상,X,남해동부{area}먼바다,202612160500,202612160700,풍랑,주의,발표,{end},="
            )
        };
        let daily =
            |lines: &[String]| report_lines_for(lines, "202612170600", TextOpts::default(), true);
        let night = "17일 밤(21시~24시)";
        let mut lines = vec![
            row("바깥", night),
            row("중간", night),
            row("안쪽", "17일 늦은 오후(15시~18시)"),
            row("바깥", night),
        ];
        let result = daily(&lines);
        assert_eq!(result.len(), 1);
        assert_eq!(
            concat(&result[0]),
            "<풍랑주의3개소> 남해동부먼바다(안쪽,중간,바깥) 해제 안쪽 17일 15~18시 / 중간·바깥 17일 21~24시"
        );
        assert_eq!(
            report_lines(&lines, "202612170600", TextOpts::default()).len(),
            2
        );
        lines[2] = row("안쪽", night);
        assert_eq!(
            concat(&daily(&lines)[0]),
            "<풍랑주의3개소> 남해동부먼바다(안쪽,중간,바깥) 해제 17일 밤(21~24)"
        );
        lines[2] = row("안쪽", "18일 새벽(00~03)");
        assert!(concat(&daily(&lines)[0]).ends_with("안쪽 18일 00~03시 / 중간·바깥 17일 21~24시"));
        lines[2] = row("안쪽", "");
        assert!(concat(&daily(&lines)[0]).contains("안쪽 미정"));
        lines.truncate(2);
        assert_eq!(
            concat(&daily(&lines)[0]),
            "<풍랑주의2개소> 남해동부중간먼바다, 남해동부바깥먼바다 해제 17일 밤(21~24)"
        );
    }

    /// 저장본 원문 24개 — 목록 · [특보] 칸 글 모두 파이썬과 같다(golden/alerts, tools/golden_alerts.py)
    #[test]
    fn 발효_중이_없어도_발효_예정_특보는_적는다() {
        let all = vec![
            "L0,남해동부전해상,X,남해동부바깥먼바다,202612160500,202612160700,풍랑,주의,발표,,="
                .to_string(),
        ];
        let t = report_text(&all, "202612160600", TextOpts::default());
        assert!(t.contains("<풍랑주의> 발효 중 없음"), "{t}");
        assert!(t.contains("발효 예정"), "{t}");
        // 발효 시각이 지나면 발효 중으로
        let t = report_text(&all, "202612160700", TextOpts::default());
        assert!(t.starts_with("<풍랑주의"), "{t}");
        assert!(!t.contains("발효 중 없음"), "{t}");
    }

    #[test]
    fn golden_matches_python() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../golden/alerts");
        let exp: Value =
            serde_json::from_slice(&std::fs::read(dir.join("expected.json")).unwrap()).unwrap();
        let mut n = 0;
        for (name, e) in exp.as_object().unwrap() {
            let text = std::fs::read_to_string(dir.join(name)).unwrap();
            let lines = data_lines(&text);
            assert_eq!(json!(items(&lines)), e["items"], "{name} 목록");
            assert_eq!(
                report_text(&lines, e["tm"].as_str().unwrap(), TextOpts::default()),
                e["특보"].as_str().unwrap(),
                "{name} 특보 칸"
            );
            let runs: Vec<Vec<Value>> =
                report_lines(&lines, e["tm"].as_str().unwrap(), TextOpts::default())
                    .iter()
                    .map(|l| {
                        l.iter()
                            .map(|r| json!([r.text, r.sup, r.color, r.bold]))
                            .collect()
                    })
                    .collect();
            assert_eq!(
                json!(runs),
                e["특보조각"],
                "{name} 특보 조각(윗첨자 · 굵게 · 색)"
            );
            n += 1;
        }
        assert!(n >= 20, "기준 자료 {n}개");
    }

    #[test]
    fn zones() {
        assert!(is_gn("경상남도", "창원시"));
        assert!(is_gn("합천군", "합천군중부"));
        assert!(!is_gn("고성군", "고성군평지")); // 강원 고성
        assert!(is_gn("남해동부앞바다", "거제시동부앞바다"));
        assert!(!is_gn("남해동부앞바다", "부산앞바다"));
        assert_eq!(sigun_of("합천군", "합천군중부"), "합천");
        assert_eq!(fold_subs(&["북부".into(), "남부".into()]), "북·남부");
        assert_eq!(fmt_ef("202608060558"), "8/6 새벽(00~06시)");
        assert_eq!(fmt_ef("202608021130"), "8/2 11:30");
    }

    /// 상향 예고 복원 — 지금 응답엔 내일 경보 예고(변경)만 있고, 발표 1분 전 응답의 주의보(이미 발효)를 되살린다
    #[test]
    fn backfill_upgrade_notice() {
        let now =
            vec!["L1,경상남도,L11,창원시,202608201600,202608211000,폭염,경보,변경,0,=".to_string()];
        let p = pending(&now, "202608201700");
        assert_eq!(p.keys().collect::<Vec<_>>(), vec!["202608201559"]);
        let before = vec![
            "L1,경상남도,L11,창원시,202608190500,202608191000,폭염,주의,발표,0,=".to_string(),
            "L1,경상남도,L12,진주시,202608190500,202608191000,폭염,주의,발표,0,=".to_string(),
        ];
        let add = restore(&before, &p["202608201559"], "202608201700");
        assert_eq!(add.len(), 1);
        let mut all = now.clone();
        all.extend(add);
        let names: Vec<String> = items(&all)
            .iter()
            .map(|i| i["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(names, vec!["폭염경보", "폭염주의"]);
    }

    /// 지역 축약 — 빠진 구역이 n개 이하면 '전 시군 (제외 : …)'(세부구역 윗첨자), 넘으면 · 해상 · 끔이면 나열 그대로
    #[test]
    fn compact_option() {
        let row = |reg: &str, wrn: &str| {
            format!("L0,경상남도,X,{reg},202608161130,202608161000,{wrn},주의,발표,,=")
        };
        let sub = |up: &str, reg: &str| {
            format!("L0,{up},X,{reg},202608161130,202608161000,호우,주의,발표,,=")
        };
        let mut all: Vec<String> = SIGUN
            .iter()
            .filter(|c| SUBZONES.iter().all(|s| s.0 != **c))
            .map(|c| row(&format!("{c}시"), "호우"))
            .collect();
        for (c, subs) in SUBZONES {
            for s in subs {
                if *s != "함양서북부" && *s != "거창북부" {
                    all.push(sub(&format!("{c}군"), s));
                }
            }
        }
        all.push(row("남해동부바깥먼바다", "풍랑").replace("경상남도", "남해동부전해상"));
        let tm = "202608161249";
        let on = |n| TextOpts {
            compact: Some(n),
            ..TextOpts::default()
        };
        let t = report_text(&all, tm, on(5));
        assert!(
            t.starts_with("<호우주의18개시군 23개소> 전 시군 (제외 : 함양서북부, 거창북부)"),
            "{t}"
        );
        assert!(t.contains("<풍랑주의1개소> 남해동부바깥먼바다"), "{t}");
        let rl = report_lines(&all, tm, on(5));
        let sups: Vec<&str> = rl[0]
            .iter()
            .filter(|r| r.sup)
            .map(|r| r.text.as_str())
            .collect();
        assert_eq!(sups, vec!["18개시군 23개소", "서북부", "북부"]);
        assert!(!report_text(&all, tm, on(1)).contains("전 시군"));
        assert!(!report_text(&all, tm, TextOpts::default()).contains("전 시군"));
        assert_eq!(land_universe().len(), 25);
    }

    /// 예비특보 포함(꾸민 원문) — 끄면 예비특보 줄이 하나도 없고(예전 '<호우예비> 발효 중 없음 ※ … 예상' 안내도 뺐다),
    /// 켜면 특보와 같은 꼴의 '<호우예비특보…>' 줄이 특보 줄 아래에, 발표 특보가 없으면 '기상특보 없음' 다음에
    #[test]
    fn prelim_option() {
        let row = |up: &str, reg: &str, ef: &str, wrn: &str, lvl: &str| {
            format!("L0,{up},X,{reg},202608161130,{ef},{wrn},{lvl},발표,,=")
        };
        let issued = row("경상남도", "창원시", "202608161000", "호우", "주의");
        let pre = vec![
            row("경상남도", "양산시", "202608161758", "호우", "예비"),
            row("경상남도", "김해시", "202608161758", "호우", "예비"),
            row(
                "남해동부전해상",
                "남해동부바깥먼바다",
                "202608162358",
                "풍랑",
                "예비",
            ),
            row("부산광역시", "부산동부", "202608161758", "호우", "예비"), // 경남 밖
        ];
        let tm = "202608161249";
        let on = TextOpts {
            pre: true,
            ..TextOpts::default()
        };
        let mut all = vec![issued.clone()];
        all.extend(pre.clone());
        assert_eq!(
            report_text(&all, tm, TextOpts::default()),
            "<호우주의1개시군> 창원"
        );
        assert!(!format!("{:?}", report_lines(&all, tm, TextOpts::default())).contains("예비"));
        assert_eq!(
            report_text(&all, tm, on),
            "<호우주의1개시군> 창원\r\n<호우예비특보2개시군> 김해, 양산 예상 8/16 오후(12~18시)\r\n<풍랑예비특보1개소> 남해동부바깥먼바다 예상 8/16 밤(18~24시)"
        );
        let rl = report_lines(&all, tm, on);
        let head: Vec<(String, bool, bool)> = rl[1][..3]
            .iter()
            .map(|r| (r.text.clone(), r.sup, r.bold))
            .collect();
        assert_eq!(
            head,
            vec![
                ("<호우예비특보".into(), false, true),
                ("2개시군".into(), true, true),
                (">".into(), false, true)
            ]
        );
        assert_eq!(report_text(&pre, tm, TextOpts::default()), NONE_TEXT);
        assert_eq!(
            report_text(&pre, tm, on),
            "기상특보 없음\r\n<호우예비특보2개시군> 김해, 양산 예상 8/16 오후(12~18시)\r\n<풍랑예비특보1개소> 남해동부바깥먼바다 예상 8/16 밤(18~24시)"
        );
        assert_eq!(
            report_text(std::slice::from_ref(&issued), tm, on),
            report_text(&[issued], tm, TextOpts::default())
        );
    }
}
