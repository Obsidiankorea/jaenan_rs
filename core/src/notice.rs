//! 기상전망 통보문(getWthrSituation, 경남 159) — 종합 · 동네예보 통보문 · 일자별 통보문1~4 · 강수량.
//! 파이썬 get_weather_forecast_message + kma_text(clean_forecast_detail · split_forecast_by_day ·
//! precip_lines_by_day · format_precip_text) + put_forecast_day_fields.
//!
//! - '□ (종합)' 뒤 첫 '○' 앞까지가 종합, 그 뒤가 통보문. 통보문의 첫 '*' 부터는 예상 강수량
//! - 통보문 줄은 항목(○)마다 한 줄, 줄바꿈은 CRLF(한글 누름틀은 \n 하나를 무시한다)
//! - 일자별 칸: 그 날 예상 강수량 줄이 붙는 칸은 글자칸을 비우고(파이썬은 put_field_text("") 뒤 직접 쓴다) — 값으로는 ''

use crate::{Ctx, Values, kma};
use regex::Regex;
use std::sync::LazyLock;

pub const DAY_LABELS: [&str; 4] = ["오늘", "내일", "모레", "글피"];
const DAYS: usize = 4;

static ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"○[ \t]*(?:\(([^)]*)\))?[ \t]*").unwrap());
static WS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static WS2: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]{2,}").unwrap());
static TILDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[~∼〜～\-]").unwrap());
static BUUL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"부산\s*[,·]\s*울산\s*[,·]\s*(?:경상남도|경남)").unwrap());
static DAYNUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{1,2})\s*일").unwrap());
static RANGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d{1,2})\s*[~∼〜～\-]\s*\d{1,2}\s*일").unwrap());
static PAREN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(([^)]*)\)").unwrap());
static NL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\n\s*").unwrap());
static P_BUUL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"부울경").unwrap());
static P_BUSAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"부산\s*[,.·]\s*").unwrap());
static P_ULSAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"울산\s*[,.·]\s*").unwrap());

/// '부산, 울산, 경상남도' → '도내'. '경남' 뒤에 한글이 붙으면(경남남해안) 그대로(파이썬 (?![가-힣]))
fn fcst_replace(t: &str) -> String {
    let mut out = String::new();
    let mut last = 0;
    for m in BUUL.find_iter(t) {
        let next = t[m.end()..].chars().next();
        if m.as_str().ends_with("경남") && next.is_some_and(|c| ('가'..='힣').contains(&c)) {
            continue;
        }
        out.push_str(&t[last..m.start()]);
        out.push_str("도내");
        last = m.end();
    }
    out.push_str(&t[last..]);
    out
}

fn items(text: &str) -> Vec<(String, String)> {
    let ms: Vec<regex::Captures> = ITEM.captures_iter(text).collect();
    let mut out = vec![];
    for (i, m) in ms.iter().enumerate() {
        let whole = m.get(0).unwrap();
        let end = ms
            .get(i + 1)
            .map(|n| n.get(0).unwrap().start())
            .unwrap_or(text.len());
        let body = WS
            .replace_all(&text[whole.end()..end], " ")
            .trim()
            .to_string();
        out.push((
            m.get(1)
                .map(|x| x.as_str().trim().to_string())
                .unwrap_or_default(),
            body,
        ));
    }
    out
}

fn day_span(header: &str) -> Vec<usize> {
    let label = header.split(',').next().unwrap_or("").trim();
    let mut idx = vec![];
    for part in TILDE.split(label) {
        let part = part.trim();
        if let Some(i) = DAY_LABELS.iter().position(|d| part.starts_with(d)) {
            idx.push(i);
        }
    }
    match (idx.iter().min(), idx.iter().max()) {
        (Some(a), Some(b)) => (*a..=*b).collect(),
        _ => vec![],
    }
}

pub fn clean_detail(text: &str) -> String {
    if text.is_empty() || text == "none" {
        return text.to_string();
    }
    let t = fcst_replace(text);
    let it = items(&t);
    if it.is_empty() {
        return WS2.replace_all(&t, " ").trim().to_string();
    }
    let lines: Vec<String> = it
        .iter()
        .map(|(h, b)| {
            if h.is_empty() {
                format!("○ {b}")
            } else {
                format!("○ ({h}) {b}")
            }
            .trim()
            .to_string()
        })
        .collect();
    lines
        .into_iter()
        .filter(|l| !l.is_empty() && l != "○")
        .collect::<Vec<_>>()
        .join("\r\n")
}

pub fn split_by_day(text: &str) -> [String; DAYS] {
    let mut out: [String; DAYS] = Default::default();
    if text.is_empty() || text == "none" {
        return out;
    }
    for (h, b) in items(&fcst_replace(text)) {
        if b.is_empty() {
            continue;
        }
        for i in day_span(&h) {
            if i < DAYS && out[i].is_empty() {
                out[i] = b.clone();
            }
        }
    }
    out
}

fn precip_replace(t: &str) -> String {
    let t = P_BUUL.replace_all(t, "도내");
    let t = P_BUSAN.replace_all(&t, "");
    let t = P_ULSAN.replace_all(&t, "");
    WS2.replace_all(&t, " ").trim().to_string()
}

/// '*' 덩어리 → [(머리줄, [항목줄])]. 줄바꿈과 '- ' 앞 둘 다에서 끊는다
fn blocks(text: &str) -> Vec<(String, Vec<String>)> {
    let t = NL.replace_all(text, "\n").trim().to_string();
    let mut out = vec![];
    for piece in t.split('*') {
        let piece = piece.trim();
        if piece.is_empty() {
            continue;
        }
        // re.split(r'\n|(?=-\s)') — '\n' 에서 자르고, 뒤에 빈칸이 오는 '-' 앞에서 자른다
        let mut parts = vec![];
        let mut cur = String::new();
        let cs: Vec<char> = piece.chars().collect();
        for (i, c) in cs.iter().enumerate() {
            if *c == '\n' {
                parts.push(std::mem::take(&mut cur));
                continue;
            }
            if *c == '-' && cs.get(i + 1).is_some_and(|n| n.is_whitespace()) {
                parts.push(std::mem::take(&mut cur));
            }
            cur.push(*c);
        }
        parts.push(cur);
        let parts: Vec<String> = parts
            .iter()
            .map(|p| p.trim_matches([' ', '\t']).to_string())
            .filter(|p| !p.is_empty())
            .collect();
        if let Some((head, rest)) = parts.split_first() {
            out.push((head.clone(), rest.to_vec()));
        }
    }
    out
}

fn first_day(s: &str) -> Option<u32> {
    for m in PAREN.captures_iter(s) {
        let inner = m.get(1).unwrap().as_str();
        let mut cands = vec![];
        if let Some(r) = RANGE.captures(inner) {
            cands.push((r.get(0).unwrap().start(), r[1].parse().ok()?));
        }
        if let Some(d) = DAYNUM.captures(inner) {
            cands.push((d.get(0).unwrap().start(), d[1].parse().ok()?));
        }
        if let Some(x) = cands.into_iter().min() {
            return Some(x.1);
        }
    }
    None
}

fn day_index(text: &str) -> std::collections::HashMap<u32, usize> {
    let mut out = std::collections::HashMap::new();
    for (h, _) in items(text) {
        let days: Vec<u32> = DAYNUM
            .captures_iter(&h)
            .filter_map(|m| m[1].parse().ok())
            .collect();
        let span = day_span(&h);
        if days.is_empty() || span.is_empty() {
            continue;
        }
        let pairs: Vec<(u32, usize)> = if days.len() == span.len() {
            days.into_iter().zip(span).collect()
        } else {
            days.into_iter().map(|d| (d, span[0])).collect()
        };
        for (d, i) in pairs {
            if i < DAYS {
                out.entry(d).or_insert(i);
            }
        }
    }
    out
}

pub fn precip_by_day(precip: &str, forecast: &str) -> [Vec<String>; DAYS] {
    let mut out: [Vec<String>; DAYS] = Default::default();
    if precip.is_empty() || precip == "none" {
        return out;
    }
    let idx = day_index(forecast);
    let slot = |s: &str| first_day(s).and_then(|d| idx.get(&d).copied());
    for (head, its) in blocks(precip) {
        let hslot = slot(&head);
        let headtxt = format!("* {}", precip_replace(&head));
        let mut by: Vec<(usize, Vec<String>)> = vec![];
        for it in its {
            let i = hslot.or_else(|| slot(&it)).unwrap_or(0);
            if i < DAYS {
                let line = format!("- {}", precip_replace(it.trim_start_matches('-').trim()));
                match by.iter_mut().find(|x| x.0 == i) {
                    Some(x) => x.1.push(line),
                    None => by.push((i, vec![line])),
                }
            }
        }
        if by.is_empty() {
            let i = hslot.unwrap_or(0);
            if i < DAYS {
                by.push((i, vec![]));
            }
        }
        for (i, lines) in by {
            out[i].push(format!("{headtxt}{}", lines.concat()));
        }
    }
    out
}

pub fn format_precip(text: &str) -> String {
    let bs = blocks(text);
    if bs.is_empty() {
        return precip_replace(text);
    }
    bs.iter()
        .map(|(h, its)| {
            format!(
                "* {}{}",
                precip_replace(h),
                its.iter()
                    .map(|a| format!("- {}", precip_replace(a.trim_start_matches('-').trim())))
                    .collect::<String>()
            )
        })
        .collect::<Vec<_>>()
        .join("\r\n")
}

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
        raw.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&"),
    )
}

/// 일자별 통보문 본문 · 그 날 예상 강수량 줄 — 서버판 _통보문조각(강수 줄은 맑은 고딕 10pt)
#[derive(Default, Clone)]
pub struct DayParts {
    pub days: [String; DAYS],
    pub precip: [Vec<String>; DAYS],
    /// 통보문 발표 시각(tmFc, 'YYYYMMDDHHMM') — 못 받으면 빈 글
    pub issue: String,
}

/// 'YYYYMMDDHHMM' 의 날짜 — 읽을 수 없으면 None
fn day_of(s: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(s.get(..8)?, "%Y%m%d").ok()
}

/// 알림에 쓰는 발표 시각 — '12.26. 17시'
fn issue_short(s: &str) -> String {
    let n = |a: usize, b: usize| s.get(a..b).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
    format!("{}.{}. {}시", n(4, 6), n(6, 8), n(8, 10))
}

/// 하루 전 통보문 글을 오늘 기준으로 — 때말을 하루씩 당긴다('내일' → '오늘', '모레~글피' → '내일~모레').
/// 머리표도 함께 바뀌므로 어제의 '(내일, 27일)' 글이 오늘 칸에, '(글피~그글피)' 글이 모레 · 글피 칸에 들어간다
fn day_words_back(t: &str) -> String {
    static W: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"그글피|글피|모레|내일|오늘").unwrap());
    W.replace_all(t, |c: &regex::Captures| match &c[0] {
        "그글피" => "글피",
        "글피" => "모레",
        "모레" => "내일",
        "내일" => "오늘",
        _ => "어제",
    })
    .into_owned()
}

/// 강수 줄의 괄호 속 날짜가 그 날(d일) 하루뿐인가 — 이미 지난 날의 예상 강수량
fn only_day(line: &str, d: u32) -> bool {
    let mut days = vec![];
    for m in PAREN.captures_iter(line) {
        if RANGE.is_match(&m[1]) {
            return false;
        }
        days.extend(
            DAYNUM
                .captures_iter(&m[1])
                .filter_map(|c| c[1].parse::<u32>().ok()),
        );
    }
    !days.is_empty() && days.iter().all(|x| *x == d)
}

pub fn fill(ctx: &mut Ctx, v: &mut Values) -> DayParts {
    let none = || "none".to_string();
    let url = format!(
        "{}/api/typ02/openApi/VilageFcstMsgService/getWthrSituation?pageNo=1&numOfRows=10&dataType=XML&stnId=159&authKey=",
        kma::HOST
    );
    let xml = kma::get_text(ctx.fetch, &url);
    let issue = xml
        .as_deref()
        .and_then(|x| xml_tag(x, "tmFc"))
        .map(|t| t.trim().to_string())
        .unwrap_or_default();
    let parsed = xml
        .as_deref()
        .and_then(|x| xml_tag(x, "wfSv1"))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    // 통보문의 '오늘 · 내일' 은 발표일 기준 — 보고 날짜와 며칠 차이인지(0 = 같은 날)
    let issued = day_of(&issue);
    let late = issued
        .zip(day_of(&ctx.tm))
        .map_or(0, |(a, b)| (b - a).num_days());
    let parsed = match (parsed, late) {
        (Some(t), 1) => {
            crate::temps::push_note(format!(
                "통보문이 어제({}) 발표 것 — 그 글의 '내일'을 오늘 칸에 넣었습니다. 새 통보문이 나왔는지 확인해 주세요",
                issue_short(&issue)
            ));
            Some(day_words_back(&t))
        }
        (Some(_), 2..) => {
            crate::temps::push_note(format!(
                "통보문이 {late}일 전({}) 발표 것이라 넣지 않았습니다 — 기상청 통보문을 직접 확인해 주세요",
                issue_short(&issue)
            ));
            None
        }
        (Some(t), ..=-1) => {
            crate::temps::push_note(format!(
                "통보문이 기준일보다 뒤({}) 발표 것 — 글의 '오늘 · 내일'이 보고 날짜와 다릅니다. 직접 확인해 주세요",
                issue_short(&issue)
            ));
            Some(t)
        }
        (t, _) => t,
    };
    let Some(text) = parsed else {
        for k in ["종합", "동네예보 통보문"] {
            v.insert(k.into(), none());
        }
        v.insert("강수량".into(), none());
        for i in 1..=DAYS {
            v.insert(format!("동네예보 통보문{i}"), none());
        }
        return DayParts::default();
    };
    let (summary, mut detail) = match (text.find("□ (종합)"), text.contains('○')) {
        (Some(p), true) => {
            let s = p + "□ (종합)".len();
            match text[s..].find('○') {
                Some(c) => (
                    text[s..s + c].trim().to_string(),
                    text[s + c..].trim().to_string(),
                ),
                None => (text[s..].trim().to_string(), String::new()),
            }
        }
        _ => (String::new(), text.clone()),
    };
    let mut precip = String::new();
    if let Some(i) = detail.find('*') {
        precip = detail[i..].trim().to_string();
        detail = detail[..i].trim().to_string();
    }
    let days = split_by_day(&detail);
    let mut lines = precip_by_day(&precip, &detail);
    if let (1, Some(d)) = (late, issued) {
        // 어제 하루뿐인 예상 강수량은 오늘 칸에 넣지 않는다([강수량] 칸에는 날짜와 함께 남는다)
        use chrono::Datelike;
        lines[0].retain(|l| !only_day(l, d.day()));
    }
    v.insert("종합".into(), summary);
    v.insert("동네예보 통보문".into(), clean_detail(&detail));
    for i in 0..DAYS {
        let body = if days[i].is_empty() {
            none()
        } else {
            days[i].clone()
        };
        v.insert(
            format!("동네예보 통보문{}", i + 1),
            if lines[i].is_empty() {
                body
            } else {
                String::new()
            },
        );
    }
    v.insert(
        "강수량".into(),
        if precip.is_empty() || precip == "none" {
            none()
        } else {
            format_precip(&precip)
        },
    );
    DayParts {
        days: days.map(|d| if d.is_empty() { none() } else { d }),
        precip: lines,
        issue,
    }
}

// ── 자연재난 보고서의 기상전망(_natural_report.기상전망 · 전망줄들 · 머리표다시 · 예상강수량글) ──

/// 통보문 원문 줄 · 발표 시각 · 예상 강수량 원문
#[derive(Default, Clone, Debug)]
pub struct Outlook {
    /// 'YYYYMMDDHHMM'
    pub issue: String,
    /// ['(종합) …', '(오늘~내일, 10~11일) 대체로 맑음', …] — 원문 차례 그대로 다
    pub lines: Vec<String>,
    pub precip: String,
}
impl Outlook {
    /// 통보문을 못 받았나 — 비 예보가 없는 날과 다르다
    pub fn lost(&self) -> bool {
        self.lines.is_empty()
    }
}

/// 통보문을 못 받은 기상전망 칸에 넣는 글(빨간 글씨 자리) — 모든 보고서가 같은 글
pub const LOST: &str = "통보문을 받지 못함 — 직접 확인";
/// 통보문을 못 받은 예상 강수량
pub const LOST_PRECIP: &str = "예상강수량 확인 못 함 — 기상청 통보문을 받지 못함";
/// 통보문을 못 받았다는 알림 한 줄
pub fn note_lost() {
    crate::temps::push_note(
        "기상청 통보문을 받지 못함 — 기상전망 · 예상 강수량을 직접 확인해 주세요".into(),
    );
}

/// '부울경' → '도내', '부산, ' '울산, ' 털기(_다듬기)
pub fn tidy(t: &str) -> String {
    let t = P_BUUL.replace_all(t, "도내");
    let t = P_BUSAN.replace_all(&t, "");
    P_ULSAN.replace_all(&t, "").trim().to_string()
}

const NAMES: [(i64, &str); 5] = [
    (-1, "어제"),
    (0, "오늘"),
    (1, "내일"),
    (2, "모레"),
    (3, "글피"),
];
fn day_name(n: i64) -> Option<&'static str> {
    NAMES.iter().find(|x| x.0 == n).map(|x| x.1)
}

/// 통보문 머리표('오늘~내일, 10~11일')를 보고서 기준일에 맞춰 다시(원문의 오늘 · 내일은 발표일 기준)
pub fn reheader(h: &str, issued: chrono::NaiveDate, base: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let d = day_span(h);
    let (Some(a), Some(b)) = (d.first(), d.last()) else {
        return h.to_string();
    };
    let (first, last) = (
        issued + chrono::Duration::days(*a as i64),
        issued + chrono::Duration::days(*b as i64),
    );
    let (n1, n2) = (
        day_name((first - base).num_days()),
        day_name((last - base).num_days()),
    );
    let (Some(n1), Some(n2)) = (n1, n2) else {
        return format!("{}.{}.", first.month(), first.day())
            + &if first == last {
                String::new()
            } else {
                format!("~{}.{}.", last.month(), last.day())
            };
    };
    let front = if first == last {
        n1.to_string()
    } else {
        format!("{n1}~{n2}")
    };
    let back = match h.split_once(',') {
        Some((_, r)) => r.trim().to_string(),
        None if first == last => format!("{}일", first.day()),
        None => format!("{}~{}일", first.day(), last.day()),
    };
    format!("{front}, {back}")
}

/// 통보문을 받아 줄로 — 못 받으면 빈 것
pub fn outlook(ctx: &mut Ctx, base: chrono::NaiveDate) -> Outlook {
    let url = format!(
        "{}/api/typ02/openApi/VilageFcstMsgService/getWthrSituation?pageNo=1&numOfRows=10&dataType=XML&stnId=159&authKey=",
        kma::HOST
    );
    let Some(xml) = kma::get_text(ctx.fetch, &url) else {
        note_lost();
        return Outlook::default();
    };
    let issue = xml_tag(&xml, "tmFc")
        .map(|t| t.trim().to_string())
        .unwrap_or_default();
    let Some(text) = xml_tag(&xml, "wfSv1")
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
    else {
        note_lost();
        return Outlook {
            issue,
            ..Default::default()
        };
    };
    let (summary, mut detail) = match (text.find("□ (종합)"), text.contains('○')) {
        (Some(p), true) => {
            let s = p + "□ (종합)".len();
            match text[s..].find('○') {
                Some(c) => (
                    text[s..s + c].trim().to_string(),
                    text[s + c..].trim().to_string(),
                ),
                None => (text[s..].trim().to_string(), String::new()),
            }
        }
        _ => (String::new(), text.clone()),
    };
    let mut precip = String::new();
    if let Some(i) = detail.find('*') {
        precip = detail[i..].trim().to_string();
        detail = detail[..i].trim().to_string();
    }
    let detail = clean_detail(&detail);
    let issued =
        chrono::NaiveDate::parse_from_str(issue.get(..8).unwrap_or(""), "%Y%m%d").unwrap_or(base);
    let mut lines = vec![];
    let s = WS
        .replace_all(&tidy(&fcst_replace(&summary)), " ")
        .trim()
        .to_string();
    if !s.is_empty() && s != "none" {
        lines.push(format!("(종합) {s}"));
    }
    if !detail.is_empty() && detail != "none" {
        for (h, b) in items(&detail) {
            let b = tidy(&b);
            if !b.is_empty() {
                lines.push(if h.is_empty() {
                    b
                } else {
                    format!("({}) {b}", reheader(&h, issued, base))
                });
            }
        }
    }
    Outlook {
        issue,
        lines,
        precip,
    }
}

/// 예상 강수량 한 문장 — 통보문을 못 받았으면 '예상강수량 없음'(비 예보 없음) 이 아니라 못 받았다고
pub fn precip_text(o: &Outlook) -> String {
    if o.lost() {
        LOST_PRECIP.into()
    } else {
        precip_sentence(&o.precip)
    }
}

static PAREN1: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(([^)]*)\)").unwrap());
static LEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\(([^)]*)\)\s*(.*)$").unwrap());

/// '* 예상 강수량(18~19일) / - 경상남도: 10~60mm …' → '예상강수량(18~19일) : 10~60mm, (20일) 5~30mm'(경남 줄만)
#[allow(clippy::type_complexity)]
pub fn precip_sentence(raw: &str) -> String {
    let mut items: Vec<(String, Vec<(String, String)>, bool)> = vec![];
    let mut cur: Option<usize> = None;
    for line in raw.replace('\r', "").split('\n') {
        let s = line.trim();
        if s.is_empty() {
            continue;
        }
        if s.starts_with('*') {
            let p = PAREN1
                .captures(s)
                .map(|c| c[1].to_string())
                .unwrap_or_default();
            items.push((p, vec![], s.contains("소나기")));
            cur = Some(items.len() - 1);
        } else if s.starts_with('-')
            && let Some(mut i) = cur
        {
            let mut s = s.trim_start_matches('-').trim().to_string();
            if let Some(c) = LEAD.captures(&s.clone())
                && items[i].0.is_empty()
            {
                let sh = items[i].2;
                items.push((c[1].to_string(), vec![], sh));
                i = items.len() - 1;
                cur = Some(i);
                s = c[2].to_string();
            }
            if let Some((a, b)) = s.split_once(':') {
                items[i]
                    .1
                    .push((a.trim().to_string(), b.trim().to_string()));
            }
        }
    }
    let mut parts = vec![];
    for (period, pairs, shower) in items {
        let gn: Vec<_> = pairs
            .iter()
            .filter(|(a, _)| ["경남", "경상남도", "도내"].iter().any(|k| a.contains(k)))
            .collect();
        if gn.is_empty() {
            continue;
        }
        let val = if gn.len() == 1 {
            gn[0].1.clone()
        } else {
            gn.iter()
                .map(|(a, v)| format!("{} {v}", tidy(a).replace("경상남도", "경남")))
                .collect::<Vec<_>>()
                .join(", ")
        };
        parts.push((period + if shower { ", 소나기" } else { "" }, val));
    }
    if parts.is_empty() {
        return "예상강수량 없음".into();
    }
    let first = if parts[0].0.is_empty() {
        format!("예상강수량 : {}", parts[0].1)
    } else {
        format!("예상강수량({}) : {}", parts[0].0, parts[0].1)
    };
    std::iter::once(first)
        .chain(parts[1..].iter().map(|(p, v)| format!("({p}) {v}")))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_and_replace() {
        assert_eq!(day_span("모레~글피, 16~17일"), vec![2, 3]);
        assert_eq!(day_span("내일~글피, 15~17일"), vec![1, 2, 3]);
        assert_eq!(fcst_replace("부산, 울산, 경상남도 비"), "도내 비");
        assert_eq!(fcst_replace("부산·울산·경남남해안"), "부산·울산·경남남해안");
        assert_eq!(first_day("예상 강수량(28~29일)"), Some(28));
        assert_eq!(first_day("(13일/14~15일)"), Some(13));
    }

    /// 늘 같은 답(Err 면 못 받음)
    struct Fixed(Option<String>);
    impl crate::Fetch for Fixed {
        fn get(&mut self, _url: &str) -> Result<Vec<u8>, String> {
            self.0
                .clone()
                .map(String::into_bytes)
                .ok_or("받지 못함".into())
        }
    }
    fn at(tm: &str, f: &mut Fixed) -> (Values, DayParts, Vec<String>) {
        crate::temps::take_notes();
        let mut ctx = Ctx {
            tm: tm.into(),
            now: chrono::NaiveDateTime::parse_from_str(tm, "%Y%m%d%H%M").unwrap(),
            kind: crate::Kind::Weather,
            fetch: f,
        };
        let mut v = Values::new();
        let d = fill(&mut ctx, &mut v);
        (v, d, crate::temps::take_notes())
    }
    fn notice(issue: &str) -> Fixed {
        Fixed(Some(format!(
            "<r><tmFc>{issue}</tmFc><wfSv1>□ (종합) 내일까지 기온차 큼. 모레 비\n\
             ○ (오늘, 26일) 구름많음\n\
             ○ (내일, 27일) 맑음. 모레 새벽부터 흐려짐\n\
             ○ (모레, 28일) 흐리고 비\n\
             ○ (글피~그글피, 29~30일) 맑음\n\n\
             * 예상 강수량(26일)\n- 경상남도: 1mm 안팎\n\
             * 예상 강수량(28일)\n- 경상남도: 5~10mm</wfSv1></r>"
        )))
    }

    /// 어제 17시 통보문이면 하루 당긴다 — 어제의 '내일' 이 오늘 칸에, 어제 하루의 강수 줄은 뺀다
    #[test]
    fn 어제_통보문은_하루_당겨_넣는다() {
        let (v, d, notes) = at("202612270300", &mut notice("202612261700"));
        assert_eq!(
            d.days,
            ["맑음. 내일 새벽부터 흐려짐", "흐리고 비", "맑음", "맑음"]
        );
        assert_eq!(v["종합"], "오늘까지 기온차 큼. 내일 비");
        assert!(v["동네예보 통보문"].contains("○ (어제, 26일) 구름많음"));
        assert!(v["동네예보 통보문"].contains("○ (모레~글피, 29~30일) 맑음"));
        assert!(d.precip[0].is_empty(), "{:?}", d.precip);
        assert_eq!(
            d.precip[1],
            ["* 예상 강수량(28일)- 경상남도: 5~10mm".to_string()]
        );
        assert!(v["강수량"].contains("(26일)"), "전체 글에는 날짜와 함께");
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("어제(12.26. 17시)"), "{notes:?}");
        // 이틀 치 강수(26~27일)는 오늘도 들어 있으니 남긴다
        assert!(only_day("* 예상 강수량(26일)- 도내: 1mm", 26));
        assert!(!only_day("* 예상 강수량(26~27일)- 도내: 1mm", 26));
        assert!(!only_day("* 예상 강수량(26일~27일 새벽)- 도내: 1mm", 26));
        assert!(!only_day("* 예상 강수량- 도내: 1mm", 26));
    }

    /// 같은 날 발표면 글자 하나 바뀌지 않고 알림도 없다 · 지난 날짜로 다시 만들면 당기지 않고 알림만 · 이틀 넘은 것은 넣지 않는다
    #[test]
    fn 통보문_발표일을_보고일과_견준다() {
        let (v, d, notes) = at("202612261800", &mut notice("202612261700"));
        assert_eq!(
            d.days,
            [
                "구름많음",
                "맑음. 모레 새벽부터 흐려짐",
                "흐리고 비",
                "맑음"
            ]
        );
        assert_eq!(v["종합"], "내일까지 기온차 큼. 모레 비");
        assert_eq!(d.precip[0].len(), 1);
        assert_eq!(d.issue, "202612261700");
        assert!(notes.is_empty(), "{notes:?}");

        let (v2, d2, notes) = at("202612200600", &mut notice("202612261700"));
        assert_eq!((v2, d2.days), (v, d.days), "뒤에 나온 통보문은 그대로");
        assert!(notes[0].contains("기준일보다 뒤"), "{notes:?}");

        let (v, d, notes) = at("202612280300", &mut notice("202612261700"));
        assert_eq!(v["종합"], "none");
        assert!(d.issue.is_empty());
        assert!(notes[0].contains("2일 전(12.26. 17시)"), "{notes:?}");
    }

    /// 통보문을 못 받으면 '예상강수량 없음' 이 아니다 — 받았는데 경남 줄이 없을 때만 '없음'
    #[test]
    fn 못_받은_통보문은_강수_없음이_아니다() {
        crate::temps::take_notes();
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 26).unwrap();
        let look = |f: &mut Fixed| {
            let mut ctx = Ctx {
                tm: "202612261800".into(),
                now: now.and_hms_opt(18, 0, 0).unwrap(),
                kind: crate::Kind::Weather,
                fetch: f,
            };
            outlook(&mut ctx, now)
        };
        for mut f in [
            Fixed(None),
            Fixed(Some("<r><tmFc>202612261700</tmFc></r>".into())),
        ] {
            let o = look(&mut f);
            assert!(o.lost());
            assert_eq!(
                precip_text(&o),
                "예상강수량 확인 못 함 — 기상청 통보문을 받지 못함"
            );
            assert_eq!(crate::temps::take_notes().len(), 1);
        }
        let o = look(&mut Fixed(Some(
            "<r><tmFc>202612261700</tmFc><wfSv1>□ (종합) 맑음\n○ (오늘, 26일) 맑음</wfSv1></r>"
                .into(),
        )));
        assert!(!o.lost());
        assert_eq!(precip_text(&o), "예상강수량 없음");
        assert!(crate::temps::take_notes().is_empty());
    }
}

/// 경남 일일상황보고 기상상황 다듬기 규칙(사용자 2026-12-14) — AI 없이 늘 같게.
/// - 부산 · 울산만 말하는 문장은 뺀다('내일 아침까지 부산, 울산 가끔 비.'). 경남 쪽도 말하면 부산 · 울산 낱말만 뺀다
/// - 경남서부내륙 → 서부내륙(경남동부내륙 · 경남남해안 …도) · 경상남도 → 도내
pub fn gn_rules(t: &str) -> String {
    use regex::Regex;
    use std::sync::LazyLock;
    // 부산 · 울산 땅 이름 — '울산서부' 같은 붙은 구역까지 한 덩어리(아니면 '서부'가 경남 말로 보여 '…눈서부'로 깨졌다, 2026-12-15)
    const CT: &str =
        r"(?:부산|울산)(?:서부내륙|동부내륙|서부|동부|남부|북부|중부|내륙|해안|앞바다)?";
    static CITY: LazyLock<Regex> = LazyLock::new(|| Regex::new(CT).unwrap());
    static GN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"경남|도내|경상남도|서부|동부|남부|북부|중부|내륙|해안|산지|남해|지리산|곳에 따라|대체로|전역")
            .unwrap()
    });
    static AND: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!(r"\s*(과|와)\s*{CT}")).unwrap());
    static LIST1: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!(r"{CT}\s*[,·ㆍ]\s*")).unwrap());
    static LIST2: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!(r"\s*[,·ㆍ]\s*{CT}")).unwrap());
    static PRE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"경남(서부내륙|동부내륙|남부내륙|북부내륙|중부내륙|서부|동부|남해안|내륙|해안)")
            .unwrap()
    });
    let one = |s: &str| -> Option<String> {
        if !CITY.is_match(s) {
            return Some(s.to_string());
        }
        let left = CITY.replace_all(s, "");
        if !GN.is_match(&left) {
            return None; // 부산 · 울산만의 문장
        }
        // 쉼표로 나뉜 마디 가운데 부산 · 울산만의 마디는 뺀다 — 그 앞 때말('오늘 오전까지 ')은 다음 마디로 넘긴다.
        // '오늘 오전까지 울산 가끔 비, 부산, 경상남도 빗방울' → '오늘 오전까지 경상남도 빗방울'(사용자 2026-12-15 — 강도 · 시각은 원문 그대로)
        let mut kept: Vec<String> = vec![];
        let mut carry = String::new();
        for c in s.split(", ") {
            let only_city = CITY.is_match(c) && !GN.is_match(&CITY.replace_all(c, ""));
            if only_city {
                let at = CITY.find(c).map_or(0, |m| m.start());
                carry.push_str(&c[..at]);
                continue;
            }
            kept.push(format!("{carry}{c}"));
            carry.clear();
        }
        let s = &kept.join(", ");
        let s = AND.replace_all(s, "");
        let s = LIST1.replace_all(&s, "");
        let s = LIST2.replace_all(&s, "");
        Some(s.into_owned())
    };
    t.split('\n')
        .map(|line| {
            // 문장 — '.' 뒤가 빈칸 · 끝일 때만(0.1mm 는 그대로)
            let cs: Vec<char> = line.chars().collect();
            let (mut out, mut cur) = (String::new(), String::new());
            for (i, c) in cs.iter().enumerate() {
                cur.push(*c);
                if *c == '.' && cs.get(i + 1).is_none_or(|n| n.is_whitespace()) {
                    if let Some(x) = one(&cur) {
                        out.push_str(&x);
                    }
                    cur.clear();
                }
            }
            if !cur.trim().is_empty() {
                if let Some(x) = one(&cur) {
                    out.push_str(&x);
                }
            } else {
                out.push_str(&cur);
            }
            // 부울경(부산 · 울산 · 경남)은 경남이 들어 있다 — 빼지 않고 도내로
            let out = PRE
                .replace_all(&out, "$1")
                .replace("경상남도", "도내")
                .replace("부울경", "도내");
            // 문장을 빼서 생긴 겹 빈칸 · 머리 빈칸
            let lead: String = line.chars().take_while(|c| c.is_whitespace()).collect();
            let body = out.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("{lead}{body}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 예상 강수량 글('* 예상 강수량(15일)- 울산: 1mm 안팎 …')에서 경남 것만 — 지역이 부산 · 울산뿐인 항목 · 줄은 뺀다,
/// '부산, 울산, 경남: 5mm' 처럼 섞이면 부산 · 울산만 지운다(사용자 2026-12-15). 줄 나눔은 '\n' 하나로
pub fn gn_precip(t: &str) -> String {
    use regex::Regex;
    use std::sync::LazyLock;
    static CITY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(부산|울산|부산광역시|울산광역시)\s*$").unwrap());
    // 항목 하나 '지역: 값' — 지역은 , · ㆍ 로 여럿
    let item = |it: &str| -> Option<String> {
        let (reg, val) = it.split_once(':')?;
        let keep: Vec<&str> = reg
            .split([',', '·', 'ㆍ', '/'])
            .map(str::trim)
            .filter(|r| !r.is_empty() && !CITY.is_match(r))
            .collect();
        (!keep.is_empty()).then(|| format!("{}:{val}", keep.join(", ")))
    };
    t.split(['\n', '\r'])
        .filter(|l| !l.trim().is_empty())
        .filter_map(|line| {
            // '* 머리- 항목- 항목' — 항목 없는 줄(머리만)은 그대로
            let mut parts = line.split("- ");
            let head = parts.next().unwrap_or("");
            let items: Vec<&str> = parts.collect();
            if items.is_empty() {
                return if CITY.is_match(head.trim_start_matches(['*', ' ', '-'])) {
                    None
                } else {
                    Some(line.to_string())
                };
            }
            let kept: Vec<String> = items
                .iter()
                .filter_map(|it| {
                    if it.contains(':') {
                        item(it)
                    } else {
                        Some(it.to_string())
                    }
                })
                .collect();
            (!kept.is_empty()).then(|| format!("{head}- {}", kept.join("- ")))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod gn_precip_tests {
    use super::gn_precip;
    #[test]
    fn 예상_강수량은_경남_것만() {
        assert_eq!(
            gn_precip(
                "* 예상 강수량(15일)- 울산: 1mm 안팎\r\n* 예상 강수량(16~17일)- 경상남도: 5~30mm"
            ),
            "* 예상 강수량(16~17일)- 경상남도: 5~30mm"
        );
        assert_eq!(
            gn_precip("* 예상 강수량(16일)- 부산, 울산, 경남: 5mm- 경남서부내륙: 10mm"),
            "* 예상 강수량(16일)- 경남: 5mm- 경남서부내륙: 10mm"
        );
        assert_eq!(gn_precip("* 예상 강수량(16일)- 부산·울산: 5mm"), "");
        assert_eq!(gn_precip("예상강수량 없음"), "예상강수량 없음");
    }
}

#[cfg(test)]
mod gn_rules_tests {
    use super::gn_rules;
    #[test]
    fn 부산_울산은_빼고_경남은_줄여_쓴다() {
        assert_eq!(
            gn_rules(
                "내일 아침까지 부산, 울산 가끔 비. 오늘 오후 경남서부내륙 가끔 비, 해안 강풍과 풍랑 유의"
            ),
            "오늘 오후 서부내륙 가끔 비, 해안 강풍과 풍랑 유의"
        );
        assert_eq!(
            gn_rules(
                "○ (오늘~내일, 14~15일) 대체로 흐림. 내일 아침(06~09시)까지 부산·울산 가끔 비. 밤(18~24시)까지 경상남도 곳에 따라 0.1mm 미만 빗방울, 경남서부내륙과 울산의 높은 산지 비 또는 눈."
            ),
            "○ (오늘~내일, 14~15일) 대체로 흐림. 밤(18~24시)까지 도내 곳에 따라 0.1mm 미만 빗방울, 서부내륙의 높은 산지 비 또는 눈."
        );
        // 쉼표 마디 — 부산 · 울산 마디만 빼고 강도(빗방울) · 때(오전까지)는 그대로
        assert_eq!(
            gn_rules(
                "오늘 오전까지 울산 가끔 비, 부산, 경상남도 빗방울. 내일 오후~모레 오전 부울경 가끔 비."
            ),
            "오늘 오전까지 도내 빗방울. 내일 오후~모레 오전 도내 가끔 비."
        );
        assert_eq!(
            gn_rules(
                "대체로 흐림. 오늘 오전(06~12시)까지 울산 한때 비 조금, 부산, 경상남도 0.1mm 미만 빗방울"
            ),
            "대체로 흐림. 오늘 오전(06~12시)까지 도내 0.1mm 미만 빗방울"
        );
        // '울산서부' 같은 붙은 구역도 부산 · 울산 땅 — 글이 깨지지 않게('…눈서부' 였다)
        assert_eq!(
            gn_rules("모레 울산서부, 경남내륙 비 또는 눈. 모레 강한 바람"),
            "모레 내륙 비 또는 눈. 모레 강한 바람"
        );
        assert_eq!(
            gn_rules(
                "경남서부내륙 오전(09~12시)부터 저녁(18~21시) 사이 가끔 비 또는 눈, 울산서부, 경남내륙(제외 경남서부내륙) 오후(12~18시) 한때 비"
            ),
            "서부내륙 오전(09~12시)부터 저녁(18~21시) 사이 가끔 비 또는 눈, 내륙(제외 서부내륙) 오후(12~18시) 한때 비"
        );
        assert_eq!(
            gn_rules("○ (모레~글피, 16~17일) 대체로 흐리다가\n맑아짐."),
            "○ (모레~글피, 16~17일) 대체로 흐리다가\n맑아짐."
        );
    }
}
