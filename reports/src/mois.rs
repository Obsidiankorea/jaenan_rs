//! 일일상황보고 2쪽 「재난안전 예방활동 등」 — 행정안전부 「국민 안전관리 일일상황(06시)」 hwpx 를 읽어 채운다(2026-12 사용자).
//!
//! 행안부 문서 「2. 주요 재난안전 관리상황」 아래의 `□ … 대처상황` 묶음(구제역 · ASF · AI · 대설 …)과 `□ 주요 사고` 의
//! `○(화재)…` 같은 항목을 나눠 읽고([`parse`]), 사용자가 옵션 창에서 고른 것만 우리 서식 꼴로 옮긴다([`lines`]).
//! 우리 꼴 — 맨 앞 `○` 를 떼고, `○발생현황(12.10.): 2건` → `(발생현황) 12.10.(목) 2건`, 사고 날짜에는 요일을 붙인다.
//! `< … >` 꼬리표와 표(한랭질환 · 전력수급 · 현장점검)는 옮기지 않는다(우리 보고서도 대개 뺀다).
//! 글꼴은 전부 휴먼명조 13pt(사용자) — 제목 줄만 굵게.

use chrono::{Datelike, NaiveDate};
use jaenan_hwp::{Doc, ParaRun};
use regex::Regex;
use std::sync::LazyLock;

/// 행안부 묶음 하나 — 제목(`□` 뗀 것)과 그 아래 줄(행안부 글 그대로, 앞 칸 포함)
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub title: String,
    pub lines: Vec<String>,
}

/// 읽은 행안부 문서 — 대처상황 묶음들 · 주요 사고 항목들(항목 제목 = 첫 줄)
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mois {
    pub blocks: Vec<Block>,
    pub accidents: Vec<Block>,
    /// '< 제목 >' 뒤 상자(1칸 표)들 — 한랭질환 응급실감시 · 전력수급 · 회의 …(사용자 2026-12-15 골라 넣기)
    pub panels: Vec<Panel>,
}

/// 행안부 상자 하나 — 어느 묶음(`□` 제목) 아래인지 · 제목('<' '>' 뗀 것) · 칸 글 줄
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Panel {
    pub block: String,
    pub caption: String,
    pub lines: Vec<String>,
    /// 원본의 '< 제목 >' 문단 · 표 문단 번호(본문 이은 차례) · 그 둘을 떼어 낸 조각 — 있으면 2쪽에 원본 그대로 붙인다
    pub at: Vec<usize>,
    pub frag: jaenan_hwp::Frag,
}

/// 상자를 처음(고른 적 없을 때 · AI 답 전) 넣을지 — 한랭 · 온열질환, 경남 관련(회의 · 조치)만. 전력수급 같은 전국 일반 표는 뺀다(사용자 2026-12-15)
pub fn panel_default(caption: &str) -> bool {
    ["한랭", "온열", "경남", "경상남도"]
        .iter()
        .any(|k| caption.contains(k))
}

/// 본문 문단(글, 표 글 줄들) → 상자들. '2. 주요 재난안전' 아래부터 '참고' 전까지
pub fn panels(items: &[(String, Vec<Vec<String>>)]) -> Vec<Panel> {
    let start = items
        .iter()
        .position(|(l, _)| t(l).starts_with("2.") && t(l).contains("주요 재난안전"))
        .map(|i| i + 1)
        .unwrap_or(0);
    let mut out = vec![];
    let mut block = String::new();
    let mut cap: Option<(String, usize)> = None;
    for (i, (l, tables)) in items.iter().enumerate().skip(start) {
        let l = norm(l);
        let s = t(&l);
        if s.starts_with("참고") {
            break;
        }
        if let Some(title) = s.strip_prefix('□') {
            block = t(title).to_string();
            cap = None;
            continue;
        }
        if s.starts_with('<') && s.ends_with('>') {
            cap = Some((t(&s[1..s.len() - 1]).to_string(), i));
        } else if !s.is_empty() && tables.is_empty() {
            cap = None;
        }
        if let Some(tb) = tables.iter().find(|x| !x.is_empty())
            && let Some((c, ci)) = cap.take()
        {
            out.push(Panel {
                block: block.clone(),
                caption: c,
                at: vec![ci, i],
                frag: Default::default(),
                // 칸 안 줄 바꿈은 살린다(원문 상자 꼴 그대로) — 탭 · 고정폭 빈칸만 보통 빈칸으로
                lines: tb
                    .iter()
                    .flat_map(|x| x.split(['\n', '\r']))
                    .map(|x| x.replace(['\t', '\u{2007}'], " ").trim_end().to_string())
                    .filter(|x| !x.trim().is_empty())
                    .collect(),
            });
        }
    }
    out
}

/// 2쪽 줄 속 상자 제목 줄 표시(가운데 정렬로 바꾼 뒤 지운다) · 상자 자리 표시(+ 번호, 1칸 표로 바꾼다)
pub const CAP_MARK: char = '\u{E310}';
pub const BOX_MARK: char = '\u{E311}';
/// 상자 글꼴 · 크기
pub const BOX_PT: f64 = 12.0;

/// 넣을 상자 고르기 — 고른 목록(제목들)이 있으면 그것, 없으면 AI 답(`p2_ai.panels` 제목들), 그것도 없으면 [`panel_default`]
pub fn pick_panels(
    all: Vec<Panel>,
    saved: Option<&serde_json::Value>,
    ai: Option<&serde_json::Value>,
) -> Vec<Panel> {
    let has = |v: &serde_json::Value, c: &str| {
        v.as_array()
            .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(c)))
    };
    all.into_iter()
        .filter(
            |x| match (saved.filter(|v| v.is_array()), ai.filter(|v| v.is_array())) {
                (Some(s), _) => has(s, &x.caption),
                (None, Some(a)) => has(a, &x.caption),
                _ => panel_default(&x.caption),
            },
        )
        .collect()
}

/// 2쪽을 채운 뒤 — 상자 자리 표시를 표로, 제목 줄을 가운데로
pub fn put_panels(doc: &mut Doc, p: &Page2) -> Result<usize, String> {
    if p.panels.is_empty() {
        return Ok(0);
    }
    // 원본 조각부터(서식 그대로) — 남은 자리(조각 없음)는 새 1칸 표로
    let frags: Vec<jaenan_hwp::Frag> = p.panels.iter().map(|x| x.frag.clone()).collect();
    let pasted = doc
        .paste_frags_at_marks(BOX_MARK, &frags)
        .map_err(|e| e.to_string())?;
    let boxes: Vec<Vec<String>> = p.panels.iter().map(|x| x.lines.clone()).collect();
    let n = pasted
        + doc
            .boxes_at_marks(BOX_MARK, &boxes, FONT, BOX_PT)
            .map_err(|e| e.to_string())?;
    doc.center_marks(CAP_MARK).map_err(|e| e.to_string())?;
    Ok(n)
}

/// 행안부 hwpx(hwp) 를 열어 나눈다
pub fn read(path: &std::path::Path) -> Result<Mois, String> {
    let doc = Doc::open_path(path)?;
    let mut m = parse(&doc.body_lines());
    m.panels = panels(&doc.body_items());
    for x in &mut m.panels {
        x.frag = doc.fragment(&x.at); // 원본 그대로 붙일 조각
    }
    Ok(m)
}

fn t(l: &str) -> &str {
    l.trim_matches(|c: char| c.is_whitespace() || c == '\u{3000}')
}

/// 한 줄로 고르게 — 문단 안 줄 바꿈(제목 뒤 ※ 줄) · 탭 · 한글 고정폭 빈칸(U+2007)은 보통 빈칸으로, 글 사이 빈칸 여럿은 하나로(앞 들여쓰기는 둔다)
fn norm(l: &str) -> String {
    let l = l.replace(BREAKS, " ").replace(['\t', '\u{2007}'], " ");
    let body = l.trim_start();
    let lead = &l[..l.len() - body.len()];
    let mut out = lead.to_string();
    let mut sp = false;
    for c in body.chars() {
        if c == ' ' {
            if !sp {
                out.push(c);
            }
            sp = true;
        } else {
            out.push(c);
            sp = false;
        }
    }
    out.trim_end().to_string()
}

/// 본문 줄 → 묶음 · 사고. 「2. 주요 재난안전」 줄부터 「참고」 줄 앞까지(못 찾으면 처음 `□` 부터 끝까지)
pub fn parse(lines: &[String]) -> Mois {
    let start = lines
        .iter()
        .position(|l| t(l).starts_with("2.") && t(l).contains("주요 재난안전"))
        .map(|i| i + 1)
        .unwrap_or(0);
    let mut m = Mois::default();
    let mut cur: Option<Block> = None; // 지금 묶음(대처상황)
    let mut acc = false; // 주요 사고 묶음 안
    let mut skip = false; // < … > 꼬리표 뒤(표) — 다음 ○ · □ 까지 건너뛴다
    let mut group: Option<(String, Option<String>, bool)> = None; // 지금 사고 (구분, 머리 날짜, 머리 줄만 있나)
    let flush = |cur: &mut Option<Block>, m: &mut Mois, acc: bool| {
        if let Some(b) = cur.take() {
            if acc {
                m.accidents.push(b);
            } else {
                m.blocks.push(b);
            }
        }
    };
    for l in &split_breaks(&lines[start.min(lines.len())..]) {
        let l = &norm(l);
        let s = t(l);
        if s.starts_with("참고") {
            break;
        }
        if s.is_empty() {
            continue;
        }
        if let Some(title) = s.strip_prefix('□') {
            flush(&mut cur, &mut m, acc);
            let title = t(title).to_string();
            acc = title.replace(' ', "").starts_with("주요사고");
            skip = false;
            if !acc {
                cur = Some(Block {
                    title,
                    lines: vec![],
                });
            }
            continue;
        }
        if s.starts_with('<') {
            skip = true;
            if acc {
                flush(&mut cur, &mut m, acc);
            }
            continue;
        }
        if acc {
            // ① ② … 은 저마다 다른 사고 — 꼭 따로 나눈다(사용자 2026-12-16). '○ (화재) ① …' 다음 줄 '② …',
            // '○ (사업장사고) 11.23. 2건 …' 아래 '① …' · '* ① …' 꼴. 머리 줄의 날짜가 번호 줄에 없으면 붙인다
            let num = s.trim_start_matches(['*', ' ']).trim_start();
            if s.starts_with('○') {
                flush(&mut cur, &mut m, acc);
                skip = false;
                let (kind, rest) = acc_kind(s);
                if let Some(one) = strip_circled(rest) {
                    group = Some((kind.to_string(), None, false));
                    cur = Some(acc_block(kind, one, None));
                } else {
                    group = Some((kind.to_string(), lead_date(rest), true));
                    cur = Some(Block {
                        title: s.to_string(),
                        lines: vec![l.trim_end().to_string()],
                    });
                }
            } else if !skip
                && let Some(one) = strip_circled(num)
                && let Some((kind, date, head)) = group.as_mut()
            {
                // 머리 줄('2건 …')만 있는 묶음은 번호 사고들로 바꾼다
                if *head {
                    if cur.as_ref().is_some_and(|b| b.lines.len() == 1) {
                        cur = None;
                    }
                    *head = false;
                }
                flush(&mut cur, &mut m, acc);
                cur = Some(acc_block(kind, one, date.as_deref()));
            } else if !skip && let Some(b) = cur.as_mut() {
                b.lines.push(l.trim_end().to_string());
            }
        } else {
            if s.starts_with('○') {
                skip = false;
            }
            if !skip && let Some(b) = cur.as_mut() {
                b.lines.push(l.trim_end().to_string());
            }
        }
    }
    flush(&mut cur, &mut m, acc);
    m
}

/// 줄 바꿈 글자 — 한글 강제 줄 나눔(Shift+Enter: hwpx `<hp:lineBreak/>` · hwp 0x0A)은 rhwp 가 '\n' 으로 읽는다.
/// 윈도 '\r\n' · 옛 맥 '\r' · 세로 탭 · 유니코드 줄/문단 나눔도 같이 본다
const BREAKS: [char; 5] = ['\n', '\r', '\u{b}', '\u{2028}', '\u{2029}'];

/// 주요 사고 묶음 안에서만 — 한 문단 안 강제 줄 나눔 뒤가 ① ~ ⑳ 로 시작하면 거기서 문단을 나눈다.
/// '※ … (1회)' 줄과 '② 12.16. …' 가 한 문단(Shift+Enter)이라 ② 가 앞 사고에 붙던 것(사용자 2026-12-16).
/// 다른 줄 바꿈(제목 뒤 ※ 줄 등)은 그대로 두어 [`norm`] 이 한 줄로 잇는다
fn split_breaks(lines: &[String]) -> Vec<String> {
    let mut out = vec![];
    let mut acc = false;
    for l in lines {
        let s = t(l);
        if let Some(title) = s.strip_prefix('□') {
            acc = t(title).replace(' ', "").starts_with("주요사고");
        }
        if !acc || !l.contains(BREAKS) {
            out.push(l.clone());
            continue;
        }
        let mut cur = String::new();
        for seg in l.split(BREAKS) {
            let head = t(seg).trim_start_matches(['*', ' ']).trim_start();
            if strip_circled(head).is_some() && !t(&cur).is_empty() {
                out.push(std::mem::take(&mut cur));
            } else if !cur.is_empty() {
                cur.push('\n'); // norm 이 빈칸으로
            }
            cur.push_str(seg);
        }
        out.push(cur);
    }
    out
}

/// '○ (화재) 나머지' → ("(화재)", "나머지"). 괄호가 없으면 ("", 나머지)
fn acc_kind(s: &str) -> (&str, &str) {
    let r = s.trim_start_matches('○').trim_start();
    if r.starts_with('(')
        && let Some(i) = r.find(')')
    {
        return (&r[..=i], r[i + 1..].trim_start());
    }
    ("", r)
}

/// 앞의 ① ~ ⑳ 를 떼고 나머지(없으면 None)
fn strip_circled(s: &str) -> Option<&str> {
    let c = s.chars().next()?;
    ('①'..='⑳')
        .contains(&c)
        .then(|| s[c.len_utf8()..].trim_start())
}

/// 글 앞 날짜 '11.23.' (없으면 None)
fn lead_date(s: &str) -> Option<String> {
    let mut it = s.splitn(3, '.');
    let (a, b) = (it.next()?, it.next()?);
    (!a.is_empty()
        && a.len() <= 2
        && a.chars().all(|c| c.is_ascii_digit())
        && !b.is_empty()
        && b.len() <= 2
        && b.chars().all(|c| c.is_ascii_digit()))
    .then(|| format!("{a}.{b}."))
}

/// 번호 사고 하나 — ' ○ (구분) [날짜] 글'
fn acc_block(kind: &str, body: &str, date: Option<&str>) -> Block {
    let body = match date {
        Some(d) if lead_date(body).is_none() => format!("{d} {body}"),
        _ => body.to_string(),
    };
    let first = [kind, body.as_str()]
        .iter()
        .filter(|x| !x.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    Block {
        title: format!("○ {first}"),
        lines: vec![format!(" ○ {first}")],
    }
}

/// 그날(`yymmdd`) 행안부 일일상황 파일 찾기 — 폴더들(내려받기 · 바탕화면 · 지난번 고른 곳)에서 이름이 그 날짜로 시작하는
/// hwpx · hwp 를 새것부터 열어 보고, 대처상황 · 주요 사고가 읽히는 첫 파일. 맥 파일 이름은 한글이 풀려 있어(NFD) 날짜 · 확장자로만 가린다
pub fn find(dirs: &[std::path::PathBuf], yymmdd: &str) -> Option<std::path::PathBuf> {
    if yymmdd.len() != 6 {
        return None;
    }
    let mut c: Vec<(std::time::SystemTime, std::path::PathBuf)> = vec![];
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else {
            continue;
        };
        for e in rd.flatten() {
            let f = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            let ext = f
                .extension()
                .map(|x| x.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if !name.trim_start().starts_with(yymmdd)
                || !(ext == "hwpx" || ext == "hwp")
                || c.iter().any(|x| x.1 == f)
            {
                continue;
            }
            let t = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            c.push((t, f));
        }
    }
    c.sort_by_key(|x| std::cmp::Reverse(x.0));
    c.into_iter()
        .map(|x| x.1)
        .find(|f| read(f).is_ok_and(|m| !m.blocks.is_empty() || !m.accidents.is_empty()))
}

const WD: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];

/// '12.10.' 의 날짜 — 해는 지난해 · 올해 · 다음 해 가운데 기준일과 가장 가까운 것(12월 보고의 '1.1.' 은 다음 해, 1월 보고의 '12.31.' 은 지난해)
fn date_of(day: NaiveDate, mo: u32, d: u32) -> Option<NaiveDate> {
    (-1..=1)
        .filter_map(|k| NaiveDate::from_ymd_opt(day.year() + k, mo, d))
        .min_by_key(|x| (*x - day).num_days().abs())
}

static DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d{1,2})\.\s?(\d{1,2})\.(\s*\()?").unwrap());

/// 처음 나오는 'M.D.' 에 요일을 붙인다('12.10.08:09' → '12.10.(목)08:09'). 이미 '(' 가 붙어 있으면 그대로
fn add_wd(s: &str, day: NaiveDate) -> String {
    let Some(c) = DATE.captures(s) else {
        return s.to_string();
    };
    let all = c.get(0).unwrap();
    if c.get(3).is_some() {
        return s.to_string();
    }
    let (mo, d) = (c[1].parse().unwrap_or(0), c[2].parse().unwrap_or(0));
    let Some(dt) = date_of(day, mo, d) else {
        return s.to_string();
    };
    format!(
        "{}({}){}",
        &s[..all.end()],
        WD[dt.weekday().num_days_from_monday() as usize],
        &s[all.end()..]
    )
}

static LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^○\s*([^:：()]+(?:\([^()]*\)[^:：()]+)?)(?:\(([^()]*)\))?\s*[:：]\s*").unwrap()
});

/// 대처상황 묶음 줄 하나 → 우리 꼴. '○발생(확진)현황(12.10.): 2건' → '(발생(확진)현황) 12.10.(목) 2건'
fn block_line(l: &str, day: NaiveDate) -> String {
    let lead: String = l.chars().take_while(|c| c.is_whitespace()).collect();
    let s = t(l);
    if !s.starts_with('○') {
        return l.to_string();
    }
    if let Some(c) = LABEL.captures(s) {
        let rest = &s[c.get(0).unwrap().end()..];
        let when = c.get(2).map(|w| add_wd(w.as_str(), day));
        return match when {
            Some(w) => format!("{lead}({}) {w} {rest}", t(&c[1])),
            None => format!("{lead}({}) {rest}", t(&c[1])),
        };
    }
    format!("{lead}{}", t(s.trim_start_matches('○')))
}

/// 사고 첫 줄 → '(화재)12.10.(목)08:09경/…'
fn accident_line(l: &str, day: NaiveDate) -> String {
    let lead: String = l.chars().take_while(|c| c.is_whitespace()).collect();
    format!("{lead}{}", add_wd(t(t(l).trim_start_matches('○')), day))
}

/// 2쪽에 넣을 것 — 앱 옵션(재난대응 훈련 · 기타 조치사항)과 고른 행안부 묶음 · 사고
#[derive(Debug, Clone, Default)]
pub struct Page2 {
    /// 보고 기준일(07시 보고의 그날). 훈련 · 점검 날짜는 그 전날
    pub day: Option<NaiveDate>,
    /// NDMS 정기 훈련 — 종류(한파 · 가축질병 …) · 시각
    pub ndms_kind: String,
    pub ndms_time: String,
    /// 훈련 시군 — 비면 요일 차례([`ndms_sigun`])
    pub ndms_sigun: String,
    /// (기타 조치사항) 글
    pub etc: String,
    pub blocks: Vec<Block>,
    pub accidents: Vec<Block>,
    /// 고른 상자 — 묶음 아래(그 묶음을 안 골랐으면 대처상황 끝에)
    pub panels: Vec<Panel>,
    /// 행안부 일일상황을 받지 못했거나 읽지 못했다 — '특이사항 없음' 대신 빨간 [`MISSING`] 한 줄
    pub missing: bool,
}

/// 행안부 원문이 없는 날 — '특이사항 없음' 은 원문을 읽었는데 사고가 없을 때만 적는다
pub const MISSING: &str = "행안부 일일상황을 받지 못함 — 대처상황 · 주요 사고 직접 확인";
const RED: &str = "#ff0000";

/// NDMS 도 주관 정기 훈련 — 요일마다 3개 시군(우리 보고서 11.13.~12.12. 차례, 30일 가운데 28일 맞음). 일요일은 없다(월요일 보고에 줄 없음)
pub fn ndms_sigun(d: NaiveDate) -> &'static str {
    match d.weekday().num_days_from_monday() {
        0 => "창원, 진주, 통영",
        1 => "사천, 김해, 밀양",
        2 => "거제, 양산, 의령",
        3 => "함안, 창녕, 고성",
        4 => "남해, 하동, 산청",
        5 => "함양, 거창, 합천",
        _ => "",
    }
}

/// '12. 10.(목)' — 우리 서식 1항 날짜 꼴
fn md(d: NaiveDate) -> String {
    format!(
        "{}. {}.({})",
        d.month(),
        d.day(),
        WD[d.weekday().num_days_from_monday() as usize]
    )
}

/// 번호 글자 󰊱 󰊲 … (한컴 글자 U+F02B1~)
pub fn num(i: usize) -> String {
    char::from_u32(0xF02B1 + i as u32)
        .map(String::from)
        .unwrap_or_else(|| format!("{}.", i + 1))
}

pub const FONT: &str = "휴먼명조";
pub const PT: f64 = 13.0;

/// 꼭지 제목(□1 재난대응 …) 글꼴 — HY헤드라인M 15pt(사용자 2026-12-15)
pub const HEAD_FONT: &str = "HY헤드라인M";
pub const HEAD_PT: f64 = 15.0;

/// 제목 줄 — 번호 상자 글자(휴먼명조에 있는 글자)는 그 글꼴 그대로 크기만 15pt, 제목 글은 HY헤드라인M 15pt
fn head_runs(num: &str, title: &str) -> Vec<ParaRun> {
    vec![
        ParaRun {
            pt: Some(HEAD_PT),
            ..piece(num, false)
        },
        ParaRun {
            pt: Some(HEAD_PT),
            font: Some(HEAD_FONT.into()),
            ..piece(&format!(" {title}"), false)
        },
    ]
}

/// ※ · * 표시 글꼴(사용자 — 돋움체 12pt)
pub const MARK_FONT: &str = "돋움체";
pub const MARK_PT: f64 = 12.0;
/// 꼭지 — 1쪽 '기상특보 없음' 앞 파란 동그라미와 같은 색
pub const DOT: &str = "●";
pub const DOT_COLOR: &str = "#466991";
/// 꼭지 크기 — 서식 동그라미(2mm)쯤
pub const DOT_PT: f64 = 10.0;

/// 꼭지 내어쓰기 — 서식 2쪽 훈련 줄(' ' + 타원 + ' ' 뒤 '(' 앞에서 한글 Shift+Tab, 문단 모양 84)과 같은 값(HWPUNIT, 7.55mm)
pub const DOT_HANG_HU: i64 = 2140;
/// 꼭지 앞 · 뒤 빈칸의 자간(%) — 서식 훈련 줄 빈칸 글자 모양(99)과 같게
pub const DOT_SPACE_SPACING: i32 = -10;

/// 꼭지 ● 를 1쪽 동그라미와 같은 도형으로(지름 2mm · 남색 · 선 없음) — 글자 ● 는 칸을 채울 때 바꾼다(사용자 2026-12-14).
/// 서식 2쪽 훈련 줄과 똑같이 — 앞뒤 빈칸 글자, 도형 여백 없음(아래만 1mm 띄움), '(' 앞 내어쓰기 · 양쪽 정렬(사용자 2026-12-18)
pub fn dot() -> jaenan_hwp::Dot {
    jaenan_hwp::Dot {
        ch: '●',
        mm: 2.0,
        rgb: DOT_COLOR.into(),
        lift_mm: 1.0, // 서식 타원 아래 바깥 여백 283
        left_mm: 0.0,
        gap_mm: 0.0,
        hang_hu: Some(DOT_HANG_HU),
        justify: true,
    }
}

fn piece(text: &str, bold: bool) -> ParaRun {
    ParaRun {
        text: text.into(),
        bold,
        pt: Some(PT),
        spacing: 0,
        font: Some(FONT.into()),
        color: None,
    }
}

/// 본문 한 줄 꾸미기 — 앞 칸 그대로, `dot` 이면 파란 꼭지(●), 줄 앞 '(…)' 이름은 굵게(인명/시설피해 · 통제상황 · 국립공원 · 도로 · 조치사항 …),
/// ※ · * 는 돋움체 12pt(2026-12 사용자)
fn styled(l: &str, dot: bool) -> Vec<ParaRun> {
    let mut out = vec![];
    let lead: String = l.chars().take_while(|c| c.is_whitespace()).collect();
    let mut rest = &l[lead.len()..];
    // 꼭지 줄은 서식 훈련 줄처럼 ' ' + 꼭지 + ' ' — 원래 앞 칸은 버린다(내어쓰기는 dot().hang_hu)
    if !lead.is_empty() && !dot {
        out.push(piece(&lead, false));
    }
    if dot {
        let sp = || ParaRun {
            spacing: DOT_SPACE_SPACING,
            ..piece(" ", false)
        };
        out.push(sp());
        out.push(ParaRun {
            color: Some(DOT_COLOR.into()),
            pt: Some(DOT_PT),
            ..piece(DOT, false)
        });
        out.push(sp());
        rest = rest.trim_start();
    }
    // 줄 앞 괄호 이름 — 괄호가 짝이 맞는 데까지(안에 괄호가 또 있어도)
    if rest.starts_with('(') {
        let mut depth = 0;
        for (i, c) in rest.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        out.push(piece(&rest[..=i], true));
                        rest = &rest[i + 1..];
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    out.extend(marks(rest, false));
    out
}

/// 글을 조각으로 — ※ 는 그 자리부터 줄 끝까지(※ 위기경보 '심각' · ※ 기상악화), * 는 그 글자만 돋움체 12pt,
/// 나머지는 휴먼명조 13pt(굵기는 `bold`) — 사용자 2026-12-13 "같은 줄이라도 당구장부터 폰트를 바꿔"
fn marks(s: &str, bold: bool) -> Vec<ParaRun> {
    let mut out = vec![];
    let (s, tail) = match s.find('※') {
        Some(i) => (&s[..i], Some(&s[i..])),
        None => (s, None),
    };
    let mut buf = String::new();
    for c in s.chars() {
        if c == '*' {
            if !buf.is_empty() {
                out.push(piece(&std::mem::take(&mut buf), bold));
            }
            out.push(ParaRun {
                font: Some(MARK_FONT.into()),
                pt: Some(MARK_PT),
                ..piece(&c.to_string(), bold)
            });
        } else {
            buf.push(c);
        }
    }
    if !buf.is_empty() {
        out.push(piece(&buf, bold));
    }
    if let Some(t) = tail {
        out.push(ParaRun {
            font: Some(MARK_FONT.into()),
            pt: Some(MARK_PT),
            ..piece(t, bold)
        });
    }
    out
}

/// 훈련 시군을 적지 않아 요일 차례로 짐작해 넣었으면 로그에 남길 한 줄 — 문서 글은 그대로.
/// 날마다 나오는 말이라 팝업(push_note)으로 띄우지 않는다. 아침 자동은 '[행안부]' 줄이라 텔레그램 글에 실린다
pub fn guess_note(p: &Page2) -> Option<String> {
    let (v, ndms) = train_fields(p);
    let what = &v.iter().find(|x| x.0 == "NDMS내용")?.1;
    (ndms && p.ndms_sigun.trim().is_empty())
        .then(|| format!("어제 훈련 {what} — 요일 차례로 넣은 값(맞는지 확인)"))
}

/// 5~10월 훈련인데 종류가 '한파'(기본값이 남은 것) — 그 칸을 빨간 글씨로
pub fn odd_season(p: &Page2) -> bool {
    let day = p.day.unwrap_or_else(|| chrono::Local::now().date_naive());
    p.ndms_kind.trim() == "한파" && (5..=10).contains(&day.pred_opt().unwrap_or(day).month())
}

/// 2쪽 서식 □1 「재난대응 능력강화 훈련 및 점검 실시」 줄의 누름틀 — 서식에 글꼴 · 크기 그대로 두고 날짜 · 시각 · 내용만(사용자 2026-12-18).
/// NDMS 시군이 없는 날(일요일)은 `None` — 그 문단을 지운다
pub fn train_fields(p: &Page2) -> (Vec<(&'static str, String)>, bool) {
    let day = p.day.unwrap_or_else(|| chrono::Local::now().date_naive());
    let prev = day.pred_opt().unwrap_or(day);
    let sigun = if p.ndms_sigun.trim().is_empty() {
        ndms_sigun(prev).to_string()
    } else {
        p.ndms_sigun.trim().to_string()
    };
    let v = vec![
        ("교신날짜", md(prev)),
        ("NDMS날짜", md(prev)),
        ("NDMS시각", p.ndms_time.trim().to_string()),
        ("NDMS내용", format!("{} / {sigun}", p.ndms_kind.trim())),
    ];
    (v, !sigun.is_empty())
}

/// 2쪽 줄들(줄마다 문단 하나) — 「예방활동」 칸 자리, 서식 □1 훈련 꼭지 다음 □2 부터. 제목 줄은 굵게
pub fn lines(p: &Page2) -> Vec<Vec<ParaRun>> {
    let day = p.day.unwrap_or_else(|| chrono::Local::now().date_naive());
    let mut out = vec![];
    let mut n = 1; // □1 은 서식(훈련 · 점검)
    let mut head = |out: &mut Vec<Vec<ParaRun>>, title: &str| {
        out.push(head_runs(&num(n), title));
        n += 1;
    };
    head(&mut out, "경상남도 안전관리대책 추진현황");
    if !p.etc.trim().is_empty() {
        out.push(styled(&format!(" (기타 조치사항) {}", p.etc.trim()), true));
    }
    // 조각이 있으면 자리 표시 한 줄(원본 '< 제목 >' · 표를 그대로 붙인다), 없으면 제목 줄 + 새 표
    let panel = |out: &mut Vec<Vec<ParaRun>>, i: usize, x: &Panel| {
        if x.frag.0.is_none() {
            out.push(vec![piece(&format!("{CAP_MARK}< {} >", x.caption), true)]);
        }
        out.push(vec![piece(&format!("{BOX_MARK}{i}"), false)]);
    };
    for b in &p.blocks {
        head(&mut out, &b.title);
        for l in &b.lines {
            // ○ 줄이 꼭지 — 파란 동그라미
            out.push(styled(&block_line(l, day), t(l).starts_with('○')));
        }
        for (i, x) in p
            .panels
            .iter()
            .enumerate()
            .filter(|(_, x)| x.block == b.title)
        {
            panel(&mut out, i, x);
        }
    }
    for (i, x) in p
        .panels
        .iter()
        .enumerate()
        .filter(|(_, x)| !p.blocks.iter().any(|b| b.title == x.block))
    {
        panel(&mut out, i, x);
    }
    head(&mut out, "국내 주요 사고");
    if p.missing {
        let mut l = styled(&format!(" {MISSING}"), true);
        for r in l.iter_mut().filter(|r| r.text != DOT) {
            r.color = Some(RED.into());
        }
        out.push(l);
    } else if p.accidents.is_empty() {
        out.push(styled(" 특이사항 없음", true));
    }
    // 사고 하나는 문단 하나 — 행안부 원문의 줄 나눔은 잇는다(둘째 줄부터 '(' 에 맞춰 저절로 넘어가게, 사용자 2026-12-18)
    for a in &p.accidents {
        out.push(styled(&accident_text(&a.lines, day), true));
    }
    out
}

/// 사고 줄들 → 한 문단 글. 첫 줄은 [`accident_line`], 다음 줄은 앞 칸을 떼고 빈칸 하나로 잇는다
fn accident_text(lines: &[String], day: NaiveDate) -> String {
    let mut s = lines
        .first()
        .map(|l| accident_line(l, day))
        .unwrap_or_default();
    for l in lines.iter().skip(1) {
        let l = t(l);
        if l.is_empty() {
            continue;
        }
        if !s.ends_with(' ') && !s.is_empty() {
            s.push(' ');
        }
        s.push_str(l);
    }
    s
}

/// 숫자 토막(쉼표 · 끝 점 뗀 것) — AI 다듬은 글에 원문에 없던 숫자가 생기면 그 줄은 원문으로
fn nums(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    for c in s.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() || (!cur.is_empty() && (c == ',' || c == '.')) {
            if c != ',' {
                cur.push(c);
            }
        } else if !cur.is_empty() {
            out.push(cur.trim_end_matches('.').to_string());
            cur.clear();
        }
    }
    out
}

/// 줄 하나 바꿔 끼우기 — 앞 칸 · 머리표(○ ※ * - ·)는 원문 그대로, 숫자가 새로 생겼거나 비면 원문
fn polish_line(orig: &str, new: &str) -> Option<String> {
    let lead: String = orig.chars().take_while(|c| c.is_whitespace()).collect();
    let body = orig[lead.len()..].to_string();
    // 머리표와 그 뒤 칸까지 원문 그대로('○ (화재)' 는 '○ (화재)', '○발생' 은 '○발생')
    let m0: String = body
        .chars()
        .take_while(|c| matches!(c, '○' | '※' | '*' | '-' | '·' | 'ㅇ'))
        .collect();
    let gap: String = body[m0.len()..]
        .chars()
        .take_while(|c| c.is_whitespace())
        .collect();
    let mark = format!("{m0}{gap}");
    let mut n = new
        .trim()
        .trim_start_matches(['○', '※', '*', '-', '·', 'ㅇ'])
        .trim()
        .to_string();
    if n.is_empty() {
        return None;
    }
    let have = nums(&body);
    if nums(&n).iter().any(|x| !have.contains(x)) {
        return None;
    }
    if !m0.is_empty() {
        n = format!("{mark}{n}");
    }
    Some(format!("{lead}{n}"))
}

/// AI 가 다듬은 2쪽 글(`p2_ai` — `{blocks: [{key, lines}], accidents: [{key, lines}]}`, key = 묶음 제목)을 얹는다.
/// 줄 수가 같은 묶음만, 줄마다 [`polish_line`] 검사를 거친 것만 바꾼다. 바꾼 줄 수를 돌려준다
pub fn polish(m: &mut Mois, ai: &serde_json::Value) -> usize {
    polish_diff(m, ai).len()
}

/// [`polish`] 와 같고, 바뀐 줄마다 (원문, 바뀐 글) — 만든 뒤 확인 창 표(사용자 2026-12-16 "원문 -> 바뀐점")
pub fn polish_diff(m: &mut Mois, ai: &serde_json::Value) -> Vec<(String, String)> {
    let mut n = vec![];
    for (bs, k) in [(&mut m.blocks, "blocks"), (&mut m.accidents, "accidents")] {
        for x in ai[k].as_array().into_iter().flatten() {
            let Some(b) = bs
                .iter_mut()
                .find(|b| Some(b.title.as_str()) == x["key"].as_str())
            else {
                continue;
            };
            let new: Vec<&str> = x["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|l| l.as_str())
                .collect();
            if new.len() != b.lines.len() {
                continue;
            }
            for (o, nw) in b.lines.iter_mut().zip(new) {
                if let Some(l) = polish_line(o, nw)
                    && &l != o
                {
                    n.push((o.trim().to_string(), l.trim().to_string()));
                    *o = l;
                }
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_다듬기는_줄수_숫자_머리표를_지킨다() {
        let mut m = Mois {
            blocks: vec![Block {
                title: "AI 대처상황".into(),
                lines: vec![
                    "  ○(발생현황) 12.10. 2건 발생하였으며 현재 방역 조치를 실시하고 있음".into(),
                    "   - 이동제한 조치를 실시하였음".into(),
                ],
            }],
            accidents: vec![Block {
                title: "○(화재) x".into(),
                lines: vec!["○(화재) 12.12. 3명 부상".into()],
            }],
            panels: vec![],
        };
        let ai = serde_json::json!({
            "blocks": [{"key": "AI 대처상황", "lines": ["○(발생현황) 12.10. 2건, 방역 중", "이동제한 실시"]}],
            // 원문에 없던 숫자(5명) — 그 줄은 원문
            "accidents": [{"key": "○(화재) x", "lines": ["(화재) 12.12. 5명 부상"]}]
        });
        assert_eq!(polish(&mut m, &ai), 2);
        assert_eq!(m.blocks[0].lines[0], "  ○(발생현황) 12.10. 2건, 방역 중");
        assert_eq!(m.blocks[0].lines[1], "   - 이동제한 실시");
        assert_eq!(m.accidents[0].lines[0], "○(화재) 12.12. 3명 부상");
        // 머리표 뒤 칸은 원문대로 — 글이 같으면 바뀐 것이 아니다
        let mut m3 = Mois {
            blocks: vec![Block {
                title: "t".into(),
                lines: vec!["  ○ (화재) 불".into(), "  * 주".into()],
            }],
            accidents: vec![],
            panels: vec![],
        };
        let same = serde_json::json!({"blocks": [{"key": "t", "lines": ["○(화재) 불", "*주"]}]});
        assert_eq!(polish(&mut m3, &same), 0);
        // 줄 수가 다르면 그 묶음은 그대로
        let mut m2 = m.clone();
        let bad = serde_json::json!({"blocks": [{"key": "AI 대처상황", "lines": ["하나로"]}]});
        assert_eq!(polish(&mut m2, &bad), 0);
    }

    #[test]
    fn 날짜로_시작하는_파일만_찾는다() {
        let d = std::env::temp_dir().join(format!("mois_find_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("261211 일일상황.hwpx"), b"not a hwpx").unwrap();
        std::fs::write(d.join("261211 메모.txt"), b"x").unwrap();
        // 읽히지 않는 hwpx 뿐이면 없음 · 날짜 꼴이 아니면 없음
        assert_eq!(find(std::slice::from_ref(&d), "261211"), None);
        assert_eq!(find(std::slice::from_ref(&d), "2612"), None);
        assert_eq!(find(&[d.join("없는곳")], "261211"), None);
        std::fs::remove_dir_all(&d).ok();
    }

    fn sample() -> Vec<String> {
        [
            "1. 기상상황",
            "2. 주요 재난안전 관리상황",
            "□ 12.8.~10일 대설‧강수 대처상황 ※행안부대설‧강수초기대응반 가동(12.10. 04:00~18:00)",
            " ○인명/시설피해(12.10. 18시): 없음잠정   ※ (소방) 20건",
            " ○통제상황(05시):(여객선)1개항로1척(울릉~독도) ※기상악화",
            "    (국립공원)2개공원 38개구간(태백21,설악17) ※시설물점검",
            "< 한랭질환 응급실감시체계 운영 현황 >",
            "",
            "□ 구제역(FMD) 대처상황       ※ 위기경보 ´심각´",
            " ○발생(확진)현황(12.10.): 2건*(경기 안성)",
            " ○조치사항:(농식품부) 발생농장 차량 등 출입차단",
            "      (행안부) 지대본 운영 철저",
            "□ 주요 사고",
            " ○(화재)12.10.08:09경/서울광진구광장동/연기발생(완진10:08)/인명피해없음",
            "   ※안전안내문자발송(2회)",
            " ○(지진)12.10.20:58경/제주 제주시 서쪽 57km 해역",
            "< (행안부)자연재난실장,현장점검(12.10.) >",
            "",
            "참고. 기상상황",
            "□ 기상특보",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    }

    #[test]
    fn 요일은_가장_가까운_해로() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        // 12월 보고의 1월은 다음 해 — 2027-01-01 은 금요일(2026-01-01 은 목요일)
        assert_eq!(add_wd("해맞이(1.1.)", d(2026, 12, 31)), "해맞이(1.1.(금))");
        // 1월 보고의 12월은 지난해
        assert_eq!(add_wd("12.31. 08:09", d(2027, 1, 1)), "12.31.(목) 08:09");
        assert_eq!(add_wd("12.10.08:09", d(2026, 12, 11)), "12.10.(목)08:09");
        // 없는 날짜는 되는 해만 — 2.29. 는 2028 년에만
        assert_eq!(date_of(d(2027, 12, 30), 2, 29), Some(d(2028, 2, 29)));
        assert_eq!(date_of(d(2026, 3, 1), 2, 29), None);
        assert_eq!(add_wd("12.10.(목)", d(2026, 12, 11)), "12.10.(목)");
    }

    #[test]
    fn 행안부를_못_받으면_특이사항_없음을_적지_않는다() {
        let text =
            |p: &Page2| -> String { lines(p).iter().flatten().map(|r| r.text.as_str()).collect() };
        let day = NaiveDate::from_ymd_opt(2026, 12, 27);
        let p = Page2 {
            day,
            missing: true,
            ..Default::default()
        };
        assert!(text(&p).contains(MISSING) && !text(&p).contains("특이사항 없음"));
        assert!(
            lines(&p)
                .iter()
                .flatten()
                .any(|r| r.text.contains("받지 못함") && r.color.as_deref() == Some(RED))
        );
        // 읽었는데 사고가 없으면 예전 그대로
        let p = Page2 {
            day,
            ..Default::default()
        };
        assert!(text(&p).contains("특이사항 없음") && !text(&p).contains("받지 못함"));
    }

    #[test]
    fn 요일로_짐작한_훈련은_알린다() {
        let p = |y, m, d, sigun: &str| Page2 {
            day: NaiveDate::from_ymd_opt(y, m, d),
            ndms_kind: "한파".into(),
            ndms_time: "11:00".into(),
            ndms_sigun: sigun.into(),
            ..Default::default()
        };
        let n = guess_note(&p(2026, 12, 27, "")).unwrap(); // 어제 = 토요일
        assert!(n.contains("한파 / 함양, 거창, 합천"), "{n}");
        assert!(
            guess_note(&p(2026, 12, 27, "창원, 진주")).is_none(),
            "직접 적은 값"
        );
        assert!(
            guess_note(&p(2026, 12, 28, "")).is_none(),
            "일요일은 훈련 줄이 없다"
        );
        assert!(!odd_season(&p(2026, 12, 27, "")) && odd_season(&p(2026, 7, 2, "")));
    }

    #[test]
    fn 동그라미_번호는_저마다_다른_사고() {
        let l: Vec<String> = [
            "2. 주요 재난안전",
            "□ 주요 사고",
            " ○ (화재) ① 11.23. 20:04경 / 부산 사하구 단독주택 화재 / 사망 3명",
            "    ② 11.24. 02:06경 / 경기 고양시 아파트 화재 / 중상 1명",
            "     ※ 재난문자 1회",
            " ○ (사업장사고) 11.23. 2건(경남1, 충남1) / 사망 2명",
            "     ① 15:34경 / 경남 창원시 용원동 / 트레일러 부딪힘 / 사망 1명",
            "     ② 15:40경 / 충남 부여군 / 크레인 깔림 / 사망 1명",
            " ○ (산불) 11.26. 완진 2건*(경기, 충남)       ※ 인명피해 없음",
            "    * ① 경기 안성시 대덕면(15:41~16:11)",
            "② 충남 태안군 원북면(17:04~17:50)",
            " ○ (교통사고) 11.23. 09:53경 / 강원 횡성군 / 다중 추돌 / 경상 30명",
            "참고 1. 기상 상황",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let m = parse(&l);
        let t: Vec<&str> = m.accidents.iter().map(|a| a.lines[0].as_str()).collect();
        assert_eq!(
            t,
            vec![
                " ○ (화재) 11.23. 20:04경 / 부산 사하구 단독주택 화재 / 사망 3명",
                " ○ (화재) 11.24. 02:06경 / 경기 고양시 아파트 화재 / 중상 1명",
                " ○ (사업장사고) 11.23. 15:34경 / 경남 창원시 용원동 / 트레일러 부딪힘 / 사망 1명",
                " ○ (사업장사고) 11.23. 15:40경 / 충남 부여군 / 크레인 깔림 / 사망 1명",
                " ○ (산불) 11.26. 경기 안성시 대덕면(15:41~16:11)",
                " ○ (산불) 11.26. 충남 태안군 원북면(17:04~17:50)",
                " ○ (교통사고) 11.23. 09:53경 / 강원 횡성군 / 다중 추돌 / 경상 30명",
            ]
        );
        // ② 아래 ※ 줄은 ② 사고에
        assert_eq!(m.accidents[1].lines.len(), 2);
        // 제목(열쇠)이 겹치지 않는다
        let mut k: Vec<&str> = m.accidents.iter().map(|a| a.title.as_str()).collect();
        k.dedup();
        assert_eq!(k.len(), 7);
    }

    #[test]
    fn 강제_줄_나눔_뒤_번호도_다른_사고() {
        // 한글 Shift+Enter(강제 줄 나눔) → '\n'. 윈도 '\r\n' · 옛 맥 '\r' 도 같다
        for br in ["\n", "\r\n", "\r", "\u{2028}"] {
            let l: Vec<String> = vec![
                "2. 주요 재난안전".into(),
                "□ 주요 사고".into(),
                format!(
                    " ○ (화재) ① 12.15. 10:39경 / 경기 안성시 원곡면 / 공장 화재 / 인명피해 없음{br} ※ 자력 대피(4명), 소방 대응1단계 / 안전안내문자 발송(1회){br}② 12.16. 03:29경 / 서울 서대문구 남가좌동 / 주택 화재 / 중상 5명"
                ),
                "참고 1. 기상 상황".into(),
            ];
            let m = parse(&l);
            assert_eq!(m.accidents.len(), 2, "{br:?}");
            assert_eq!(
                m.accidents[0].lines[0],
                " ○ (화재) 12.15. 10:39경 / 경기 안성시 원곡면 / 공장 화재 / 인명피해 없음 ※ 자력 대피(4명), 소방 대응1단계 / 안전안내문자 발송(1회)"
            );
            assert_eq!(
                m.accidents[1].lines[0],
                " ○ (화재) 12.16. 03:29경 / 서울 서대문구 남가좌동 / 주택 화재 / 중상 5명"
            );
        }
    }

    #[test]
    fn 사고_밖_줄_나눔은_그대로_잇는다() {
        let l: Vec<String> = [
            "2. 주요 재난안전",
            "□ 대처상황",
            " ○ (날씨) 오늘 맑음\n① 내일 비",
            "참고",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let m = parse(&l);
        assert_eq!(m.blocks[0].lines, vec![" ○ (날씨) 오늘 맑음 ① 내일 비"]);
    }

    #[test]
    fn 행안부_묶음과_사고를_나눈다() {
        let m = parse(&sample());
        assert_eq!(m.blocks.len(), 2);
        assert!(m.blocks[0].title.starts_with("12.8.~10일 대설"));
        assert_eq!(m.blocks[0].lines.len(), 3, "< > 꼬리표 뒤는 뺀다");
        assert_eq!(m.blocks[1].lines.len(), 3);
        assert_eq!(m.accidents.len(), 2);
        assert_eq!(m.accidents[0].lines.len(), 2);
        assert_eq!(
            m.accidents[1].lines.len(),
            1,
            "현장점검 꼬리표는 사고가 아니다"
        );
    }

    #[test]
    fn 우리_꼴로_바꾼다() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        assert_eq!(
            block_line(" ○발생(확진)현황(12.10.): 2건*(경기 안성)", d),
            " (발생(확진)현황) 12.10.(목) 2건*(경기 안성)"
        );
        assert_eq!(
            block_line(" ○인명/시설피해(12.10. 18시): 없음잠정", d),
            " (인명/시설피해) 12.10.(목) 18시 없음잠정"
        );
        assert_eq!(
            block_line(" ○조치사항:(농식품부) 출입차단", d),
            " (조치사항) (농식품부) 출입차단"
        );
        assert_eq!(
            accident_line(" ○(화재)12.10.08:09경/서울", d),
            " (화재)12.10.(목)08:09경/서울"
        );
        assert_eq!(
            accident_line(" ○(화재)12.1.(화) 22:53경", d),
            " (화재)12.1.(화) 22:53경"
        );
        // 1월 보고서의 12월 사고는 지난해
        let j = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert_eq!(
            accident_line("○(화재)12.31.23:00경", j),
            "(화재)12.31.(목)23:00경"
        );
    }

    #[test]
    fn 둘째_쪽_줄() {
        let m = parse(&sample());
        let p = Page2 {
            day: NaiveDate::from_ymd_opt(2026, 12, 11),
            ndms_kind: "한파".into(),
            ndms_time: "11:00".into(),
            etc: "교통안전 모니터링 철저".into(),
            blocks: vec![m.blocks[1].clone()],
            accidents: m.accidents.clone(),
            ..Default::default()
        };
        let txt: Vec<String> = lines(&p)
            .iter()
            .map(|r| r.iter().map(|x| x.text.as_str()).collect())
            .collect();
        // □1 훈련 · 점검은 서식 글 — 칸 값만(날짜는 보고 전날)
        let (train, ndms) = train_fields(&p);
        assert!(ndms);
        assert_eq!(
            train,
            vec![
                ("교신날짜", "12. 10.(목)".to_string()),
                ("NDMS날짜", "12. 10.(목)".to_string()),
                ("NDMS시각", "11:00".to_string()),
                ("NDMS내용", "한파 / 함안, 창녕, 고성".to_string()),
            ]
        );
        // 일요일 훈련 없음(월요일 보고) — NDMS 줄을 지운다
        let mon = Page2 {
            day: NaiveDate::from_ymd_opt(2026, 12, 14),
            ..Default::default()
        };
        assert!(!train_fields(&mon).1);
        assert!(txt[0].starts_with('\u{F02B2}'), "{txt:?}");
        // 꼭지 줄은 서식 훈련 줄처럼 ' ' + 꼭지 + ' '
        assert_eq!(txt[1], " ● (기타 조치사항) 교통안전 모니터링 철저");
        assert!(txt[2].starts_with("\u{F02B3} 구제역"));
        assert!(txt[6].starts_with("\u{F02B4} 국내 주요 사고"), "{txt:?}");
        assert_eq!(
            txt[7],
            " ● (화재)12.10.(목)08:09경/서울광진구광장동/연기발생(완진10:08)/인명피해없음 ※안전안내문자발송(2회)"
        );
        // 글꼴 — ※ · * 만 돋움체 12pt, 나머지는 휴먼명조 13pt. 꼭지는 파란색, 줄 앞 괄호 이름은 굵게
        let all: Vec<ParaRun> = lines(&p).into_iter().flatten().collect();
        assert!(
            all.iter()
                .all(|r| if r.text.starts_with('※') || r.text == "*" {
                    r.font.as_deref() == Some(MARK_FONT) && r.pt == Some(MARK_PT)
                } else if r.text == DOT {
                    r.pt == Some(DOT_PT)
                } else if r.pt == Some(HEAD_PT) {
                    // 꼭지 제목 — 번호 상자는 휴먼명조, 제목 글은 HY헤드라인M, 둘 다 15pt
                    matches!(r.font.as_deref(), Some(FONT) | Some(HEAD_FONT))
                } else {
                    r.font.as_deref() == Some(FONT) && r.pt == Some(PT)
                })
        );
        assert!(all.iter().any(|r| r.text == "(화재)" && r.bold));
        assert!(
            all.iter()
                .filter(|r| r.text == DOT)
                .all(|r| r.color.as_deref() == Some(DOT_COLOR))
        );
    }

    /// 행안부 원문에서 줄이 나뉜 사고도 문단 하나로 — 둘째 줄 앞 칸은 떼고 빈칸 하나로 잇는다(사용자 2026-12-18)
    #[test]
    fn 사고는_한_문단() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let s = accident_text(
            &[
                "○(안전사고) 12.17. 14:12경 / 경기 평택시 청북읍 / 위험물 보관창고에서".into(),
                "    지게차가 이동하던 중 선반 충돌·무너짐 / 잠정부상 1명".into(),
                "   ".into(),
            ],
            day,
        );
        assert_eq!(
            s,
            "(안전사고) 12.17.(목) 14:12경 / 경기 평택시 청북읍 / 위험물 보관창고에서 지게차가 이동하던 중 선반 충돌·무너짐 / 잠정부상 1명"
        );
    }

    #[test]
    fn 제목_중간_당구장() {
        let r = marks(
            "\u{F02B4} 조류인플루엔자(AI) 대처상황 ※ 위기경보 '심각'(26.10.20.~)",
            true,
        );
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].font.as_deref(), Some(FONT));
        assert_eq!(r[1].text, "※ 위기경보 '심각'(26.10.20.~)");
        assert!(r[1].bold && r[1].font.as_deref() == Some(MARK_FONT) && r[1].pt == Some(MARK_PT));
        assert_eq!(marks("\u{F02B1} 국내 주요 사고", true).len(), 1);
    }

    #[test]
    fn 줄_꾸미기() {
        let r = styled(" (통제상황) 05시 (여객선) 1척 ※ 기상악화", true);
        let ts: Vec<(&str, bool)> = r.iter().map(|x| (x.text.as_str(), x.bold)).collect();
        assert_eq!(
            ts,
            vec![
                (" ", false),
                ("●", false),
                (" ", false),
                ("(통제상황)", true),
                (" 05시 (여객선) 1척 ", false),
                ("※ 기상악화", false)
            ]
        );
        let r = styled("    (국토부·도로공사) 제설작업*(예비살포 등)", false);
        assert!(r.iter().any(|x| x.text == "(국토부·도로공사)" && x.bold));
        assert!(
            r.iter()
                .any(|x| x.text == "*" && x.font.as_deref() == Some(MARK_FONT))
        );
        assert!(!r.iter().any(|x| x.text == DOT));
    }

    #[test]
    fn 상자는_제목_뒤_표를_읽고_한랭_경남만_기본() {
        let it = |t: &str, tb: &[&str]| -> (String, Vec<Vec<String>>) {
            (
                t.into(),
                if tb.is_empty() {
                    vec![]
                } else {
                    vec![tb.iter().map(|x| x.to_string()).collect()]
                },
            )
        };
        let items = vec![
            it("1. 기상 현황", &[]),
            it("< 앞쪽 표 >", &[]),
            it("", &["앞 — 읽지 않음"]),
            it("2. 주요 재난안전 관리상황", &[]),
            it("□ 대설 등 대처상황", &[]),
            it("○ 통제상황: 여객선", &[]),
            it("< 한랭질환 응급실감시체계 운영 현황 >", &[]),
            it("", &["▪한랭질환 1명\n** 12.13. 청주", "  ※ 누계 24명"]),
            it("< 일일 전력수급 전망: 안정적 >", &[]),
            it("", &["▪(전력수요) 80.6GW"]),
            it("○ 다른 줄", &[]),
            it("", &["제목 없는 표 — 상자 아님"]),
            it("□ 주요 사고", &[]),
            it("< 경남도 대책회의 >", &[]),
            it("", &["▪점검"]),
            it("참고 1", &[]),
            it("< 참고 뒤 >", &[]),
            it("", &["읽지 않음"]),
        ];
        let ps = panels(&items);
        let caps: Vec<&str> = ps.iter().map(|x| x.caption.as_str()).collect();
        assert_eq!(
            caps,
            [
                "한랭질환 응급실감시체계 운영 현황",
                "일일 전력수급 전망: 안정적",
                "경남도 대책회의"
            ]
        );
        assert_eq!(ps[0].block, "대설 등 대처상황");
        assert_eq!(
            ps[0].lines,
            ["▪한랭질환 1명", "** 12.13. 청주", "  ※ 누계 24명"]
        );
        assert_eq!(ps[2].block, "주요 사고");
        // 고르기 — 저장 > AI > 기본 규칙
        let names = |v: Vec<Panel>| v.into_iter().map(|x| x.caption).collect::<Vec<_>>();
        assert_eq!(
            names(pick_panels(ps.clone(), None, None)),
            ["한랭질환 응급실감시체계 운영 현황", "경남도 대책회의"]
        );
        let ai = serde_json::json!(["일일 전력수급 전망: 안정적"]);
        assert_eq!(
            names(pick_panels(ps.clone(), None, Some(&ai))),
            ["일일 전력수급 전망: 안정적"]
        );
        let saved = serde_json::json!([]);
        assert!(pick_panels(ps.clone(), Some(&saved), Some(&ai)).is_empty());
    }

    #[test]
    fn 고른_상자는_묶음_아래_표시_줄로() {
        let p = Page2 {
            blocks: vec![Block {
                title: "대설 등 대처상황".into(),
                lines: vec!["○ 통제상황: 여객선".into()],
            }],
            panels: vec![
                Panel {
                    block: "대설 등 대처상황".into(),
                    caption: "한랭질환".into(),
                    lines: vec!["▪1명".into()],
                    ..Default::default()
                },
                Panel {
                    block: "주요 사고".into(),
                    caption: "경남도 회의".into(),
                    lines: vec!["▪점검".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let txt: Vec<String> = lines(&p)
            .iter()
            .map(|r| r.iter().map(|x| x.text.as_str()).collect())
            .collect();
        let at = |s: &str| txt.iter().position(|l| l.contains(s)).unwrap();
        assert!(at("통제상황") < at("< 한랭질환 >"));
        assert_eq!(txt[at("< 한랭질환 >") + 1], format!("{BOX_MARK}0"));
        assert!(
            at("< 경남도 회의 >") < at("국내 주요 사고"),
            "묶음이 없으면 대처상황 끝에"
        );
        assert_eq!(txt[at("< 경남도 회의 >") + 1], format!("{BOX_MARK}1"));
    }
}
