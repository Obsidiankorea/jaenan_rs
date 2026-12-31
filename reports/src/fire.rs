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
    let mut f = parse(&doc.all_lines_ruby());
    if f.start.is_none() && f.items.is_empty() && f.total() == 0 {
        return Err("소방활동 일일상황보고 꼴이 아닙니다(기간 · 갈래를 못 찾음)".into());
    }
    if f.start.is_none() {
        let name = path.file_name().map(|n| n.to_string_lossy());
        if let Some(end) = name.and_then(|n| name_day(&n, chrono::Local::now().date_naive())) {
            by_day(&mut f, end);
        }
    }
    Ok(f)
}

/// 파일 이름의 보고일 — '소방활동 일일상황보고(1. 1. 금. 06시 기준).hwpx'. 해는 적혀 있지 않아 오늘에 가장 가까운 것
fn name_day(name: &str, today: NaiveDate) -> Option<NaiveDate> {
    static R: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\(\s*(\d{1,2})\.\s*(\d{1,2})\.").unwrap());
    let c = R.captures(name)?;
    (-1..=1)
        .filter_map(|k| NaiveDate::from_ymd_opt(today.year() + k, num(&c[1]), num(&c[2])))
        .min_by_key(|d| (*d - today).num_days().abs())
}

/// 문서에서 기간을 못 읽었을 때 — 보고일(파일 이름) 앞 하루로 날짜 칸을 채우고, 그렇게 했다고 알린다
fn by_day(f: &mut Fire, end: NaiveDate) {
    f.start = end.pred_opt();
    f.end = Some(end);
    for it in &mut f.items {
        it.date = day_of(f.start, f.end, &it.time);
    }
    f.warn.retain(|w| !w.starts_with(NO_PERIOD));
    f.warn.push(format!(
        "{NO_PERIOD}해 파일 이름의 날짜({}. {}.)로 넣었습니다 — 날짜 칸을 확인하세요",
        end.month(),
        end.day()
    ));
}

const NO_PERIOD: &str = "소방 문서에서 보고 기간(【… 06:00 ~ … 06:00】)을 찾지 못";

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

static PERIOD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d{4})\.\s*(\d{1,2})\.\s*(\d{1,2})\.").unwrap());
/// 기간 끝 날 — 해가 바뀌는 날은 '~ 2027. 1. 1.(금)' 처럼 연도가 붙어 온다(2027-01-01 날짜 · 꼭지가 다 빠졌다). 평소에는 연도가 없다
static PERIOD_END: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[~∼～]\s*(?:['‘’]?\d{2,4}\.\s*)?(\d{1,2})\.\s*(\d{1,2})\.").unwrap()
});
static HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(화\s*재|구\s*조|구\s*급|생\s*활\s*안\s*전|구\s*급\s*상\s*담)\s*:\s*([\d,]+)\s*건",
    )
    .unwrap()
});
/// 덧말 표시 — `⟦기준⟧⟨덧말⟩`([`jaenan_hwp::Doc::all_lines_ruby`])
static RUBY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"⟦([^⟧]*)⟧⟨([^⟩]*)⟩").unwrap());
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

/// 인적 칸 둘째 줄 — 짧으면('(남/40대)') 앞 빈칸 6개로 오른쪽에, 길면('(남/60대 외 1명)') 빈칸 없이(사용자 2026-12-13 — 한 줄로,
/// 빈칸을 빼서라도. 그래도 넘치면 조판 다듬기가 자간 · 장평을 줄여 한 줄에 넣는다 — `hwp::tidy` 괄호 한 덩어리 칸)
pub fn who_line(who: &str) -> String {
    let n = who.chars().count();
    if n == 0 {
        String::new()
    } else if n <= 8 {
        format!("      {who}")
    } else {
        who.to_string()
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
    const WHAT: [&str; 6] = ["자살", "자해", "번개탄", "투신", "시건개방", "임산부"];
    let l: String = label.chars().filter(|c| !c.is_whitespace()).collect();
    let w: String = what.chars().filter(|c| !c.is_whitespace()).collect();
    NO.iter().any(|k| l.contains(k)) || WHAT.iter().any(|k| w.contains(k))
}

/// 자동 고르기에서만 빼는 것 — 도 보고서 28일에 한 번도 실리지 않은 괄호 이름(자택 등의 심정지 · 질병이송 · 화상 · 교상 ·
/// 실종자 · 기타사고)과 『신변확인』. 손으로는 고를 수 있다. 교통 · 추락 사고로 생긴 심정지는 괄호 이름이 그 사고라 남는다
pub fn never_auto(it: &Item) -> bool {
    const NAME: [&str; 6] = [
        "심정지",
        "질병이송",
        "화상사고",
        "교상사고",
        "실종자",
        "기타사고",
    ];
    let l: String = it.label.chars().filter(|c| !c.is_whitespace()).collect();
    skip(&it.label, &it.what) || NAME.contains(&l.as_str()) || it.what.contains("신변")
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
        let sr = l.trim(); // 덧말 표시 그대로 — 『』(what) 읽기에만
        let s0 = RUBY.replace_all(sr, "$1($2)");
        let s = s0.as_ref();
        if s.is_empty() {
            continue;
        }
        if f.start.is_none()
            && s.contains('【')
            && let Some(c) = PERIOD.captures(s)
        {
            let y: i32 = c[1].parse().unwrap_or(2000);
            let (m1, d1) = (num(&c[2]), num(&c[3]));
            f.start = NaiveDate::from_ymd_opt(y, m1, d1);
            f.end = PERIOD_END
                .captures(s)
                .and_then(|e| {
                    let (m2, d2) = (num(&e[1]), num(&e[2]));
                    NaiveDate::from_ymd_opt(if m2 < m1 { y + 1 } else { y }, m2, d2)
                })
                // 끝 날을 못 읽어도 시작 날이 있으면 그다음 날 — 보고는 늘 하루치(06시 ~ 이튿날 06시)
                .or_else(|| f.start.and_then(|d| d.succ_opt()));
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
        let Some(c) = ITEM.captures(sr) else { continue };
        let label: String = c[1].chars().filter(|c| !c.is_whitespace()).collect();
        skipping = skip(&label, &c[5]);
        if skipping {
            f.skipped += 1;
            continue;
        }
        let rest = plain(c[6].trim());
        let shown = s.to_string(); // 고르기 열쇠 · 미리보기 — 덧말은 괄호로
        let mut it = Item {
            id: shown.clone(),
            sec: KINDS[k].to_string(),
            label,
            time: c.get(2).map(|x| x.as_str().to_string()).unwrap_or_default(),
            out: c.get(3).map(|x| x.as_str().to_string()),
            place: tidy(&plain(&c[4])),
            what: what_ruby(c[5].trim()),
            raw: vec![shown],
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
        f.warn
            .push(format!("{NO_PERIOD}했습니다 — 날짜 칸을 확인하세요"));
    }
    f
}

/// 덧말 표시(`⟦기준⟧⟨덧말⟩`, [`jaenan_hwp::Doc::all_lines_ruby`])를 뗀 글 — 기준 글만
fn plain(s: &str) -> String {
    RUBY.replace_all(s, "$1").into_owned()
}

/// 『』 안 덧말 — 도로 · 방향 · 터널 같은 곳이면 앞에('통영대전고속도로 통영방향 1톤 트럭 대 5톤 트럭 추돌'),
/// 그 밖은 괄호로 뒤에. 원문 글자는 그대로(사용자 2026-12-16 '무슨 고속도로에서 났는지 다 적어')
fn what_ruby(s: &str) -> String {
    let mut out = s.to_string();
    while let Some(c) = RUBY.captures(&out.clone()) {
        let (all, main, sub) = (c.get(0).unwrap(), &c[1], c[2].trim());
        let place = [
            "고속도로",
            "국도",
            "도로",
            "방향",
            "터널",
            "IC",
            "JC",
            "교차로",
            "나들목",
        ]
        .iter()
        .any(|w| sub.contains(w));
        let mut t = out.clone();
        if place {
            t.replace_range(all.range(), main);
            t = format!("{sub} {t}");
        } else {
            t.replace_range(all.range(), &format!("{main}({sub})"));
        }
        out = t;
    }
    out.trim().to_string()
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

/// '…(토)' → 파랑 · '…(일)' → 빨강. 다른 요일은 None
pub fn wd_color(s: &str) -> Option<&'static str> {
    if s.ends_with("(토)") {
        Some("#0000ff")
    } else if s.ends_with("(일)") {
        Some("#ff0000")
    } else {
        None
    }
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
            // 대상 + 피해를 한 줄로, 원인은 맨 끝 줄에(사용자 2026-12-15 — '주택창고 32㎡ 및 우사 30㎡ 화재, 건조기 등 소실' / '원인 조사 중')
            let l1 = if self.detail.is_empty() {
                what
            } else {
                format!("{what}, {}", self.detail)
            };
            let cause = self.cause.replace("조사중", "조사 중");
            if cause.trim().is_empty() {
                format!(" {l1}")
            } else {
                format!(" {l1}\n {}", cause.trim())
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
    arrange(items.iter().map(Item::row).collect())
}

/// AI 가 고르고 다듬은 줄(`(항목 열쇠, 내용 칸 줄들)`) → 표 줄들. 내용이 비면 원문. 문서에 없는 열쇠는 빠진다
pub fn rows_with(items: &[Item], picks: &[(String, Vec<String>)]) -> Vec<Row> {
    arrange(
        picks
            .iter()
            .filter_map(|(k, body)| {
                let it = items.iter().find(|i| &i.id == k)?;
                let mut r = it.row();
                if !body.is_empty() {
                    r.body = format!(" {}", body.join("\n "));
                }
                Some(r)
            })
            .collect(),
    )
}

/// `[{key, body}]`(옵션 · 작업 인자) → [`rows_with`] 인자
pub fn ai_picks(v: &serde_json::Value) -> Vec<(String, Vec<String>)> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            Some((
                x["key"].as_str()?.to_string(),
                x["body"]
                    .as_array()
                    .map(|b| {
                        b.iter()
                            .filter_map(|s| s.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default(),
            ))
        })
        .collect()
}

/// 표 줄 차례 맞추기 — 같은 구분은 붙여 두고 화재 묶음은 맨 뒤(글을 바꾼 줄 — 서버 AI 다듬기 — 에도 쓴다)
pub fn arrange(all: Vec<Row>) -> Vec<Row> {
    let mut rs: Vec<Row> = vec![];
    let (fires, others): (Vec<Row>, Vec<Row>) = all.into_iter().partition(|r| r.kind == "화   재");
    for r in others {
        match rs.iter().rposition(|x| x.kind == r.kind) {
            Some(i) => rs.insert(i + 1, r),
            None => rs.push(r),
        }
    }
    rs.extend(fires);
    rs
}

/// 인명 등급 — 사망 · 심정지 · 사상 3, 중상 2, 경상 · 부상 1, 그 밖 0
pub fn harm(it: &Item) -> u8 {
    let p = &it.people;
    if ["사망", "심정지", "사상"].iter().any(|k| p.contains(k)) {
        3
    } else if p.contains("중상") {
        2
    } else if p.contains("경상") || p.contains("부상") {
        1
    } else {
        0
    }
}

/// 다친 사람 수 — '경상 2명' · '사망 1명, 부상 2명' 의 명 앞 숫자를 더한다(없으면 0)
pub fn heads(it: &Item) -> u32 {
    static N: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d+)\s*명").unwrap());
    N.captures_iter(&it.people)
        .filter_map(|c| c[1].parse::<u32>().ok())
        .sum()
}

/// 재산피해(천원) — '21,375천원' → 21375. '조사 중' · '진행 중' 은 큰 화재로 보아 30,000
pub fn money_k(it: &Item) -> f64 {
    if it.money.contains("조사") || it.money.contains("진행") {
        return 30_000.0;
    }
    let d: String = it.money.chars().filter(char::is_ascii_digit).collect();
    d.parse().unwrap_or(0.0)
}

/// 소방 인명 칸이 비었나('-' · '확인' · 빈칸) — 소방이 아직 못 채운 큰 사고일 때가 많다
fn people_blank(it: &Item) -> bool {
    let p = it.people.trim();
    p.is_empty() || p == "-" || p == "확인"
}

/// 고르기 점수 — 도 보고서 28일(11.13.~12.12.)에 맞춘 규칙(work/corpus/analysis/rules.md 5절).
/// 화재: 10 + log10(재산 천원) + 2·인명 등급. 그 밖: 이름값 + 중상 이상 2 + 여럿 다침(최대 3) + 인명 칸 빔 2 + 구조 갈래 1
pub fn score(it: &Item) -> f64 {
    let c = f64::from(harm(it));
    if it.sec == "화재" {
        return 10.0 + money_k(it).max(10.0).log10() + 2.0 * c;
    }
    let l = &it.label;
    let name = if l.contains("수난") || l.contains("선박") {
        4.0
    } else if l.contains("교통") || l.contains("농기계") {
        3.0
    } else if l.contains("산악") {
        2.5
    } else if l.contains("추락") {
        2.0
    } else if l.contains("낙상") {
        1.5
    } else {
        1.0
    };
    let n = heads(it);
    name + if harm(it) >= 2 { 2.0 } else { 0.0 }
        + if n >= 2 {
            f64::from((n - 1).min(3))
        } else {
            0.0
        }
        + if people_blank(it) { 2.0 } else { 0.0 }
        + if it.sec == "구조" { 1.0 } else { 0.0 }
}

/// 처음 고르기(저장된 고르기가 없을 때) — [`score_pick`] 에 손으로 넣는 줄 없이
pub fn default_pick(items: &[Item]) -> Vec<Item> {
    score_pick(items, 0)
}

/// 점수 고르기 — 늘 4줄(손으로 넣는 창원 줄 `manual` 만큼 덜). 사람이 고른 것과 견주어 맞힌 비율 0.75~0.80(지난 규칙 0.64).
/// - 화재: 점수 위 2건은 늘, 셋째는 재산 5,000천원 이상이거나 인명피해가 있을 때. 많아야 3건
/// - 그 밖: 하나씩 점수 높은 것(이미 고른 같은 이름은 -2), 적어도 1줄
/// - 다섯째 줄: 화재 3건을 넣고도 그 밖 둘째 점수가 5 이상일 때만
///
/// 돌려주는 차례: 그 밖(사망 · 심정지 줄 먼저, 나머지는 문서 차례) → 화재(사망 난 것 먼저, 나머지 문서 차례). [`rows`] 가 같은 구분을 붙인다
pub fn score_pick(items: &[Item], manual: usize) -> Vec<Item> {
    let idx: Vec<(usize, &Item)> = items
        .iter()
        .enumerate()
        .filter(|(_, i)| !never_auto(i))
        .collect();
    let by_score = |v: &mut Vec<(usize, &Item)>| {
        v.sort_by(|a, b| {
            score(b.1)
                .partial_cmp(&score(a.1))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.0.cmp(&b.0))
        })
    };
    let mut fires: Vec<(usize, &Item)> = idx
        .iter()
        .copied()
        .filter(|(_, i)| i.sec == "화재")
        .collect();
    by_score(&mut fires);
    let mut fp: Vec<(usize, &Item)> = vec![];
    for (k, f) in fires.iter().enumerate() {
        if k >= 3 {
            break;
        }
        if k < 2 || money_k(f.1) >= 5_000.0 || harm(f.1) > 0 {
            fp.push(*f);
        }
    }
    let mut rest: Vec<(usize, &Item)> = idx
        .iter()
        .copied()
        .filter(|(_, i)| i.sec != "화재")
        .collect();
    let mut want = 4usize.saturating_sub(fp.len() + manual).max(1);
    let mut op: Vec<(usize, &Item)> = vec![];
    loop {
        if rest.is_empty() {
            break;
        }
        let adj = |i: &Item, op: &[(usize, &Item)]| {
            score(i) - 2.0 * op.iter().filter(|o| o.1.label == i.label).count() as f64
        };
        let (bi, _) = rest
            .iter()
            .enumerate()
            .max_by(|a, b| {
                adj(a.1.1, &op)
                    .partial_cmp(&adj(b.1.1, &op))
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(b.1.0.cmp(&a.1.0))
            })
            .expect("비어 있지 않음");
        if op.len() >= want {
            // 다섯째 줄 — 화재 3건 + 그 밖 둘째가 무거울 때만
            if fp.len() == 3 && op.len() == 1 && manual == 0 && adj(rest[bi].1, &op) >= 5.0 {
                want += 1;
            } else {
                break;
            }
        }
        op.push(rest.remove(bi));
    }
    op.sort_by_key(|(i, it)| (harm(it) < 3, *i));
    fp.sort_by_key(|(i, it)| (!it.people.contains("사망"), *i));
    op.into_iter().chain(fp).map(|(_, i)| i.clone()).collect()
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
    // 합계 줄은 1×6 표 — 칸 폭이 정해져 있어 숫자 자릿수에 따라 간격이 들쭉날쭉했다. 건수 다섯 칸을 한 칸으로 이어 쓴다(사용자 2026-12-15)
    if let Some(t) = doc
        .tables()
        .into_iter()
        .find(|t| t.rows == 1 && t.cols == 6 && doc.cell_text(t, 0, 1).starts_with("(화재"))
    {
        let t2 = doc.join_cols(&t, 1)?;
        // 제목 칸('󰊱 상황처리현황 684건')은 글 끝 + 2mm 쯤까지만 — 건수 글이 바로 뒤에 온다
        doc.shrink_col_to_text(&t2, 0, 1, 600)?;
    }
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
        if let Some(col) = wd_color(&r.date) {
            // '(토)' 파랑 · '(일)' 빨강 — 괄호 안 글자만(사용자 2026-12-14)
            let k = r.date.chars().count();
            doc.cell_char_at(
                &t,
                n,
                1,
                0,
                k - 2,
                k - 1,
                serde_json::json!({"textColor": col}),
            )?;
        }
        doc.set_cell_para(&t, n, 1, 1, &[(r.time.clone(), time_id)])?;
        // '특이사항 없음' 줄만 꼭지가 없다 — 날짜를 못 읽은 줄도 꼭지는 넣는다
        let boxed = if p.rows.is_empty() {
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
        let who = who_line(&r.who);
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

/// 소방 자료가 없는 날 사건 · 사고 표 머리에 적는 글
pub const EXAMPLE: &str = "※ 소방 자료 없음 — 아래는 서식의 예시입니다";

/// 소방 자료가 없는 날 — 서식의 예시 4건은 남기되 실제 사건으로 읽히지 않게 한다(사용자 2026-12-27 "예시인것만 시각적으로 보이면됨").
/// 날짜 칸은 어제 날짜 대신 빨간 '예시', 예시 줄 글씨는 모두 빨갛게, 표 머리에 빨간 [`EXAMPLE`] 한 줄, 합계는 받은 값이 아니므로 '0' 대신 '-'.
/// 표 머리 줄은 이미 두 줄('일시 / (신고접수)') 높이라 한 줄을 더해도 표가 커지지 않는다
pub fn example(doc: &mut jaenan_hwp::Doc) -> Result<(), String> {
    const RED: &str = "#ff0000";
    let red = |t: &str| jaenan_hwp::Run {
        text: t.into(),
        color: Some(RED.into()),
        ..Default::default()
    };
    doc.rich("상황날짜", &[red("예시")])?;
    for (from, to) in [
        ("(화재 0, ", "(화재 -, "),
        ("구조 0,", "구조 -,"),
        ("구급 0,  ", "구급 -,  "),
        ("생활안전 0,", "생활안전 -,"),
        ("구급상담 0)", "구급상담 -)"),
        ("상황처리현황 0건", "상황처리현황 -건"),
    ] {
        doc.replace_all(from, to)?;
    }
    if let Some(t) = doc
        .tables()
        .into_iter()
        .find(|t| t.rows == 1 && t.cols == 6 && doc.cell_text(t, 0, 1).starts_with("(화재"))
    {
        for c in 1..t.cols {
            doc.cell_text_color(&t, 0, c, RED)?;
        }
        let title: Vec<char> = doc.cell_text(&t, 0, 0).chars().collect();
        if let Some(i) = title.iter().position(|c| *c == '-') {
            doc.cell_char_at(&t, 0, 0, 0, i, i + 2, serde_json::json!({"textColor": RED}))?;
        }
    }
    let Some(t) = doc
        .tables()
        .into_iter()
        .find(|t| t.cols == 4 && doc.cell_text(t, 0, 3).contains("피해"))
    else {
        return Err("서식에 사건 · 사고 표가 없습니다".into());
    };
    for r in 1..t.rows {
        for c in 0..t.cols {
            // 구분이 같은 줄은 첫 칸이 합쳐져 있다(화재 둘) — 없는 칸은 건너뛴다
            if doc.cell_index(&t, r, c).is_ok() {
                doc.cell_text_color(&t, r, c, RED)?;
            }
        }
    }
    let ci = doc.cell_index(&t, 0, 2)?;
    let head = jaenan_hwp::Run {
        text: format!("{}\n", doc.cell_text(&t, 0, 2)),
        ..Default::default()
    };
    doc.set_cell_text(&t, 0, 2, "")?;
    doc.rich_at(
        &(t.section, t.para, vec![(t.control, ci, 0)]),
        &[head, red(EXAMPLE)],
    )?;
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
    /// 1쪽 SVG 에서 합계 줄 첫 칸(폭 223.16)의 y
    fn sum_row_y(d: &jaenan_hwp::Doc) -> Option<f64> {
        let s = d.page_svg(0).ok()?;
        let i = s.find("width=\"223.16\"")?;
        let a = &s[s[..i].rfind("<rect")?..i];
        let p = a.find(" y=\"")? + 4;
        a[p..p + a[p..].find('"')?].parse().ok()
    }

    #[test]
    fn 합계_줄_칸_잇기로_위아래가_벌어지지_않는다() {
        // 좁은 칸에 긴 글을 먼저 넣으면 줄 높이가 커진 채 남아 제목 상자 ~ 합계 줄이 ~90px 벌어졌다(사용자 2026-12-17)
        let tpl = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../template/서버/재난상황과/02_일일상황보고.template");
        let mut d = jaenan_hwp::Doc::open_path(&tpl).unwrap();
        let y0 = sum_row_y(&d).unwrap();
        let t = d
            .tables()
            .into_iter()
            .find(|t| t.rows == 1 && t.cols == 6)
            .unwrap();
        d.replace_all("구조 0,", "구조 1234,").unwrap();
        d.join_cols(&t, 1).unwrap();
        let y1 = sum_row_y(&d).unwrap();
        assert!((y1 - y0).abs() < 1.0, "{y0} → {y1}");
    }

    #[test]
    fn 덧말은_내용에_곳은_앞에_그밖은_괄호로() {
        let lines: Vec<String> = [
            "【2026. 12. 15.(화) 06:00 ~ 12. 16.(수) 06:00】",
            " 구 조 : 1건",
            "  (교통사고) 17:54, 함양군 유림면『⟦1톤 트럭 대 5톤 트럭 추돌⟧⟨통영대전고속도로 통영방향⟩』⟦경상 1명⟧⟨병원이송⟩(남/40대)",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let f = parse(&lines);
        let it = &f.items[0];
        assert_eq!(
            it.what,
            "통영대전고속도로 통영방향 1톤 트럭 대 5톤 트럭 추돌"
        );
        assert!(it.people.contains("경상 1명"), "{it:?}");
        assert!(
            !it.id.contains('⟦')
                && it
                    .id
                    .contains("1톤 트럭 대 5톤 트럭 추돌(통영대전고속도로 통영방향)"),
            "{}",
            it.id
        );
        assert_eq!(
            it.row().body,
            " 통영대전고속도로 통영방향 1톤 트럭 대 5톤 트럭 추돌"
        );
    }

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
        assert_eq!(who_line("(남/40대)"), "      (남/40대)");
        assert_eq!(who_line("(남/60대 외 1명)"), "(남/60대 외 1명)");
        assert_eq!(who_line(""), "");
        let (p, w) = split_people("사망 1명(남/50대), 부상 2명(여/30대)");
        assert_eq!(p, "사망 1명, 부상 2명");
        assert_eq!(w, "(남/50대) (여/30대)");
        assert_eq!(
            split_people("경상 1명(여/60대)"),
            ("경상 1명".into(), "(여/60대)".into())
        );
    }

    fn it(sec: &str, label: &str, people: &str, money: &str) -> Item {
        Item {
            id: format!("{sec}{label}{people}{money}"),
            sec: sec.into(),
            label: label.into(),
            people: people.into(),
            money: money.into(),
            what: "무엇".into(),
            ..Default::default()
        }
    }

    #[test]
    fn 점수_고르기는_화재_둘과_그밖_둘() {
        let v = vec![
            it("화재", "차량", "-", "300천원"),
            it("구급", "안전사고", "경상 1명", "-"),
            it("화재", "공장", "-", "73,000천원"),
            it("구조", "교통사고", "경상 2명", "-"),
            it("화재", "주택", "-", "1,000천원"),
            it("구급", "교통사고", "경상 1명", "-"),
            it("구급", "심정지", "심정지 1명", "-"),
            it("구조", "추락사고", "심정지 1명", "-"),
        ];
        let p = score_pick(&v, 0);
        let k: Vec<(&str, &str)> = p
            .iter()
            .map(|i| (i.sec.as_str(), i.label.as_str()))
            .collect();
        assert_eq!(
            k,
            vec![
                ("구조", "추락사고"),
                ("구조", "교통사고"),
                ("화재", "공장"),
                ("화재", "주택")
            ],
            "심정지 괄호 이름은 빠지고, 추락 심정지는 맨 앞, 셋째 화재(1,000천원 · 인명 없음)는 안 넣음"
        );
        assert_eq!(
            score_pick(&v, 1).len(),
            3,
            "창원 줄 하나를 손으로 넣으면 하나 덜"
        );
        let w = |l: &str, w: &str| Item {
            label: l.into(),
            what: w.into(),
            ..Default::default()
        };
        assert!(
            never_auto(&w("심정지", "자택 내 쓰러짐"))
                && !never_auto(&w("교통사고", "승용차 단독"))
        );
        assert!(never_auto(&w("교통사고", "사고의심자 신변확인")) && skip("화재", "번개탄"));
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

    /// 해가 바뀌는 날 — 끝 날에 연도가 붙어도, 안 붙어도, 못 읽어도 날짜가 나온다(2027-01-01)
    #[test]
    fn 해가_바뀌는_날의_기간() {
        for p in [
            "【2026. 12. 31.(목) 06:00 ~ 1. 1.(금) 06:00】",
            "【2026. 12. 31.(목) 06:00 ~ 2027. 1. 1.(금) 06:00】",
            "【2026. 12. 31.(목) 06:00 ~ ’27. 1. 1.(금) 06:00】",
            "【2026. 12. 31.(목) 06:00 ∼ 익일 06:00】",
        ] {
            let l: Vec<String> = sample()
                .into_iter()
                .map(|s| if s.contains('【') { p.into() } else { s })
                .collect();
            let f = parse(&l);
            assert_eq!(f.start, NaiveDate::from_ymd_opt(2026, 12, 31), "{p}");
            assert_eq!(f.end, NaiveDate::from_ymd_opt(2027, 1, 1), "{p}");
            assert_eq!(f.items[0].row().date, "12.\u{2007}31.(목)");
            assert_eq!(f.items[1].row().date, "1.\u{2007}\u{2007}1.(금)");
            assert!(f.warn.is_empty(), "{:?}", f.warn);
        }
    }

    /// 기간 줄을 아예 못 읽으면 파일 이름의 보고일로 — 해는 오늘에 가까운 쪽
    #[test]
    fn 기간을_못_읽으면_파일_이름의_날짜로() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let n = "소방활동 일일상황보고(1. 1. 금. 06시 기준).hwpx";
        assert_eq!(name_day(n, d(2027, 1, 1)), Some(d(2027, 1, 1)));
        assert_eq!(name_day(n, d(2026, 12, 31)), Some(d(2027, 1, 1)));
        let n = "fire__소방활동 일일상황보고(12. 31. 목. 06시 기준).hwpx";
        assert_eq!(name_day(n, d(2027, 1, 1)), Some(d(2026, 12, 31)));
        assert_eq!(name_day("소방.hwpx", d(2027, 1, 1)), None);
        let l: Vec<String> = sample().into_iter().filter(|s| !s.contains('【')).collect();
        let mut f = parse(&l);
        assert!(
            f.items[0].date.is_none() && f.warn.len() == 1,
            "{:?}",
            f.warn
        );
        by_day(&mut f, d(2027, 1, 1));
        assert_eq!(f.items[0].row().date, "12.\u{2007}31.(목)");
        assert_eq!(f.items[1].row().date, "1.\u{2007}\u{2007}1.(금)");
        assert!(
            f.warn.len() == 1 && f.warn[0].contains("파일 이름"),
            "{:?}",
            f.warn
        );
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
            " 거주용 농막 화재, 농막 1동 25㎡ 전소 및 TV, 냉장고 등 가재도구 소실\n 전기적 요인(단락)"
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
