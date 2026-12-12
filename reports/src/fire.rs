//! 일일상황보고 1쪽 「재난안전 상황관리 현황」 — 경남소방 「소방활동 일일상황보고(…06시 기준)」 hwpx 를 읽어 채운다(2026-12 사용자).
//!
//! - 「□ 상황처리현황 N건 (화재 · 구조 · 구급 · 생활안전 · 구급상담)」 — 소방 갈래마다 'N건' 에 파란 '*창원 M' 을 더한다
//!   (경남소방 수에 창원소방본부 수가 따로 붙어 있다 — 화재 7 · *창원 1 → 8).
//! - 사건 · 사고 표 — 화재 · 구조 · 구급 항목(`(교통사고) 08:41, 양산시 명  동『승용차와 SUV 충돌』경상 1명(여/60대)` ·
//!   `(농막) 진주시 수곡면『거주용 농막』재산피해 21,375천원` + `- 10:07~11:38, 원인, 피해`)을 나눠 읽고([`parse`]),
//!   사용자가 고른 4~5개만 우리 서식 꼴로 옮긴다([`Row`]). 날짜는 보고 기간(【… 06:00 ~ … 06:00】)에서 — 06시 앞이면 끝 날.

use chrono::{Datelike, NaiveDate};
use regex::Regex;
use std::sync::LazyLock;

/// 소방 갈래 차례 — 화재 · 구조 · 구급 · 생활안전 · 구급상담
pub const KINDS: [&str; 5] = ["화재", "구조", "구급", "생활안전", "구급상담"];

/// 소방 항목 하나(화재 · 구조 · 구급)
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    /// 고르기 열쇠 — 소방 글 첫 줄 그대로(앞뒤 빈칸 뗌)
    pub id: String,
    /// 소방 갈래(화재 · 구조 · 구급)
    pub sec: String,
    /// 괄호 이름(교통사고 · 심정지 · 공장 …, 빈칸 뗌)
    pub label: String,
    pub date: Option<NaiveDate>,
    /// 신고(발생) 시각 'HH:MM'
    pub time: String,
    /// 화재 완진 시각
    pub out: Option<String>,
    /// 시군 읍면동('명  동' → '명동')
    pub place: String,
    /// 『』 안
    pub what: String,
    /// 화재 원인
    pub cause: String,
    /// 화재 피해 내용
    pub detail: String,
    /// (인명) — '경상 1명' · '-' · '확인'
    pub people: String,
    /// 인명 아래 '(여/60대)'
    pub who: String,
    /// (재산) — '21,375천원' · '-'
    pub money: String,
    /// 소방 글 그대로(대화상자 미리보기)
    pub raw: Vec<String>,
}

/// 읽은 소방 문서
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fire {
    /// 보고 기간 시작 · 끝 날(【… 06:00 ~ … 06:00】)
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
    /// 갈래마다 (경남소방 건수, *창원 건수) — [`KINDS`] 차례
    pub counts: [(u32, u32); 5],
    pub items: Vec<Item>,
    /// 읽다 이상한 것 — 못 찾은 갈래 등(앱이 📢 로 띄운다). 건수가 말없이 0 이 되지 않게
    pub warn: Vec<String>,
    /// 옮기지 않은 항목 수(자살 · 시건개방 · 임산부 — [`skip`])
    pub skipped: usize,
}

impl Fire {
    /// 갈래마다 합(경남 + 창원)
    pub fn sums(&self) -> [u32; 5] {
        self.counts.map(|(a, b)| a + b)
    }
    pub fn total(&self) -> u32 {
        self.sums().iter().sum()
    }
    /// '(화재 8, 구조 77, 구급 367, 생활안전 49, 구급상담 156)'
    pub fn summary(&self) -> String {
        let s = self.sums();
        format!(
            "(화재 {}, 구조 {}, 구급 {}, 생활안전 {}, 구급상담 {})",
            s[0], s[1], s[2], s[3], s[4]
        )
    }
}

/// 소방 hwpx 를 열어 나눈다
pub fn read(path: &std::path::Path) -> Result<Fire, String> {
    let doc = jaenan_hwp::Doc::open_path(path)?;
    let f = parse(&doc.all_lines());
    if f.start.is_none() && f.items.is_empty() && f.total() == 0 {
        return Err("소방활동 일일상황보고 꼴이 아닙니다(기간 · 갈래를 못 찾음)".into());
    }
    Ok(f)
}

fn num(s: &str) -> u32 {
    s.replace(',', "").parse().unwrap_or(0)
}

/// 빈칸 · 한글 고정폭 빈칸 고르기 — 둘 이상 붙은 빈칸은 맞춤용이라 지운다('명  동' → '명동'), 하나는 둔다
fn tidy(s: &str) -> String {
    static SP2: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \u{2007}\u{3000}]{2,}").unwrap());
    let s = s.replace(['\u{2007}', '\u{3000}', '\t'], " ");
    let s = SP2.replace_all(s.trim(), "").to_string();
    // '진 례 면' — 한 글자씩 띄운 이름은 붙인다
    let mut out: Vec<String> = vec![];
    let mut prev_one = false;
    for w in s.split(' ').filter(|w| !w.is_empty()) {
        let one = w.chars().count() == 1;
        match out.last_mut() {
            Some(l) if one && prev_one => l.push_str(w),
            _ => out.push(w.to_string()),
        }
        prev_one = one;
    }
    out.join(" ")
}

static PERIOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d{4})\.\s*(\d{1,2})\.\s*(\d{1,2})\.[^~]*~\s*(\d{1,2})\.\s*(\d{1,2})\.").unwrap()
});
static HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(화\s*재|구\s*조|구\s*급|생\s*활\s*안\s*전|구\s*급\s*상\s*담)\s*:\s*([\d,]+)\s*건",
    )
    .unwrap()
});
static CW: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"창원\s*([\d,]+)").unwrap());
static ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\(([^)]*)\)\s*(?:(\d{1,2}:\d{2})\s*(?:[~∼]\s*(\d{1,2}:\d{2}))?\s*,\s*)?([^『]*)『([^』]*)』\s*(.*)$").unwrap()
});
static TIMES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^-?\s*(\d{1,2}:\d{2})\s*(?:[~∼]\s*(\d{1,2}:\d{2}))?\s*,?\s*(.*)$").unwrap()
});
static PEOPLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"((?:사망|부상|경상|중상|심정지|구조|임부|사상)\s*\d+\s*명(?:\s*\([^)]*\))?)")
        .unwrap()
});
static MONEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"재산피해\s*([\d,]+\s*천원)").unwrap());

fn sec_of(h: &str) -> usize {
    let h: String = h.chars().filter(|c| !c.is_whitespace()).collect();
    KINDS.iter().position(|k| *k == h).unwrap_or(0)
}

/// 'HH:MM' 이 06시 앞이면 보고 기간 끝 날, 아니면 시작 날
fn day_of(start: Option<NaiveDate>, end: Option<NaiveDate>, hm: &str) -> Option<NaiveDate> {
    let (h, m) = hm.split_once(':')?;
    let mins = h.trim().parse::<u32>().ok()? * 60 + m.trim().parse::<u32>().ok()?;
    if mins < 360 {
        end.or(start)
    } else {
        start.or(end)
    }
}

/// '경상 1명(여/60대)' → ('경상 1명', '(여/60대)'). 없으면 '-' · 인적만 있으면 '확인'
/// 여럿이면 다 — '사망 1명(남/50대), 부상 2명(여/30대)' → ('사망 1명, 부상 2명', '(남/50대) (여/30대)')
fn split_people(rest: &str) -> (String, String) {
    let (mut what, mut who) = (vec![], vec![]);
    for c in PEOPLE.captures_iter(rest) {
        let all = c[1].trim();
        match all.find('(') {
            Some(i) => {
                what.push(all[..i].trim().to_string());
                who.push(all[i..].trim().to_string());
            }
            None => what.push(all.to_string()),
        }
    }
    if !what.is_empty() {
        return (what.join(", "), who.join(" "));
    }
    static WHO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\([남여][^)]*\)").unwrap());
    if let Some(m) = WHO.find(rest) {
        return ("확인".into(), m.as_str().to_string());
    }
    ("-".into(), String::new())
}

/// 1쪽 표에 옮기지 않는 항목(사용자 2026-12-12) — 자살 · 시건개방 · 임산부. 괄호 이름이나 『』 안에 있으면 뺀다(건수는 그대로)
pub fn skip(label: &str, what: &str) -> bool {
    const NO: [&str; 5] = ["자살", "시건개방", "시건", "임산부", "임부"];
    let l: String = label.chars().filter(|c| !c.is_whitespace()).collect();
    let w: String = what.chars().filter(|c| !c.is_whitespace()).collect();
    NO.iter().any(|k| l.contains(k)) || w.contains("자살") || w.contains("시건개방")
}

/// 본문 줄(표 · 글상자 안까지) → 기간 · 갈래 건수 · 항목. 「국내 주요재난」부터는 읽지 않는다(경남 밖)
pub fn parse(lines: &[String]) -> Fire {
    let mut f = Fire::default();
    let mut sec: Option<usize> = None;
    let mut seen = [false; 5];
    // 뺀 항목의 다음 줄('- …' · '※ …')이 앞 항목에 붙지 않게
    let mut skipping = false;
    for raw in lines {
        let l = raw.replace('\u{2007}', " ");
        let s = l.trim();
        if s.is_empty() {
            continue;
        }
        if f.start.is_none()
            && s.contains('【')
            && let Some(c) = PERIOD.captures(s)
        {
            let y: i32 = c[1].parse().unwrap_or(2000);
            let (m1, d1, m2, d2) = (num(&c[2]), num(&c[3]), num(&c[4]), num(&c[5]));
            f.start = NaiveDate::from_ymd_opt(y, m1, d1);
            f.end = NaiveDate::from_ymd_opt(if m2 < m1 { y + 1 } else { y }, m2, d2);
            continue;
        }
        if s.replace(' ', "").starts_with("국내주요") {
            break;
        }
        if let Some(c) = HEAD.captures(s) {
            let k = sec_of(&c[1]);
            sec = Some(k);
            seen[k] = true;
            skipping = false;
            f.counts[k].0 = num(&c[2]);
            if let Some(w) = CW.captures(s) {
                f.counts[k].1 = num(&w[1]);
            }
            continue;
        }
        // 갈래 줄과 떨어진 '*창원 1'(화재 줄이 글상자에 있을 때) — 지금 갈래, 아직 없으면 화재
        if s.trim_start_matches(['*', ' ']).starts_with("창원")
            && let Some(w) = CW.captures(s)
        {
            f.counts[sec.unwrap_or(0)].1 = num(&w[1]);
            continue;
        }
        let Some(k) = sec else { continue };
        if k > 2 {
            continue; // 생활안전 · 구급상담은 항목을 옮기지 않는다
        }
        if skipping && (s.starts_with('-') || s.starts_with('※')) {
            continue;
        }
        if s.starts_with('-') {
            // 화재 둘째 줄 — '- 10:07~11:38, 원인, 피해 내용'
            if let Some(it) = f.items.last_mut()
                && it.sec == "화재"
                && let Some(c) = TIMES.captures(s)
            {
                it.time = c[1].to_string();
                it.out = c.get(2).map(|x| x.as_str().to_string());
                let rest = c[3].replace(",,", ",");
                let (mut cause, mut detail) = split_cause(&rest);
                // '(자체진화)' 같은 괄호 글은 원인이 아니다 — 다음 토막이 원인
                if cause.starts_with('(') && cause.ends_with(')') {
                    (cause, detail) = split_cause(&detail);
                }
                it.cause = cause;
                it.detail = detail;
                it.raw.push(s.to_string());
            }
            continue;
        }
        if s.starts_with('※') {
            if let Some(it) = f.items.last_mut() {
                it.raw.push(s.to_string());
            }
            continue;
        }
        let Some(c) = ITEM.captures(s) else { continue };
        let label: String = c[1].chars().filter(|c| !c.is_whitespace()).collect();
        skipping = skip(&label, &c[5]);
        if skipping {
            f.skipped += 1;
            continue;
        }
        let rest = c[6].trim().to_string();
        let mut it = Item {
            id: s.to_string(),
            sec: KINDS[k].to_string(),
            label,
            time: c.get(2).map(|x| x.as_str().to_string()).unwrap_or_default(),
            out: c.get(3).map(|x| x.as_str().to_string()),
            place: tidy(&c[4]),
            what: c[5].trim().to_string(),
            raw: vec![s.to_string()],
            ..Default::default()
        };
        let (p, w) = split_people(&rest);
        it.people = p;
        it.who = w;
        it.money = MONEY
            .captures(&rest)
            .map(|m| m[1].replace(' ', ""))
            .unwrap_or_else(|| "-".into());
        f.items.push(it);
    }
    let (st, en) = (f.start, f.end);
    for it in &mut f.items {
        it.date = day_of(st, en, &it.time);
    }
    // H2 — 갈래 줄을 못 찾으면 그 건수는 0 이 아니라 '모름' — 알린다(소방 문서 꼴이 바뀌었을 수 있다)
    let miss: Vec<&str> = KINDS
        .iter()
        .zip(seen)
        .filter(|(_, s)| !s)
        .map(|(k, _)| *k)
        .collect();
    if !miss.is_empty() && seen.iter().any(|s| *s) {
        f.warn.push(format!(
            "소방 문서에서 {} 건수 줄을 찾지 못해 0 으로 넣었습니다 — 소방 문서 꼴이 바뀌었을 수 있으니 상황처리현황 건수를 확인하세요",
            miss.join(" · ")
        ));
    }
    if f.start.is_none() && seen.iter().any(|s| *s) {
        f.warn.push("소방 문서에서 보고 기간(【… 06:00 ~ … 06:00】)을 찾지 못했습니다 — 날짜 칸을 확인하세요".into());
    }
    f
}

/// '전기적 요인(단락), 농막 1동 …' → ('전기적 요인(단락)', '농막 1동 …') — 괄호 밖 첫 쉼표에서
fn split_cause(s: &str) -> (String, String) {
    let mut depth = 0i32;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => return (s[..i].trim().into(), s[i + 1..].trim().into()),
            _ => {}
        }
    }
    (s.trim().into(), String::new())
}

const WD: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];

/// '12.  10.(목)' — [상황날짜] 칸과 같은 꼴(한 자리 달은 고정폭 빈칸 둘)
pub fn md(d: NaiveDate) -> String {
    let sp = "\u{2007}".repeat(if d.month() >= 10 { 1 } else { 2 });
    format!(
        "{}.{sp}{}.({})",
        d.month(),
        d.day(),
        WD[d.weekday().num_days_from_monday() as usize]
    )
}

/// 표 한 줄(우리 꼴)
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// 구분 — '화   재' · '교통사고' …(같은 구분이 이어지면 칸을 합친다)
    pub kind: String,
    /// 일시 — 날짜 · 시각
    pub date: String,
    pub time: String,
    /// 내용 첫 줄 — 곳(굵게) · 뒤(완진)
    pub place: String,
    pub tail: String,
    /// 내용 둘째 줄(화재는 '\n' 으로 셋째 줄까지)
    pub body: String,
    /// 피해 — (인명) 값 · 그 아래 인적 · (재산) 값
    pub people: String,
    pub who: String,
    pub money: String,
}

impl Item {
    pub fn row(&self) -> Row {
        let fire = self.sec == "화재";
        let body = if fire {
            let what = if self.what.contains(&self.label) || self.label.is_empty() {
                format!("{} 화재", self.what)
            } else {
                format!("{} {} 화재", self.what, self.label)
            };
            let l2 = if self.cause.is_empty() {
                what
            } else {
                format!("{what}, {}", self.cause)
            };
            if self.detail.is_empty() {
                format!(" {l2}")
            } else {
                format!(" {l2}\n {}", self.detail)
            }
        } else {
            format!(
                " {}",
                if self.what.is_empty() {
                    &self.label
                } else {
                    &self.what
                }
            )
        };
        Row {
            kind: if fire {
                "화   재".into()
            } else {
                self.label.clone()
            },
            date: self.date.map(md).unwrap_or_default(),
            time: self.time.clone(),
            place: self.place.clone(),
            tail: match (&self.out, fire) {
                (Some(o), true) => format!(" (완진 : {o})"),
                _ => String::new(),
            },
            body,
            people: self.people.clone(),
            who: self.who.clone(),
            money: if fire { self.money.clone() } else { "-".into() },
        }
    }
}

/// 고른 항목 → 표 줄들. 같은 구분은 붙여 두고(칸 합치기), 화재 묶음은 맨 뒤(서식 견본 · 우리 보고서 차례)
pub fn rows(items: &[Item]) -> Vec<Row> {
    let mut rs: Vec<Row> = vec![];
    let (fires, others): (Vec<&Item>, Vec<&Item>) = items.iter().partition(|i| i.sec == "화재");
    for it in others {
        let r = it.row();
        match rs.iter().rposition(|x| x.kind == r.kind) {
            Some(i) => rs.insert(i + 1, r),
            None => rs.push(r),
        }
    }
    rs.extend(fires.iter().map(|i| i.row()));
    rs
}

/// 처음 고르기(저장된 고르기가 없을 때) — 화재 모두, 그다음 구조 · 구급을 차례로 5개까지
pub fn default_pick(items: &[Item]) -> Vec<Item> {
    let mut v: Vec<Item> = items
        .iter()
        .filter(|i| i.sec == "화재")
        .take(5)
        .cloned()
        .collect();
    for i in items.iter().filter(|i| i.sec != "화재") {
        if v.len() >= 5 {
            break;
        }
        v.push(i.clone());
    }
    v
}

/// 1쪽에 넣을 것 — 상황처리 합계 줄과 고른 사건 · 사고 줄
#[derive(Debug, Clone, Default)]
pub struct Page1 {
    pub fire: Fire,
    pub rows: Vec<Row>,
}

/// 서식 「재난안전 상황관리 현황」 표 — 머리 줄 아래 견본 줄들(온열질환 · 감전사고 · 화재 둘). 견본 감전사고 줄(2)을 틀로 쓴다
const PROTO: u16 = 2;
/// 견본 화재 줄 — 내용 첫 줄 '(완진 : …)' 글자 모양
const PROTO_FIRE: u16 = 3;
/// 서식 「☒」(한컴 글자 — 견본 그대로)
const BOX: &str = "\u{f02fa}";

fn pick(v: &[Vec<u32>], p: usize, i: usize) -> Option<u32> {
    v.get(p).and_then(|x| x.get(i).or(x.first())).copied()
}

/// 표를 찾아 줄을 고른 수만큼 만들고 채운다 · 합계 줄 숫자를 바꾼다. 글자 모양은 견본 줄의 번호 그대로(글꼴 · 굵기 · 크기가 서식과 같다)
pub fn fill(doc: &mut jaenan_hwp::Doc, p: &Page1) -> Result<(), String> {
    // 합계 줄 — '󰊱 상황처리현황 0건 (화재 0, 구조 0,구급 0,  생활안전 0,구급상담 0)'
    let s = p.fire.sums();
    for (from, to) in [
        ("(화재 0, ", format!("(화재 {}, ", s[0])),
        ("구조 0,", format!("구조 {},", s[1])),
        ("구급 0,  ", format!("구급 {},", s[2])), // 칸 폭이 정해져 있다 — 견본 맞춤 빈칸은 뺀다
        ("생활안전 0,", format!("생활안전 {},", s[3])),
        ("구급상담 0)", format!("구급상담 {})", s[4])),
    ] {
        doc.replace_all(from, &to)?;
    }
    // 합계 '0건' — 계산 누름틀이라 글을 바로 바꾼다(한글이 다시 셈하지 않게 숫자 그대로)
    doc.replace_all(
        "상황처리현황 0건",
        &format!("상황처리현황 {}건", p.fire.total()),
    )?;
    let Some(t) = doc
        .tables()
        .into_iter()
        .find(|t| t.cols == 4 && doc.cell_text(t, 0, 3).contains("피해"))
    else {
        return Err("서식에 사건 · 사고 표가 없습니다".into());
    };
    // 견본 글자 모양 번호
    let sh = |c: u16| doc.cell_shapes(&t, PROTO, c);
    let (k0, d0, c0, m0) = (sh(0)?, sh(1)?, sh(2)?, sh(3)?);
    let cf = doc.cell_shapes(&t, PROTO_FIRE, 2).unwrap_or_default();
    let id = |v: &[Vec<u32>], p: usize, i: usize| pick(v, p, i).unwrap_or(0);
    let kind_id = id(&k0, 0, 0);
    let (date_id, time_id) = (id(&d0, 0, 0), id(&d0, 1, 0));
    let (box_id, place_id) = (id(&c0, 0, 0), id(&c0, 0, 1));
    let tail_id = pick(&cf, 0, 2).unwrap_or(place_id);
    let body_id = id(&c0, 1, 1);
    let (people_id, who_id, money_id) = (id(&m0, 0, 0), id(&m0, 1, 0), id(&m0, 2, 0));
    // 견본 줄 걷기 — 화재 둘(4 · 3) · 온열질환(1) → 틀 줄만 남아 1 번 줄
    for r in [4u16, 3, 1] {
        doc.delete_row(&t, r)?;
    }
    let rows: Vec<Row> = if p.rows.is_empty() {
        vec![Row {
            kind: "-".into(),
            date: String::new(),
            time: String::new(),
            place: "특이사항 없음".into(),
            tail: String::new(),
            body: String::new(),
            people: "-".into(),
            who: String::new(),
            money: "-".into(),
        }]
    } else {
        p.rows.clone()
    };
    if rows.len() > 1 {
        doc.repeat_rows(&t, 1, 2, 2, rows.len() - 1)?; // [1, 2) 줄을 2 앞에
    }
    for (i, r) in rows.iter().enumerate() {
        let n = 1 + i as u16;
        let first = i == 0 || rows[i - 1].kind != r.kind;
        doc.set_cell_para(
            &t,
            n,
            0,
            0,
            &[(if first { r.kind.clone() } else { String::new() }, kind_id)],
        )?;
        doc.set_cell_para(&t, n, 1, 0, &[(r.date.clone(), date_id)])?;
        doc.set_cell_para(&t, n, 1, 1, &[(r.time.clone(), time_id)])?;
        let boxed = if r.date.is_empty() {
            String::new()
        } else {
            BOX.to_string()
        };
        doc.set_cell_para(
            &t,
            n,
            2,
            0,
            &[
                (boxed, box_id),
                (r.place.clone(), place_id),
                (r.tail.clone(), tail_id),
            ],
        )?;
        doc.set_cell_para(&t, n, 2, 1, &[(r.body.clone(), body_id)])?;
        doc.set_cell_para(&t, n, 3, 0, &[(format!("(인명) {}", r.people), people_id)])?;
        let who = if r.who.is_empty() {
            String::new()
        } else {
            format!("      {}", r.who)
        };
        doc.set_cell_para(&t, n, 3, 1, &[(who, who_id)])?;
        doc.set_cell_para(&t, n, 3, 2, &[(format!("(재산) {}", r.money), money_id)])?;
    }
    // 같은 구분이 이어지면 구분 칸을 합치고 남은 빈 문단을 걷는다
    let mut i = 0;
    while i < rows.len() {
        let mut j = i;
        while j + 1 < rows.len() && rows[j + 1].kind == rows[i].kind {
            j += 1;
        }
        if j > i {
            let (a, b) = (1 + i as u16, 1 + j as u16);
            doc.merge(&t, a, 0, b, 0)?;
            while doc.cell_para_count(&t, a, 0)? > 1 {
                let last = doc.cell_para_count(&t, a, 0)? - 1;
                doc.join_cell_para(&t, a, 0, last)?;
            }
        }
        i = j + 1;
    }
    Ok(())
}

/// 그날(보고 기준일 `day`) 소방 파일 찾기 — 이름에 '(MM. DD.' 가 든 hwpx · hwp 를 새것부터 열어 읽히는 첫 파일
pub fn find(dirs: &[std::path::PathBuf], day: NaiveDate) -> Option<std::path::PathBuf> {
    let keys = [
        format!("({:02}. {:02}.", day.month(), day.day()),
        format!("({}. {}.", day.month(), day.day()),
    ];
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
            if !keys.iter().any(|k| name.contains(k.as_str()))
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
        .find(|f| read(f).is_ok_and(|m| m.end == Some(day)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<String> {
        [
            "【2026. 12. 10.(목) 06:00 ~ 12. 11.(금) 06:00】",
            "일 계",
            " 화 재 : 7건(농막 1, 차량 1, 비닐하우스 4, 기타 1)            *창원 1",
            "  (농막) 진주시 수곡면『거주용 농막』재산피해 21,375천원",
            "   - 10:07~11:38, 전기적 요인(단락), 농막 1동 25㎡ 전소 및 TV, 냉장고 등 가재도구 소실 ",
            "  (비닐하우스) 창녕군 부곡면『비닐하우스(창고용)』재산피해 6,603천원",
            "   - 01:58~03:05, 원인 조사중, 비닐하우스 15㎡ 및 컨테이너 18㎡ 전소,, 온풍기 등 소실",
            " 구 조 : 62건*창원 15",
            "  (교통사고) 08:41, 양산시 명  동『승용차와 SUV 충돌』경상 1명(여/60대)",
            "  (기타사고) 20:37, 합천군 가야면『도로변 옹벽 무너짐』안전조치(피해사항 없음)",
            " 구 급 : 222건(질병 157, 부상 44, 교통사고 20, 기타 1)*창원 145",
            "  (심 정 지) 16:40, 김해시 진영읍『공장 내 쓰러진 채 발견』(남/70대)",
            " 생활안전 : 37건(동물처리 16, 소방시설 9, 기타 12)              *창원 12",
            " 구급상담 : 125건(응급처치 64, 병원안내 50, 질병상담 등 11)*창원 31",
            "국내 주요재난",
            "  (화재) 09:59~11:07, 경북 포항시 『○○○○(철강제조)』 대응1단계",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    }

    #[test]
    fn 인명피해는_여럿이면_다_넣는다() {
        let (p, w) = split_people("사망 1명(남/50대), 부상 2명(여/30대)");
        assert_eq!(p, "사망 1명, 부상 2명");
        assert_eq!(w, "(남/50대) (여/30대)");
        assert_eq!(
            split_people("경상 1명(여/60대)"),
            ("경상 1명".into(), "(여/60대)".into())
        );
    }

    #[test]
    fn 자살_시건개방_임산부는_빼고_건수는_그대로() {
        let mut v = sample();
        let at = v.iter().position(|l| l.contains("구 급 :")).unwrap() + 1;
        v.insert(
            at,
            "  (자살추정) 03:10, 김해시 내동『투신』사망 1명(남/40대)".into(),
        );
        v.insert(
            at,
            "  (임 산 부) 04:20, 창원시 성산구『분만 진통』(여/30대)".into(),
        );
        let at = v.iter().position(|l| l.contains("구 조 :")).unwrap() + 1;
        v.insert(
            at,
            "  (시건개방) 22:10, 진주시 평거동『현관문 개방』안전조치".into(),
        );
        let f = parse(&v);
        assert_eq!(f.skipped, 3);
        assert!(
            !f.items.iter().any(|i| skip(&i.label, &i.what)),
            "{:?}",
            f.items
        );
        assert_eq!(f.total(), 657, "건수는 소방 문서 그대로");
    }

    #[test]
    fn 갈래_줄을_못_찾으면_알린다() {
        let v: Vec<String> = sample()
            .into_iter()
            .filter(|l| !l.contains("구 급 :"))
            .collect();
        let f = parse(&v);
        assert!(f.warn.iter().any(|w| w.contains("구급")), "{:?}", f.warn);
        assert!(parse(&sample()).warn.is_empty());
    }

    #[test]
    fn 건수는_창원을_더한다() {
        let f = parse(&sample());
        assert_eq!(
            f.counts,
            [(7, 1), (62, 15), (222, 145), (37, 12), (125, 31)]
        );
        assert_eq!(f.total(), 657);
        assert_eq!(
            f.summary(),
            "(화재 8, 구조 77, 구급 367, 생활안전 49, 구급상담 156)"
        );
        assert_eq!(f.start, NaiveDate::from_ymd_opt(2026, 12, 10));
        assert_eq!(f.end, NaiveDate::from_ymd_opt(2026, 12, 11));
    }

    #[test]
    fn 항목을_우리_꼴로() {
        let f = parse(&sample());
        assert_eq!(f.items.len(), 5, "국내 주요재난은 빼고");
        let r = f.items[0].row();
        assert_eq!(r.kind, "화   재");
        assert_eq!(r.date, "12.\u{2007}10.(목)");
        assert_eq!(r.time, "10:07");
        assert_eq!(r.place, "진주시 수곡면");
        assert_eq!(r.tail, " (완진 : 11:38)");
        assert_eq!(
            r.body,
            " 거주용 농막 화재, 전기적 요인(단락)\n 농막 1동 25㎡ 전소 및 TV, 냉장고 등 가재도구 소실"
        );
        assert_eq!((r.people.as_str(), r.money.as_str()), ("-", "21,375천원"));
        // 06시 앞은 끝 날
        let r = f.items[1].row();
        assert_eq!(r.date, "12.\u{2007}11.(금)");
        assert!(
            r.body
                .contains("비닐하우스 15㎡ 및 컨테이너 18㎡ 전소, 온풍기")
        );
        let r = f.items[2].row();
        assert_eq!(r.kind, "교통사고");
        assert_eq!(r.place, "양산시 명동");
        assert_eq!(r.body, " 승용차와 SUV 충돌");
        assert_eq!(
            (r.people.as_str(), r.who.as_str(), r.money.as_str()),
            ("경상 1명", "(여/60대)", "-")
        );
        assert_eq!(f.items[3].row().people, "-");
        assert_eq!(tidy("김해시 진 례 면"), "김해시 진례면");
        assert_eq!(tidy("양산시 명  동"), "양산시 명동");
        let r = f.items[4].row();
        assert_eq!(
            (r.kind.as_str(), r.people.as_str(), r.who.as_str()),
            ("심정지", "확인", "(남/70대)")
        );
    }

    #[test]
    fn 같은_구분은_붙이고_화재는_뒤로() {
        let f = parse(&sample());
        let ks: Vec<String> = rows(&f.items).into_iter().map(|r| r.kind).collect();
        assert_eq!(ks, ["교통사고", "기타사고", "심정지", "화   재", "화   재"]);
    }
}
