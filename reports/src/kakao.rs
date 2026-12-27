//! 카톡보고 — 카카오톡에 붙일 글(txt) + 시각화 그림(png). 서버판 `weather_report_generator.main`(server/jobs.카톡보고).
//!
//! - 글: 특보(wrn_now_data, 지금 발효 — 조회 실패면 두 번 묻고 '조회 실패') · 통보문(종합 · 전망 · 예상 강수) · 시군 기온(awsh TA) ·
//!   시군 누적강수(기상청 AWS 대표지점, 기간 = 전일 00시 ~ 기준). 파일은 BOM + CRLF(메모장 · 카톡에 그대로)
//! - 그림: matplotlib 그림(15in × …, 150dpi, bbox tight)과 같은 크기 · 같은 배치를 직접 그린다 — 기온 막대 · 예상 최고 · 특보 줄 · 강수확률
//! - shortcut: 강수량은 늘 기상청 AWS(스방 평균 · 병기는 내부망). [05시 대기] 없음

use chrono::{Datelike, NaiveDateTime};
use jaenan_core::{Ctx, REP_STN, SIGUN, alerts, kma, rain};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const API: &str = "https://apihub-pub.kma.go.kr/api";
const WD: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];
const SEA: [&str; 5] = ["바다", "해상", "연안", "근해", "먼바다"];
const ALERT_FAIL: &str = crate::WRN_FAIL;
/// 못 받은 자리에 적는 글 — '없음' 과 다르게
const LOST: &str = "받지 못함 — 직접 확인";
const WRN_ORDER: [&str; 12] = [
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
const SEA_ONLY: [&str; 3] = ["풍랑", "해일", "지진해일"];
const SUBZONES: [(&str, &[(&str, &str)]); 5] = [
    (
        "합천",
        &[
            ("합천서북부", "서북"),
            ("합천중부", "중"),
            ("합천남부", "남"),
        ],
    ),
    (
        "산청",
        &[
            ("산청북부", "북"),
            ("산청서남부", "서남"),
            ("산청동남부", "동남"),
        ],
    ),
    ("함양", &[("함양중부", "중"), ("함양서북부", "서북")]),
    ("거창", &[("거창북부", "북"), ("거창남부", "남")]),
    ("하동", &[("하동북부", "북"), ("하동남부", "남")]),
];
const BROAD: [(&str, &[&str]); 8] = [
    (
        "경남내륙",
        &[
            "창원", "진주", "김해", "밀양", "양산", "의령", "함안", "창녕", "하동", "산청", "함양",
            "거창", "합천",
        ],
    ),
    ("경남해안", &["통영", "사천", "거제", "고성", "남해"]),
    ("경남산지", &["산청", "함양", "거창"]),
    (
        "경남서부내륙",
        &["진주", "의령", "하동", "산청", "함양", "거창", "합천"],
    ),
    (
        "경남동부내륙",
        &["창원", "김해", "밀양", "양산", "함안", "창녕"],
    ),
    ("경남서부산지", &["산청", "함양"]),
    (
        "경남북부내륙",
        &["의령", "함안", "창녕", "함양", "거창", "합천"],
    ),
    (
        "경남남부내륙",
        &["창원", "진주", "김해", "밀양", "양산", "하동", "산청"],
    ),
];
const ALERT_COLORS: [(&str, [u8; 3]); 11] = [
    ("호우", [0x1E, 0x90, 0xFF]),
    ("강풍", [0x32, 0xCD, 0x32]),
    ("건조", [0xFF, 0x8C, 0x00]),
    ("한파", [0x41, 0x69, 0xE1]),
    ("대설", [0x87, 0xCE, 0xEB]),
    ("폭염", [0xFF, 0x45, 0x00]),
    ("황사", [0xDA, 0xA5, 0x20]),
    ("태풍", [0x8B, 0x00, 0x00]),
    ("안개", [0x80, 0x80, 0x80]),
    ("풍랑", [0x00, 0x64, 0x00]),
    ("해일", [0x4B, 0x00, 0x82]),
];

pub struct KakaoArgs {
    /// 시군 누적강수 줄(기본 켬)
    pub do_precip: bool,
    /// 강수 기간 시작('YYYYMMDDHH…', 비우면 전일 00시)
    pub precip_start: Option<String>,
    /// 특보 규모에 '개소'까지(SHOW_PLACES, 기본 켬)
    pub show_places: bool,
    /// 스방 평균강수량 {시군: mm} — 있으면 기상청 AWS 대신(부르는 쪽이 받아 넘긴다)
    pub avg: Option<HashMap<String, f64>>,
    /// 평균 옆에 기상청 AWS 를 괄호로 병기(precip_src both)
    pub both: bool,
    /// 종합 · 전망 · 예상 강수 글 다듬기 — 일일 · 기상상황보고 · 상황판단회의와 같은 규칙(부산 · 울산 빼기 · 경남 줄여 쓰기 · 강수량은 경남만). 기본 켬
    pub tidy: bool,
    /// 규칙 다음 AI 다듬기(PC — 보고서 서버 /api/daily-ai wx). None 이면 규칙만
    pub polish: Option<crate::nature::WxPolish>,
    /// 예비특보 줄에서 발표 시각을 뺀다(발효 시각만) — 보고서에 옮겨 쓰기엔 길다(사용자 2026-12-20). 기본 끔
    pub pre_no_fc: bool,
    /// 카톡보고 창에서 다듬은(손으로 고친) 글 — (그때 원문 {now · d1 · prc}, 글). 원문이 지금과 같을 때만 쓴다(새 발표면 다시 다듬기)
    pub fixed: Option<(BTreeMap<String, String>, BTreeMap<String, String>)>,
}
impl Default for KakaoArgs {
    fn default() -> Self {
        Self {
            do_precip: true,
            precip_start: None,
            show_places: true,
            avg: None,
            both: false,
            tidy: true,
            polish: None,
            fixed: None,
            pre_no_fc: false,
        }
    }
}

// ── 특보(get_weather_alerts · format_alert_text) ───────────────────────────

#[derive(Clone, Debug, Default)]
pub struct Alert {
    /// 그림용 — 부모 시군으로 올린 것
    pub regions: BTreeSet<String>,
    /// 글용 — 세부구역
    pub detail: BTreeSet<String>,
    pub tm_fc: String,
    pub tm_ef: String,
    pub ed_tm: String,
}
/// (특보키 '호우주의' 꼴, 자료) — 처음 나온 차례
pub type Alerts = Vec<(String, Alert)>;

fn strip_sg(s: &str) -> String {
    s.replace(['시', '군'], "")
}

/// 세부구역 표시명(wrg.세부구역명)
fn detail_name(up: &str, reg: &str) -> String {
    if SEA.iter().any(|k| reg.contains(k)) {
        return reg.to_string();
    }
    let parent = alerts::sigun_of(up, reg);
    if parent == "고성" {
        return parent;
    }
    strip_sg(reg)
}

/// 지금 발효 특보 — 받기 실패면 None(두 번 묻는다). tm 은 '' = 지금
pub fn fetch_alerts(ctx: &mut Ctx) -> Option<Alerts> {
    let url = format!("{API}/typ01/url/wrn_now_data.php?fe=f&tm=&disp=0&help=0&authKey=");
    let text = (0..2).find_map(|_| kma::get_text(ctx.fetch, &url))?;
    let mut lines = alerts::data_lines(&text);
    let base = ctx.now.format("%Y%m%d%H%M").to_string();
    for (before, keys) in alerts::pending(&lines, &base) {
        let u = format!("{API}/typ01/url/wrn_now_data.php?fe=f&tm={before}&disp=0&help=0&authKey=");
        if let Some(t) = kma::get_text(ctx.fetch, &u) {
            lines.extend(alerts::restore(&alerts::data_lines(&t), &keys, &base));
        }
    }
    let mut out: Alerts = vec![];
    for l in lines {
        let v: Vec<String> = l
            .trim_end_matches('=')
            .split(',')
            .map(|x| x.trim().to_string())
            .collect();
        if v.len() < 10 || !alerts::is_gn(&v[1], &v[3]) {
            continue;
        }
        let key = format!("{}{}", v[6], v[7]);
        let i = match out.iter().position(|x| x.0 == key) {
            Some(i) => i,
            None => {
                out.push((
                    key,
                    Alert {
                        tm_fc: v[4].clone(),
                        tm_ef: v[5].clone(),
                        ed_tm: v[9].clone(),
                        ..Default::default()
                    },
                ));
                out.len() - 1
            }
        };
        out[i].1.regions.insert(alerts::sigun_of(&v[1], &v[3]));
        out[i].1.detail.insert(detail_name(&v[1], &v[3]));
    }
    Some(out)
}

/// '202602091400' → '2/9 14시' · 예비특보 시간대 코드 · 분이 있으면 '2/9 21:20'
pub fn alert_time(raw: &str) -> String {
    let r = raw.trim();
    if r.chars().count() < 10 || !r.is_char_boundary(12.min(r.len())) {
        return String::new();
    }
    let n = |a: usize, b: usize| r.get(a..b).and_then(|x| x.parse::<u32>().ok());
    let (Some(m), Some(d)) = (n(4, 6), n(6, 8)) else {
        return String::new();
    };
    if r.len() >= 12 {
        let code = &r[8..12];
        let p = [
            ("0259", "새벽(00~03시)"),
            ("0559", "새벽(03~06시)"),
            ("0859", "아침(06~09시)"),
            ("1159", "오전(09~12시)"),
            ("1459", "낮(12~15시)"),
            ("1759", "늦은 오후(15~18시)"),
            ("2059", "저녁(18~21시)"),
            ("2359", "밤(21~24시)"),
            ("1158", "오전(06~12시)"),
            ("1758", "오후(12~18시)"),
            ("0558", "새벽(00~06시)"),
            ("2358", "밤(18~24시)"),
            ("1458", "오후(12~18시)"),
        ];
        if let Some((_, t)) = p.iter().find(|x| x.0 == code) {
            return format!("{m}/{d} {t}");
        }
    }
    let Some(h) = n(8, 10) else {
        return String::new();
    };
    let mi = if r.len() >= 12 {
        n(10, 12).unwrap_or(0)
    } else {
        0
    };
    if mi == 0 {
        format!("{m}/{d} {h}시")
    } else {
        format!("{m}/{d} {h}:{mi:02}")
    }
}

fn count_label(n_sigun: usize, n_places: usize, sea: bool, show_places: bool) -> String {
    if sea || n_sigun == 0 {
        format!("{n_places}개소")
    } else if n_sigun == n_places || !show_places {
        format!("{n_sigun}개시군")
    } else {
        format!("{n_sigun}개시군 {n_places}개소")
    }
}

/// `pre_no_fc` — 예비특보 줄은 발표 시각을 빼고 발효 시각만(옵션 `kakao_pre_no_fc`)
pub fn alert_text(al: &Option<Alerts>, show_places: bool, pre_no_fc: bool) -> String {
    let Some(al) = al else {
        return format!(" - ({ALERT_FAIL})");
    };
    let key = |name: &str| -> (u8, usize, String) {
        if SEA.iter().any(|k| name.contains(k)) {
            return (2, 999, name.into());
        }
        match SIGUN.iter().position(|c| name == *c || name.starts_with(c)) {
            Some(i) => (0, i, name.into()),
            None => (1, 999, name.into()),
        }
    };
    let mut lines = vec![];
    for (t, a) in al {
        let mut regs: Vec<&String> = a.detail.iter().collect();
        regs.sort_by_key(|r| key(r));
        if regs.is_empty() {
            continue;
        }
        let ns = a
            .regions
            .iter()
            .filter(|r| SIGUN.contains(&r.as_str()))
            .count();
        // 특보 이름은 끝까지('풍랑주의' → '풍랑주의보') — 일일 · 기상상황보고와 같게(사용자 2026-12-16)
        let t = if t.ends_with("주의") {
            format!("{t}보")
        } else {
            t.clone()
        };
        let mut line = format!(
            " - <{t}/{}> {}",
            count_label(ns, regs.len(), ns == 0, show_places),
            regs.iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        let (mut fc, ef) = (alert_time(&a.tm_fc), alert_time(&a.tm_ef));
        if pre_no_fc && t.ends_with("예비") && !ef.is_empty() {
            fc.clear(); // 발효 시각이 있을 때만 — 없으면 발표 시각이라도 남긴다
        }
        let mut parts = vec![];
        match (fc.is_empty(), ef.is_empty()) {
            (false, false) if fc == ef => parts.push(format!("{fc} 발표·발효")),
            (false, false) => parts.push(format!("발표: {fc}, 발효: {ef}")),
            (false, true) => parts.push(format!("발표: {fc}")),
            (true, false) => parts.push(format!("발효: {ef}")),
            _ => {}
        }
        let ed = a.ed_tm.trim();
        if !ed.is_empty() {
            let f = alert_time(ed);
            parts.push(format!(
                "해제: {}",
                if f.is_empty() { ed.to_string() } else { f }
            ));
        }
        if !parts.is_empty() {
            line += &format!(" ({})", parts.join(", "));
        }
        lines.push(line);
    }
    if lines.is_empty() {
        " - 발효중인 특보 없음".into()
    } else {
        lines.join("\n")
    }
}

/// '폭염중대경보' → ('폭염', '중대경보'), '호우주의' → ('호우', '주의보')
pub fn parse_alert_type(a: &str) -> (String, String) {
    for suf in ["중대경보", "주의보", "경보", "중대", "주의", "경"] {
        if let Some(b) = a.strip_suffix(suf) {
            let lv = if suf.contains("중대") {
                "중대경보"
            } else if suf.contains("주의") {
                "주의보"
            } else {
                "경보"
            };
            return (b.to_string(), lv.to_string());
        }
    }
    (a.to_string(), String::new())
}
fn level_rank(a: &str) -> u8 {
    match parse_alert_type(a).1.as_str() {
        "중대경보" => 0,
        "경보" => 1,
        "주의보" => 2,
        _ => 3,
    }
}
/// 같은 특보종류를 묶어서(그룹 최고 심각도 → 관례 순서 → 이름), 그룹 안은 중대경보 → 경보 → 주의보
pub fn sort_alert_types(types: &[String]) -> Vec<String> {
    let mut best: HashMap<String, u8> = HashMap::new();
    for a in types {
        let nm = parse_alert_type(a).0;
        let r = level_rank(a);
        let e = best.entry(nm).or_insert(r);
        *e = (*e).min(r);
    }
    let mut v = types.to_vec();
    v.sort_by_key(|a| {
        let nm = parse_alert_type(a).0;
        (
            best[&nm],
            WRN_ORDER.iter().position(|x| *x == nm).unwrap_or(999),
            nm,
            level_rank(a),
        )
    });
    v
}

// ── 통보문 · 기온 · 강수 ───────────────────────────────────────────────────

fn xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let s = xml.find(&open)? + open.len();
    let e = xml[s..].find(&format!("</{tag}>"))? + s;
    let raw = &xml[s..e];
    let raw = raw
        .strip_prefix("<![CDATA[")
        .and_then(|r| r.strip_suffix("]]>"))
        .unwrap_or(raw);
    Some(
        raw.replace("\r\n", "\n")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&"),
    )
}

/// (종합, 전망, 예상 강수/적설, 발표 tmFc) — get_weather_situation. 받기 실패면 None
pub fn situation(ctx: &mut Ctx) -> Option<(String, String, String, String)> {
    let url = format!(
        "{API}/typ02/openApi/VilageFcstMsgService/getWthrSituation?pageNo=1&numOfRows=10&dataType=XML&stnId=159&authKey="
    );
    let xml = kma::get_text(ctx.fetch, &url)?;
    let tmfc = xml_tag(&xml, "tmFc")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let Some(text) = xml_tag(&xml, "wfSv1")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    else {
        return Some((String::new(), String::new(), String::new(), tmfc));
    };
    let (mut sum, mut fc, mut pr) = (String::new(), String::new(), String::new());
    if let Some(p) = text.find("□ (종합)") {
        let s = p + "□ (종합)".len();
        sum = match text[s..].find('○') {
            Some(c) => text[s..s + c].trim().into(),
            None => text[s..].trim().into(),
        };
    }
    if let Some(c) = text.find('○') {
        match text[c..].find('*') {
            Some(a) => {
                fc = text[c..c + a].trim().into();
                pr = text[c + a..].trim().into();
            }
            None => fc = text[c..].trim().into(),
        }
    }
    Some((sum, fc, pr, tmfc))
}

/// 시군 기온(awsh TA, 모자라면 매분자료로 메움) — get_current_temperatures
pub fn current_temps(ctx: &mut Ctx, tm: &str) -> HashMap<&'static str, f64> {
    let of = |stn: &str| -> Vec<&'static str> {
        SIGUN
            .iter()
            .zip(REP_STN)
            .filter(|(_, s)| s.to_string() == stn)
            .map(|(c, _)| *c)
            .collect()
    };
    let mut out: HashMap<&'static str, f64> = HashMap::new();
    let url = format!("{API}/typ01/url/awsh.php?var=TA&tm={tm}&help=0&authKey=");
    let ok = match kma::get_text(ctx.fetch, &url) {
        Some(t) => {
            for l in t.trim().split('\n') {
                if l.starts_with('#') || l.trim().is_empty() {
                    continue;
                }
                let p: Vec<&str> = l.split_whitespace().collect();
                if p.len() >= 3
                    && let Ok(v) = p[2].parse::<f64>()
                    && (-50.0..=50.0).contains(&v)
                {
                    for c in of(p[1]) {
                        out.insert(c, jaenan_core::rtable::round1(v));
                    }
                }
            }
            true
        }
        None => false,
    };
    if !ok || out.len() < 18 {
        let url =
            format!("{API}/typ01/cgi-bin/url/nph-aws2_min?tm2={tm}&stn=0&disp=0&help=0&authKey=");
        if let Some(t) = kma::get_text(ctx.fetch, &url) {
            for l in t.lines() {
                if l.trim().is_empty() || l.starts_with('#') {
                    continue;
                }
                let p: Vec<&str> = l.split_whitespace().collect();
                if p.len() >= 9
                    && let Ok(v) = p[8].parse::<f64>()
                    && (-50.0..=50.0).contains(&v)
                {
                    for c in of(p[1]) {
                        out.entry(c).or_insert(jaenan_core::rtable::round1(v));
                    }
                }
            }
        }
    }
    // 그래도 빠진 대표지점 — 직전 정시 값으로(팝업 메모는 temps::backfill 이 남긴다). 통째로 못 받았으면 그대로
    if !out.is_empty() && out.len() < SIGUN.len() {
        let missing: Vec<(&'static str, u32)> = SIGUN
            .iter()
            .zip(REP_STN)
            .filter(|(c, _)| !out.contains_key(**c))
            .map(|(c, s)| (*c, s))
            .collect();
        for s in jaenan_core::temps::backfill(ctx, tm, &missing) {
            if let Some((_, v)) = s.at {
                out.insert(s.sigun, jaenan_core::rtable::round1(v));
            }
        }
    }
    out
}

/// 시군 누적강수(기상청 AWS 대표지점) → 그 한 줄(get_precipitation + format_precipitation_text)
pub fn precip_line(ctx: &mut Ctx, tm: &str, start: Option<&str>) -> String {
    precip_line_with(ctx, tm, start, None, false)
}

/// 스방 평균강수량이 있으면 그 값으로(both 면 기상청 AWS 를 괄호로 병기). 시군이 빠지면 '-'
pub fn precip_line_with(
    ctx: &mut Ctx,
    tm: &str,
    start: Option<&str>,
    avg: Option<&HashMap<String, f64>>,
    both: bool,
) -> String {
    let Some((st, en)) = rain::period(tm, start) else {
        return format!("▶ 시군별 누적강수량(mm) — 기상청 AWS 대표지점 : {LOST}");
    };
    // 일일상황보고와 같은 셈 — 조각(전날 총량 · 오늘 누계)이 하나라도 빠진 시군은 값을 내지 않는다('-').
    // 스방 값만 적을 때는 기상청을 부르지 않는다
    let need = avg.is_none() || both;
    // 17시 정각 · 아직 안 온 시각에 만들어도 받을 수 있는 끝까지로 — 머리에는 실제로 쓴 시각을 적는다.
    // 그 정시 자료가 벌써 와 있으면 그것까지([05시 대기]는 05시 몇 분에 만든다)
    let last = if need {
        rain::clamp_hour((st, en), ctx.now).1
    } else {
        en
    };
    let (got, used) = rain::sums_upto(ctx, st, last, if need { &REP_STN } else { &[] });
    let lost: Vec<&str> = SIGUN
        .iter()
        .zip(REP_STN)
        .filter(|(_, s)| need && !got.contains_key(s))
        .map(|(c, _)| *c)
        .collect();
    jaenan_core::temps::push_lost(
        lost.len(),
        format!(
            "누적강수량: {} 기상청 강수 자료를 받지 못함 — '-' 로 둠, 직접 확인해 주세요",
            if lost.len() == SIGUN.len() {
                "모든 시군".into()
            } else {
                lost.join(" · ")
            }
        ),
    );
    // 스방 값은 고른 기간 그대로 — 병기한 기상청 값만 앞 시각이면 그쪽에 적는다
    let en = if avg.is_none() { used } else { en };
    let aws_at = if used < en {
        format!(" {:02}시까지", chrono::Timelike::hour(&used))
    } else {
        String::new()
    };
    let back = if en.month() != st.month() {
        format!("{}.{}.", en.month(), en.day())
    } else {
        format!("{}.", en.day())
    };
    let tail = format!(
        " {}.{}. ~ {back} {:02}시",
        st.month(),
        st.day(),
        chrono::Timelike::hour(&en)
    );
    let parts: Vec<String> = SIGUN
        .iter()
        .zip(REP_STN)
        .map(|(c, s)| {
            let aws = got
                .get(&s)
                .map(|v| format!("{v:.1}"))
                .unwrap_or_else(|| "-".into());
            match avg {
                Some(m) => {
                    let a = rain::find(m, c)
                        .map(|v| format!("{v:.1}"))
                        .unwrap_or_else(|| "-".into());
                    if both {
                        format!("{c} {a}({aws})")
                    } else {
                        format!("{c} {a}")
                    }
                }
                None => format!("{c} {aws}"),
            }
        })
        .collect();
    let what = match (avg.is_some(), both) {
        (false, _) => "기상청 AWS 대표지점".to_string(),
        (true, false) => "스방 평균강수량".to_string(),
        (true, true) => format!("스방 평균강수량(기상청 AWS{aws_at})"),
    };
    format!(
        "▶ 시군별 누적강수량(mm) — {what}{tail} : {}",
        parts.join(", ")
    ) + match (lost.len() == SIGUN.len(), both) {
        (true, false) => " (강수 자료를 받지 못함 — 직접 확인)",
        (true, true) => " (기상청 강수 자료를 받지 못함 — 직접 확인)", // 스방 값은 있다
        _ => "",
    }
}

/// 단기예보(fct_afs_dl2) 오늘 → (예상최고, 강수확률 오전, 오후) — get_city_forecast_data
pub fn city_forecast(ctx: &mut Ctx) -> [HashMap<&'static str, f64>; 3] {
    let mut out: [HashMap<&'static str, f64>; 3] = Default::default();
    // 발표를 짚어서 받는다 — 발표 시각 없이 물으면 17시 발표가 나온 뒤에도 11시 것을 줬다(2026-12-22 17:08 확인)
    let issue = jaenan_core::short::latest_issue(ctx)
        .and_then(|i| i.get(..10).map(String::from))
        .and_then(|i| kma::get_text(ctx.fetch, &jaenan_core::short::url_for(&i)))
        .filter(|t| t.lines().any(|l| l.starts_with("11H20301")));
    let Some(t) = issue.or_else(|| jaenan_core::short::guess(ctx).map(|g| g.2)) else {
        jaenan_core::temps::push_note(
            "단기예보를 받지 못함 — 카톡 그림의 예상 최고기온 · 강수확률이 비어 있음, 직접 확인해 주세요"
                .into(),
        );
        return out;
    };
    let lines: Vec<&str> = t.trim().split('\n').collect();
    if lines.len() < 3 {
        return out;
    }
    let heads: Vec<&str> = lines[1]
        .trim()
        .trim_start_matches('#')
        .split_whitespace()
        .collect();
    let today = ctx.now.format("%Y%m%d").to_string();
    let re = regex::Regex::new(r#""[^"]*"|\S+"#).unwrap();
    for l in &lines[2..] {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = re.find_iter(l).map(|m| m.as_str()).collect();
        if parts.len() < heads.len() {
            continue;
        }
        let row: HashMap<&str, &str> = heads.iter().copied().zip(parts.iter().copied()).collect();
        let Some(city) = jaenan_core::short::REGS
            .iter()
            .find(|r| Some(&r.0) == row.get("REG_ID"))
            .map(|r| r.1)
        else {
            continue;
        };
        let ef = row.get("TM_EF").copied().unwrap_or("");
        if ef.len() < 10 || ef[..8] != today {
            continue;
        }
        let h = &ef[8..10];
        if h == "12"
            && let Some(ta) = row
                .get("TA")
                .and_then(|x| x.parse::<f64>().ok())
                .filter(|x| (-50.0..=50.0).contains(x))
        {
            out[0].insert(city, ta);
        }
        if let Some(st) = row
            .get("ST")
            .and_then(|x| x.parse::<f64>().ok())
            .filter(|x| (0.0..=100.0).contains(x))
        {
            if h == "00" {
                out[1].insert(city, st);
            } else if h == "12" {
                out[2].insert(city, st);
            }
        }
    }
    out
}

/// 카톡 글(BOM · CRLF 없이 — [`file_text`] 가 붙인다) · 그림
pub fn make(
    ctx: &mut Ctx,
    root: &std::path::Path,
    a: &KakaoArgs,
) -> Result<(String, Vec<u8>), String> {
    make_ex(ctx, root, a).map(|m| (m.text, m.png))
}

/// 만든 것 — 글 · 그림 · 기상 글 원문과 규칙 글(카톡보고 창이 원문 · 다듬은 글 · 비교로 보인다)
pub struct Made {
    pub text: String,
    pub png: Vec<u8>,
    /// 통보문 원문 {now: 종합, d1: 전망, prc: 예상 강수} — 빈 것은 없음
    pub raw: BTreeMap<String, String>,
    /// 규칙으로 다듬은 글(같은 키)
    pub rule: BTreeMap<String, String>,
    /// 기상 글을 무엇으로 — raw(원문) · rule(규칙) · ai(규칙 다음 AI) · fixed(창에서 다듬은 글)
    pub used: &'static str,
    /// 쓴 자료의 발표 시각 — (이름, 'M.D. HH시 발표'). 통보문 · 특보
    pub basis: Vec<(String, String)>,
    /// 통보문 발표 tmFc 그대로('YYYYMMDDHHmm', 못 받았으면 빈 것)
    pub tmfc: String,
}

/// 'YYYYMMDDHHmm…' → 'M.D. HH시 발표'
fn at_text(t: &str) -> Option<String> {
    let n = |a: usize, b: usize| t.get(a..b).and_then(|x| x.parse::<u32>().ok());
    Some(format!(
        "{}.{}. {:02}시 발표",
        n(4, 6)?,
        n(6, 8)?,
        n(8, 10)?
    ))
}

/// [`make`] 에 기상 글 원문 · 규칙 글을 함께
pub fn make_ex(ctx: &mut Ctx, _root: &std::path::Path, a: &KakaoArgs) -> Result<Made, String> {
    let tm: String = ctx.tm.chars().take(12).collect();
    let t = NaiveDateTime::parse_from_str(&format!("{:0<12}", tm), "%Y%m%d%H%M")
        .map_err(|e| e.to_string())?;
    let temps = current_temps(ctx, &tm);
    let sit = situation(ctx);
    let al = fetch_alerts(ctx);
    if al.is_none() {
        jaenan_core::temps::push_note(ALERT_FAIL.into());
    }
    if temps.is_empty() {
        jaenan_core::temps::push_note(
            "아침기온을 받지 못함 — 카톡 글과 그림에 그렇게 적음, 직접 확인해 주세요".into(),
        );
    }
    let wd = WD[t.weekday().num_days_from_monday() as usize];
    let mut lines = vec![
        format!(
            "<{}. {}.({wd}) 기상상황 보고> ({:02}시00분 기준)",
            t.month(),
            t.day(),
            chrono::Timelike::hour(&t)
        ),
        String::new(),
        "▶ 특보상황".into(),
        alert_text(&al, a.show_places, a.pre_no_fc),
        String::new(),
    ];
    let (sum0, fc0, pr0, tmfc) = sit.unwrap_or_default();
    let raw: BTreeMap<String, String> = [("now", &sum0), ("d1", &fc0), ("prc", &pr0)]
        .into_iter()
        .filter(|(_, v)| !v.trim().is_empty())
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect();
    let (mut sum, mut fc, mut pr) = (sum0.clone(), fc0.clone(), pr0.clone());
    let mut rule = BTreeMap::new();
    let mut used = "raw";
    if a.tidy && !raw.is_empty() {
        let (mut s, mut f, mut p) = (sum0.clone(), fc0.clone(), pr0.clone());
        wx_tidy(&mut s, &mut f, &mut p, None);
        for (k, v) in [("now", &s), ("d1", &f), ("prc", &p)] {
            if raw.contains_key(k) {
                rule.insert(k.to_string(), v.clone());
            }
        }
        if let Some((_, t)) = a.fixed.as_ref().filter(|(src, _)| *src == raw) {
            let pick = |k: &str, d: &String| {
                t.get(k)
                    .filter(|x| raw.contains_key(k) && !x.trim().is_empty())
                    .cloned()
                    .unwrap_or_else(|| d.clone())
            };
            (sum, fc, pr) = (pick("now", &s), pick("d1", &f), pick("prc", &p));
            used = "fixed";
        } else if a.polish.is_some() {
            wx_tidy(&mut sum, &mut fc, &mut pr, a.polish);
            used = "ai";
        } else {
            (sum, fc, pr) = (s, f, p);
            used = "rule";
        }
    }
    let shown = alert_time(&tmfc);
    lines.push(if shown.is_empty() {
        "▶ 기상 현황 및 전망".into()
    } else {
        format!("▶ 기상 현황 및 전망 ({shown} 발표)")
    });
    if !sum.is_empty() {
        lines.push(format!(" - 종합: 도내 {sum}"));
    } else {
        // 종합이 없으면 날씨를 지어 쓰지 않는다 — 통보문을 못 받은 때와, 왔는데 종합 글만 없는 때를 갈라 적는다
        let why = if sum0.is_empty() && fc0.is_empty() {
            jaenan_core::notice::note_lost();
            jaenan_core::notice::LOST
        } else {
            jaenan_core::temps::push_note(
                "카톡보고 종합: 통보문에 도내 종합 글이 없음 — 직접 적어 주세요".into(),
            );
            "통보문에 도내 종합 글이 없음 — 직접 확인"
        };
        let v: Vec<f64> = temps.values().copied().collect();
        let r = if v.is_empty() {
            String::new()
        } else {
            format!(
                ", 오늘 아침 기온({:.1}~{:.1})",
                v.iter().cloned().fold(f64::INFINITY, f64::min),
                v.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
            )
        };
        lines.push(format!(" - 종합: {why}{r}"));
    }
    lines.push(if fc.is_empty() && sum0.is_empty() {
        format!(" - 전망: {}", jaenan_core::notice::LOST)
    } else if fc.is_empty() {
        " - 전망: 통보문에 전망 글이 없음 — 직접 확인".into()
    } else {
        format!(" - 전망: {fc}")
    });
    if !pr.is_empty() {
        lines.push(pr);
    }
    lines.push(String::new());
    let tt = if temps.is_empty() {
        LOST.to_string()
    } else {
        SIGUN
            .iter()
            .map(|c| match temps.get(c) {
                Some(v) => format!("{c} {v:.1}"),
                None => format!("{c} --"),
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    lines.push(format!("▶ 시군별 아침기온(°C) : {tt}"));
    if a.do_precip {
        lines.push(String::new());
        lines.push(precip_line_with(
            ctx,
            &tm,
            a.precip_start.as_deref(),
            a.avg.as_ref(),
            a.both,
        ));
    }
    let report = lines.join("\n");
    let [maxt, am, pm] = city_forecast(ctx);
    let png = figure(&Fig {
        temps: &temps,
        max_temps: &maxt,
        am: &am,
        pm: &pm,
        alerts: &al,
        t,
    })?;
    let mut basis = vec![];
    if let Some(a) = at_text(&tmfc) {
        basis.push(("기상개황 통보문".to_string(), a));
    } else if sum0.is_empty() && fc0.is_empty() {
        basis.push(("기상개황 통보문".to_string(), "못 받음".into()));
    }
    // 특보 — 지금 발효 중인 것 가운데 가장 늦은 발표
    if let Some(a) = al
        .iter()
        .flatten()
        .map(|(_, x)| x.tm_fc.as_str())
        .max()
        .and_then(at_text)
    {
        basis.push(("기상특보".to_string(), a));
    } else if al.is_none() {
        basis.push(("기상특보".to_string(), "못 받음".into()));
    }
    Ok(Made {
        text: report,
        png,
        raw,
        rule,
        used,
        basis,
        tmfc,
    })
}

/// 통보문 글 다듬기 — 상황판단회의 [`crate::nature::wx_polish`] 와 같은 길(종합 → now · 전망 → d1 · 예상 강수 → prc).
/// 빈 글은 그대로 둔다(종합 · 전망이 비면 '받지 못함' 줄)
pub fn wx_tidy(
    sum: &mut String,
    fc: &mut String,
    pr: &mut String,
    ai: Option<crate::nature::WxPolish>,
) {
    let mut g = std::collections::BTreeMap::new();
    for (k, v) in [("종합", &*sum), ("기상전망1", &*fc), ("예상강수량", &*pr)] {
        if !v.trim().is_empty() {
            g.insert(k.to_string(), v.clone());
        }
    }
    crate::nature::wx_polish(&mut g, ai);
    for (k, v) in [("종합", sum), ("기상전망1", fc), ("예상강수량", pr)] {
        if let Some(t) = g.get(k) {
            *v = t.trim_end().to_string();
        }
    }
}

/// 파일에 쓸 바이트 — BOM + CRLF, 끝에 줄바꿈 하나(파일로두기)
pub fn file_text(report: &str) -> Vec<u8> {
    let mut s = String::from("\u{feff}");
    s.push_str(&format!("{}\n", report.trim_end()).replace('\n', "\r\n"));
    s.into_bytes()
}

// ── 그림 ──────────────────────────────────────────────────────────────────

/// 한글 글꼴 둘(보통 · 굵게) — 윈도 맑은 고딕 · 맥 Apple SD 고딕 Neo · 리눅스 나눔고딕
pub struct Fonts {
    pub regular: ab_glyph::FontVec,
    pub bold: ab_glyph::FontVec,
}
impl Fonts {
    pub fn load() -> Option<Self> {
        let try_load = |c: &[(&str, u32)]| {
            c.iter().find_map(|(p, i)| {
                std::fs::read(p)
                    .ok()
                    .and_then(|b| ab_glyph::FontVec::try_from_vec_and_index(b, *i).ok())
            })
        };
        let regular = try_load(&[
            (r"C:\Windows\Fonts\malgun.ttf", 0),
            ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0),
            ("/usr/share/fonts/truetype/nanum/NanumGothic.ttf", 0),
            ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
        ])?;
        let bold = try_load(&[
            (r"C:\Windows\Fonts\malgunbd.ttf", 0),
            ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 6),
            ("/usr/share/fonts/truetype/nanum/NanumGothicBold.ttf", 0),
            ("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 0),
        ])
        .or_else(|| {
            try_load(&[
                (r"C:\Windows\Fonts\malgun.ttf", 0),
                ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0),
                ("/usr/share/fonts/truetype/nanum/NanumGothic.ttf", 0),
            ])
        })?;
        Some(Self { regular, bold })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum H {
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy, PartialEq)]
pub enum V {
    /// y = 글자 윗선(PIL 'la' — 위 끝이 ascender)
    Top,
    Center,
    /// y = 글자 아랫선(descender)
    Bottom,
}

/// 그림판 — 글 · 칸 · 선(알파 섞기)
pub struct Canvas {
    pub img: image::RgbImage,
    pub fonts: Option<Fonts>,
}
impl Canvas {
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            img: image::RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255])),
            fonts: Fonts::load(),
        }
    }
    fn font(&self, bold: bool) -> Option<&ab_glyph::FontVec> {
        self.fonts
            .as_ref()
            .map(|f| if bold { &f.bold } else { &f.regular })
    }
    fn scale(f: &ab_glyph::FontVec, ppem: f32) -> ab_glyph::PxScale {
        use ab_glyph::Font;
        let upm = f.units_per_em().unwrap_or(1000.0);
        ab_glyph::PxScale::from(ppem * f.height_unscaled() / upm)
    }
    /// 글 폭(px) — ppem = 글꼴 크기(px)
    pub fn width(&self, s: &str, ppem: f32, bold: bool) -> f32 {
        use ab_glyph::{Font, ScaleFont};
        let Some(f) = self.font(bold) else {
            return s.chars().count() as f32 * ppem * 0.6;
        };
        let sf = f.as_scaled(Self::scale(f, ppem));
        let mut w = 0.0;
        let mut prev = None;
        for c in s.chars() {
            let g = sf.glyph_id(c);
            if let Some(p) = prev {
                w += sf.kern(p, g);
            }
            w += sf.h_advance(g).round(); // PIL(FreeType) 은 글자 폭을 정수 px 로 — 빼면 맑은 고딕에서 폭이 1% 좁다
            prev = Some(g);
        }
        w
    }
    pub fn blend(&mut self, x: i32, y: i32, c: [u8; 3], a: f32) {
        if x < 0
            || y < 0
            || x as u32 >= self.img.width()
            || y as u32 >= self.img.height()
            || a <= 0.0
        {
            return;
        }
        let p = self.img.get_pixel_mut(x as u32, y as u32);
        let a = a.min(1.0);
        for k in 0..3 {
            p.0[k] = (p.0[k] as f32 * (1.0 - a) + c[k] as f32 * a).round() as u8;
        }
    }
    /// 글 한 줄 — 여러 줄('\n')이면 줄마다(줄 간격 = ppem × spacing)
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, s: &str, x: f32, y: f32, ppem: f32, bold: bool, c: [u8; 3], h: H, v: V) {
        let lines: Vec<&str> = s.split('\n').collect();
        let lh = ppem * 1.2;
        let total = lh * (lines.len() as f32 - 1.0);
        let y0 = match v {
            V::Top => y,
            V::Center => y - total / 2.0,
            V::Bottom => y - total,
        };
        for (i, l) in lines.iter().enumerate() {
            self.line_text(l, x, y0 + lh * i as f32, ppem, bold, c, h, v);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn line_text(
        &mut self,
        s: &str,
        x: f32,
        y: f32,
        ppem: f32,
        bold: bool,
        c: [u8; 3],
        h: H,
        v: V,
    ) {
        use ab_glyph::{Font, ScaleFont};
        let w = self.width(s, ppem, bold);
        let Some(fonts) = self.fonts.take() else {
            return;
        };
        {
            let f = if bold { &fonts.bold } else { &fonts.regular };
            let sc = Self::scale(f, ppem);
            let sf = f.as_scaled(sc);
            let (asc, desc) = (sf.ascent(), sf.descent());
            let base = match v {
                V::Top => y + asc,
                V::Center => y + (asc + desc) / 2.0,
                V::Bottom => y + desc,
            };
            let mut px = match h {
                H::Left => x,
                H::Center => x - w / 2.0,
                H::Right => x - w,
            };
            let mut prev = None;
            for ch in s.chars() {
                let gid = sf.glyph_id(ch);
                if let Some(p) = prev {
                    px += sf.kern(p, gid);
                }
                let g = gid.with_scale_and_position(sc, ab_glyph::point(px, base));
                if let Some(o) = f.outline_glyph(g) {
                    let b = o.px_bounds();
                    let mut pts = vec![];
                    o.draw(|gx, gy, a| {
                        pts.push((b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, a))
                    });
                    for (gx, gy, a) in pts {
                        self.blend(gx, gy, c, a);
                    }
                }
                px += sf.h_advance(gid).round();
                prev = Some(gid);
            }
        }
        self.fonts = Some(fonts);
    }
    /// 칸 채우기(경계 포함, 소수는 반올림) · 알파
    pub fn fill(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: [u8; 3], a: f32) {
        let (xa, xb, ya, yb) = (
            x0.min(x1).round() as i32,
            x0.max(x1).round() as i32,
            y0.min(y1).round() as i32,
            y0.max(y1).round() as i32,
        );
        for y in ya..yb {
            for x in xa..xb {
                self.blend(x, y, c, a);
            }
        }
    }
    /// 테두리 — 굵기 lw(px)
    pub fn frame(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: [u8; 3], lw: f32) {
        let h = (lw / 2.0).max(0.5);
        self.fill(x0 - h, y0 - h, x1 + h, y0 + h, c, 1.0);
        self.fill(x0 - h, y1 - h, x1 + h, y1 + h, c, 1.0);
        self.fill(x0 - h, y0 - h, x0 + h, y1 + h, c, 1.0);
        self.fill(x1 - h, y0 - h, x1 + h, y1 + h, c, 1.0);
    }
    /// 가로 점선
    #[allow(clippy::too_many_arguments)]
    pub fn hdash(&mut self, x0: f32, x1: f32, y: f32, c: [u8; 3], a: f32, on: f32, off: f32) {
        let mut x = x0;
        while x < x1 {
            self.fill(x, y - 0.5, (x + on).min(x1), y + 0.5, c, a);
            x += on + off;
        }
    }
    pub fn png(&self) -> Result<Vec<u8>, String> {
        let mut out = vec![];
        self.img
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(out)
    }
}

pub fn hex(s: &str) -> [u8; 3] {
    let s = s.trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0);
    [p(0), p(2), p(4)]
}

struct Fig<'a> {
    temps: &'a HashMap<&'static str, f64>,
    max_temps: &'a HashMap<&'static str, f64>,
    am: &'a HashMap<&'static str, f64>,
    pm: &'a HashMap<&'static str, f64>,
    alerts: &'a Option<Alerts>,
    t: NaiveDateTime,
}

/// matplotlib 눈금 — 범위를 8칸 안으로 나누는 1 · 2 · 2.5 · 5 × 10^k
fn ticks(lo: f64, hi: f64) -> Vec<f64> {
    let r = (hi - lo).max(1e-9);
    let mag = 10f64.powf((r / 8.0).log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| r / s <= 8.0)
        .unwrap_or(10.0 * mag);
    let mut v = vec![];
    let mut x = (lo / step).ceil() * step;
    while x <= hi + 1e-9 {
        v.push(if x.abs() < 1e-9 { 0.0 } else { x });
        x += step;
    }
    v
}

/// create_weather_figure — 15in 폭 · 150dpi · bbox tight 와 같은 크기(특보 없을 때 2189 × 1080)
fn figure(f: &Fig) -> Result<Vec<u8>, String> {
    const DPI: f64 = 150.0;
    let pt = |p: f64| (p * DPI / 72.0) as f32;
    // 특보 줄(시군에 걸린 것만 · 해상 전용 빼고)
    let mut by_city: HashMap<&str, Vec<String>> = SIGUN.iter().map(|c| (*c, vec![])).collect();
    if let Some(al) = f.alerts {
        for (t, a) in al {
            if SEA_ONLY.contains(&parse_alert_type(t).0.as_str()) {
                continue;
            }
            for r in &a.regions {
                let add = |c: &str, by: &mut HashMap<&str, Vec<String>>| {
                    if let Some(v) = by.get_mut(c)
                        && !v.contains(t)
                    {
                        v.push(t.clone());
                    }
                };
                if SIGUN.contains(&r.as_str()) {
                    by_city.get_mut(r.as_str()).unwrap().push(t.clone());
                } else if let Some((_, cs)) = BROAD.iter().find(|b| b.0 == r) {
                    cs.iter().for_each(|c| add(c, &mut by_city));
                } else {
                    for (k, b) in [
                        ("내륙", "경남내륙"),
                        ("해안", "경남해안"),
                        ("산지", "경남산지"),
                    ] {
                        if r.contains(k) {
                            BROAD
                                .iter()
                                .find(|x| x.0 == b)
                                .unwrap()
                                .1
                                .iter()
                                .for_each(|c| add(c, &mut by_city));
                        }
                    }
                }
            }
        }
    }
    let all: Vec<String> = by_city
        .values()
        .flatten()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let types = sort_alert_types(&all);
    let na = types.len();
    let alert_h = if na > 0 {
        f64::max(0.7, 0.4 * na as f64)
    } else {
        0.5
    };
    let hr = [3.5, 0.7, alert_h, 1.2];
    let hp = (hr.iter().sum::<f64>() * 1.1 + 0.5) * DPI;
    // gridspec(top .94 · bottom .02 · hspace .05) → 축 높이 · 사이
    let total = 0.92 * hp;
    let cell = total / (4.0 + 0.05 * 3.0);
    let sep = 0.05 * cell;
    let hs: Vec<f64> = hr
        .iter()
        .map(|r| 4.0 * cell * r / hr.iter().sum::<f64>())
        .collect();
    // 그림 위치: 기온 축 위 = 99px(제목 · 시군 이름 몫), 왼쪽은 가장 긴 왼쪽 이름표에 맞춰 잘린다
    let mut cv = Canvas::new(8, 8);
    let lab_w = |cv: &Canvas, s: &str| cv.width(s, pt(11.0), true) as f64;
    let mut left_need = 69.8f64; // '강수%'(파이썬 판 실측 폭)
    for t in &types {
        let (b, l) = parse_alert_type(t);
        left_need = left_need.max(lab_w(&cv, &format!("{b}{l}")));
    }
    let crop_left = 157.5 - 20.7 - left_need - 15.0;
    let ax_l = 157.5 - crop_left;
    let ax_r = 2227.5 - crop_left;
    let mut tops = vec![99.0];
    for i in 1..4 {
        tops.push(tops[i - 1] + hs[i - 1] + sep);
    }
    let bottom = tops[3] + hs[3];
    let w = (2241.0 - crop_left).round() as u32;
    let h = (bottom + 16.4).round() as u32;
    cv = Canvas {
        img: image::RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255])),
        fonts: cv.fonts.take(),
    };
    let (xl0, xl1) = (-0.425 - 0.1785, 17.425 + 0.1785);
    let xp = |x: f64| (ax_l + (x - xl0) * (ax_r - ax_l) / (xl1 - xl0)) as f32;
    let label_x = (ax_l - 0.01 * (ax_r - ax_l)) as f32;
    let black = [0, 0, 0];

    // 1. 기온 막대
    let (t0, h0) = (tops[0], hs[0]);
    let vals: Vec<Option<f64>> = SIGUN.iter().map(|c| f.temps.get(c).copied()).collect();
    let (mut lo, mut hi) = (0f64, 0f64);
    for v in vals.iter().flatten() {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    let r = hi - lo;
    let (ylo, yhi) = (
        if lo < 0.0 { lo - 0.05 * r } else { 0.0 },
        if hi > 0.0 { hi + 0.05 * r } else { 1.0 },
    );
    let yp = |y: f64| (t0 + h0 - (y - ylo) / (yhi - ylo) * h0) as f32;
    // 하나도 못 받았으면 눈금(0~1)도 막대도 뜻이 없다
    let none = f.temps.is_empty();
    for tk in ticks(ylo, yhi).into_iter().filter(|_| !none) {
        let y = yp(tk);
        if tk != ylo && tk != yhi {
            cv.hdash(ax_l as f32, ax_r as f32, y, [176, 176, 176], 0.3, 7.7, 3.3);
        }
        cv.fill(ax_l as f32 - 7.3, y - 0.8, ax_l as f32, y + 0.8, black, 1.0);
        let s = if tk.fract() == 0.0 {
            format!("{}", tk as i64)
        } else {
            format!("{tk}")
        };
        cv.text(
            &s,
            ax_l as f32 - 14.6,
            y,
            pt(10.0),
            false,
            black,
            H::Right,
            V::Center,
        );
    }
    for (i, (c, v)) in SIGUN.iter().zip(&vals).enumerate() {
        let col = match v {
            None => "#CCCCCC",
            Some(t) if *t <= -10.0 => "#0000CD",
            Some(t) if *t < 0.0 => "#4169E1",
            Some(t) if *t < 10.0 => "#87CEEB",
            Some(t) if *t < 20.0 => "#90EE90",
            Some(t) if *t < 30.0 => "#FFA500",
            _ => "#FF4500",
        };
        let x = i as f64;
        if !none {
            let (ya, yb) = (yp(0.0), yp(v.unwrap_or(0.0)));
            cv.fill(
                xp(x - 0.425),
                ya.min(yb),
                xp(x + 0.425),
                ya.max(yb),
                hex(col),
                1.0,
            );
            cv.frame(
                xp(x - 0.425),
                ya.min(yb),
                xp(x + 0.425),
                ya.max(yb),
                black,
                1.0,
            );
        }
        if let Some(t) = v {
            let (y, va) = if *t >= 0.0 {
                (yp(t + 0.2), V::Bottom)
            } else {
                (yp(t - 0.2), V::Top)
            };
            cv.text(
                &format!("{t:.1}°"),
                xp(x),
                y,
                pt(13.0),
                true,
                black,
                H::Center,
                va,
            );
        }
        // 위쪽 눈금 · 시군 이름
        cv.fill(
            xp(x) - 0.8,
            t0 as f32 - 7.3,
            xp(x) + 0.8,
            t0 as f32,
            black,
            1.0,
        );
        cv.text(
            c,
            xp(x),
            t0 as f32 - 14.6,
            pt(12.0),
            true,
            black,
            H::Center,
            V::Bottom,
        );
    }
    cv.frame(
        ax_l as f32,
        t0 as f32,
        ax_r as f32,
        (t0 + h0) as f32,
        black,
        1.67,
    );
    if none {
        cv.text(
            "기온 자료를 받지 못함 — 직접 확인",
            ((ax_l + ax_r) / 2.0) as f32,
            (t0 + h0 / 2.0) as f32,
            pt(13.0),
            true,
            hex("#CC0000"),
            H::Center,
            V::Center,
        );
    }
    // '°C' 세로 이름표
    {
        let s = "°C";
        let sz = pt(12.0);
        let mut tmp = Canvas {
            img: image::RgbImage::from_pixel(60, 40, image::Rgb([255, 255, 255])),
            fonts: cv.fonts.take(),
        };
        tmp.text(s, 30.0, 20.0, sz, false, black, H::Center, V::Center);
        cv.fonts = tmp.fonts.take();
        let rot = image::imageops::rotate270(&tmp.img);
        let cx = (ax_l - 14.6 - cv.width("14", pt(10.0), false) as f64 - 8.0 - 12.0) as i64;
        image::imageops::replace(&mut cv.img, &rot, cx - 20, (t0 + h0 / 2.0) as i64 - 30);
    }
    let wd = WD[f.t.weekday().num_days_from_monday() as usize];
    let title = format!(
        "경남 기상현황  {}.{}.({wd}) {:02}시",
        f.t.month(),
        f.t.day(),
        chrono::Timelike::hour(&f.t)
    );
    cv.text(
        &title,
        ((ax_l + ax_r) / 2.0) as f32,
        33.0,
        pt(18.0),
        true,
        black,
        H::Center,
        V::Center,
    );

    // 2. 예상최고
    let (t1, h1) = (tops[1] as f32, hs[1] as f32);
    cv.text(
        "예상\n최고",
        label_x,
        t1 + h1 / 2.0,
        pt(11.0),
        true,
        black,
        H::Right,
        V::Center,
    );
    let mv: Vec<f64> = f.max_temps.values().copied().collect();
    let (mmin, mmax) = if mv.is_empty() {
        (0.0, 30.0)
    } else {
        (
            mv.iter().cloned().fold(f64::INFINITY, f64::min),
            mv.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    for (i, c) in SIGUN.iter().enumerate() {
        let x = i as f64;
        let mt = f.max_temps.get(c).copied();
        let bg = match mt {
            None => hex("#EEEEEE"),
            Some(t) => {
                let ratio = if mmax == mmin {
                    0.5
                } else {
                    ((t - mmin) / (mmax - mmin)).clamp(0.0, 1.0)
                };
                let g = ((1.0 - ratio * 0.85) * 255.0).round() as u8;
                [255, g, g]
            }
        };
        cv.fill(xp(x - 0.5), t1, xp(x + 0.5), t1 + h1, bg, 1.0);
        cv.frame(xp(x - 0.5), t1, xp(x + 0.5), t1 + h1, hex("#DDDDDD"), 0.6);
        match mt {
            Some(t) => cv.text(
                &format!("{}°", t.trunc() as i64),
                xp(x),
                t1 + h1 / 2.0,
                pt(13.0),
                true,
                hex("#333333"),
                H::Center,
                V::Center,
            ),
            None => cv.text(
                "-",
                xp(x),
                t1 + h1 / 2.0,
                pt(13.0),
                false,
                hex("#808080"),
                H::Center,
                V::Center,
            ),
        }
    }

    // 3. 특보
    let (t2, h2) = (tops[2] as f32, hs[2] as f32);
    if na > 0 {
        let row_y = |y: f64| t2 + h2 - ((y + 0.5) / na as f64 * h2 as f64) as f32;
        for (k, at) in types.iter().enumerate() {
            let (b, l) = parse_alert_type(at);
            let warn = l == "경보" || l == "중대경보";
            let severe = l == "중대경보";
            let col = ALERT_COLORS
                .iter()
                .find(|x| x.0 == b)
                .map(|x| x.1)
                .unwrap_or(hex("#888888"));
            let y = (na - 1 - k) as f64;
            cv.text(
                &format!("{b}{l}"),
                label_x,
                row_y(y),
                pt(11.0),
                true,
                col,
                H::Right,
                V::Center,
            );
            let (edge, ew, alpha) = if severe {
                ([0, 0, 0], 5.2, 1.0)
            } else if warn {
                (hex("#333333"), 3.1, 0.95)
            } else {
                ([255, 255, 255], 0.6, 0.75)
            };
            let mark = if severe {
                "!!!"
            } else if warn {
                "!!"
            } else {
                "!"
            };
            let detail = f
                .alerts
                .as_ref()
                .and_then(|al| al.iter().find(|x| &x.0 == at))
                .map(|x| x.1.detail.clone())
                .unwrap_or_default();
            for (i, c) in SIGUN.iter().enumerate() {
                let xi = i as f64;
                let (ya, yb) = (row_y(y + 0.4), row_y(y - 0.4));
                if let Some((_, subs)) = SUBZONES.iter().find(|s| s.0 == *c) {
                    let seg = 0.9 / subs.len() as f64;
                    for (k2, (name, lab)) in subs.iter().enumerate() {
                        if detail.contains(*name) {
                            let x0 = xi - 0.45 + k2 as f64 * seg;
                            cv.fill(xp(x0), ya, xp(x0 + seg * 0.94), yb, col, alpha as f32);
                            cv.frame(xp(x0), ya, xp(x0 + seg * 0.94), yb, edge, ew as f32);
                            cv.text(
                                lab,
                                xp(x0 + seg / 2.0),
                                row_y(y),
                                pt(8.0),
                                true,
                                [255, 255, 255],
                                H::Center,
                                V::Center,
                            );
                        }
                    }
                } else if by_city.get(c).is_some_and(|v| v.contains(at)) {
                    cv.fill(xp(xi - 0.45), ya, xp(xi + 0.45), yb, col, alpha as f32);
                    cv.frame(xp(xi - 0.45), ya, xp(xi + 0.45), yb, edge, ew as f32);
                    cv.text(
                        mark,
                        xp(xi),
                        row_y(y),
                        pt(11.0),
                        true,
                        [255, 255, 255],
                        H::Center,
                        V::Center,
                    );
                }
            }
        }
    } else if f.alerts.is_none() {
        cv.text(
            ALERT_FAIL,
            ((ax_l + ax_r) / 2.0) as f32,
            t2 + h2 / 2.0,
            pt(13.0),
            true,
            hex("#CC0000"),
            H::Center,
            V::Center,
        );
    } else {
        cv.text(
            "발효중인 특보 없음",
            ((ax_l + ax_r) / 2.0) as f32,
            t2 + h2 / 2.0,
            pt(13.0),
            false,
            hex("#808080"),
            H::Center,
            V::Center,
        );
    }

    // 4. 강수확률
    let (t3, h3) = (tops[3] as f32, hs[3] as f32);
    cv.text(
        "강수%",
        label_x,
        t3 + h3 * 0.25,
        pt(11.0),
        true,
        black,
        H::Right,
        V::Center,
    );
    cv.text(
        "오전",
        label_x,
        t3 + h3 * 0.25,
        pt(9.0),
        true,
        hex("#555555"),
        H::Right,
        V::Center,
    );
    cv.text(
        "오후",
        label_x,
        t3 + h3 * 0.75,
        pt(9.0),
        true,
        hex("#555555"),
        H::Right,
        V::Center,
    );
    for (row, data) in [(0usize, f.am), (1, f.pm)] {
        let (ya, yb) = (
            t3 + h3 * row as f32 / 2.0,
            t3 + h3 * (row as f32 + 1.0) / 2.0,
        );
        for (i, c) in SIGUN.iter().enumerate() {
            let x = i as f64;
            let p = data.get(c).copied();
            let hot = p.is_some_and(|v| v as i64 >= 50);
            cv.fill(
                xp(x - 0.5),
                ya,
                xp(x + 0.5),
                yb,
                hex(if hot { "#DDEEFF" } else { "#F8F8F8" }),
                1.0,
            );
            cv.frame(xp(x - 0.5), ya, xp(x + 0.5), yb, hex("#DDDDDD"), 0.6);
            match p {
                Some(v) => cv.text(
                    &format!("{}", v as i64),
                    xp(x),
                    (ya + yb) / 2.0,
                    pt(13.0),
                    true,
                    hex(if hot { "#0066CC" } else { "#333333" }),
                    H::Center,
                    V::Center,
                ),
                None => cv.text(
                    "-",
                    xp(x),
                    (ya + yb) / 2.0,
                    pt(13.0),
                    false,
                    hex("#808080"),
                    H::Center,
                    V::Center,
                ),
            }
        }
    }
    cv.png()
}

#[cfg(test)]
mod tidy_tests {
    use super::*;

    fn fake(t: &BTreeMap<String, String>) -> Option<BTreeMap<String, String>> {
        let mut o = t.clone();
        o.insert("now".into(), "AI 종합".into());
        Some(o)
    }

    #[test]
    fn 카톡_기상_글은_규칙_다음_ai() {
        let mut sum =
            "내일까지 낮과 밤의 기온차 큼. 모레 울산서부, 경남내륙 비 또는 눈. 모레 강한 바람"
                .to_string();
        let mut fc = "○ (모레, 28일) 경남서부내륙 오후 가끔 비, 울산서부, 경남내륙(제외 경남서부내륙) 오후 한때 비".to_string();
        let mut pr = "* 예상 강수량(28일)\n- 경남서부내륙: 5mm 미만\n- 울산: 1mm 안팎".to_string();
        wx_tidy(&mut sum, &mut fc, &mut pr, None);
        assert!(
            !sum.contains("울산") && sum.contains("모레 내륙 비 또는 눈"),
            "{sum}"
        );
        assert!(!fc.contains("울산") && fc.contains("서부내륙"), "{fc}");
        assert!(
            !pr.contains("울산") && pr.contains("서부내륙: 5mm 미만"),
            "{pr}"
        );
        let mut sum2 = "경상남도 맑음".to_string();
        let (mut e1, mut e2) = (String::new(), String::new());
        wx_tidy(&mut sum2, &mut e1, &mut e2, Some(fake));
        assert_eq!(sum2, "AI 종합");
        assert!(e1.is_empty() && e2.is_empty(), "빈 글은 그대로");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn al(key: &str, fc: &str, ef: &str) -> (String, Alert) {
        let mut a = Alert {
            tm_fc: fc.into(),
            tm_ef: ef.into(),
            ..Default::default()
        };
        a.detail.insert("남해동부바깥먼바다".into());
        (key.into(), a)
    }

    #[test]
    fn 예비특보_발표_시각_빼기() {
        let v = Some(vec![
            al("풍랑주의", "202612160600", "202612160700"),
            al("풍랑예비", "202612160400", "202612170558"),
        ]);
        let off = alert_text(&v, true, false);
        let on = alert_text(&v, true, true);
        assert!(off.contains("풍랑예비") && off.contains("발표: "), "{off}");
        let pre = on
            .lines()
            .find(|l| l.contains("풍랑예비"))
            .expect("예비 줄");
        assert!(!pre.contains("발표") && pre.contains("발효: "), "{pre}");
        // 다른 특보는 그대로
        let warn = on
            .lines()
            .find(|l| l.contains("풍랑주의보"))
            .expect("주의보 줄");
        assert!(warn.contains("발표: "), "{warn}");
        // 발효 시각이 없는 예비 줄은 발표 시각을 남긴다
        let only = alert_text(&Some(vec![al("호우예비", "202612160400", "")]), true, true);
        assert!(only.contains("발표: "), "{only}");
    }
}
