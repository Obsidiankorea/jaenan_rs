//! 조판 다듬기 — 채운 뒤 한 번(사용자 2026-12-12).
//!
//! - **단어 단위 줄 나눔** — 한글 · 영문 모두 어절(단어)로 끊는다(글자 중간에서 안 잘리게)
//! - **2.5줄 → 2줄** — 마지막 줄이 반 줄 안팎이면 자간 · 장평을 조금씩 줄여 한 줄을 없앤다(못 없애면 되돌림)
//! - **내어쓰기(줄맞춤)** — `●` `-` `※` `*` 같은 머리나 앞 빈칸 뒤 글 시작에 둘째 줄부터 맞춘다
//! - **문단 위 여백** — 제목(□1 □2 …) 위 5pt, ● · - 위 4pt. 쪽이 늘면 되돌린다
//! - **쪽 머리 상자** — 쪽 나눔 문단의 글자처럼 놓인 제목 상자(「재난안전 예방활동 등」) 위아래 바깥 여백(한 줄쯤)
//! - **줄 간격 넓히기** — 쪽 수가 그대로인 데까지 본문 줄 간격을 10%씩 넓히고 한 단계 물린다. 기본은 끔(`spread_max: 0`) — 쪽을 채우려 줄 사이를 벌리지 않는다(사용자 2026-12-17)
//! - **`*` · `※` 문단** — 맑은 고딕, 2pt 작게, 되도록 두 줄 안(자간 · 장평)
//!
//! 본문 맨 위 문단과 본문 표 칸 문단을 본다(칸은 줄 나눔 · 2.5줄만). 글상자 · 표 안 표는 건드리지 않는다.
//! 줄 수는 rhwp 조판 결과(LineSeg)로 잰다 — 한글 프로그램과 한두 글자 다를 수 있다.
use rhwp::model::control::Control;
use rhwp::model::paragraph::Paragraph;
use serde_json::{Value, json};

use crate::{Doc, Result, e};

/// 다듬기 설정
#[derive(Debug, Clone)]
pub struct Tidy {
    /// 문단 위 여백(문단 모양 값 — 200 = 1pt, 화면 1px = 150) — ● · - 앞. 0 이면 안 넣음
    pub gap: i32,
    /// 제목(□1 □2 · 머리표 PUA) 앞 여백
    pub head_gap: i32,
    /// 쪽 머리 상자 바깥 여백 위 · 아래(HWPUNIT, 100 = 1pt). 0 이면 안 건드림
    pub title_pad: (i32, i32),
    /// 본문 줄 간격(%) 넓힐 끝. 0 이면 안 넓힘
    pub spread_max: i32,
    /// `*` · `※` 문단 글꼴(None 이면 안 바꿈)
    pub note_font: Option<String>,
    /// `*` · `※` 문단 글자 줄임(pt)
    pub note_down: f64,
    /// 줄일 수 있는 데까지 — 장평 최소(%) · 자간 최소(%)
    pub min_ratio: i32,
    pub min_spacing: i32,
    /// `*` · `※` 문단은 조금 더
    pub note_min_ratio: i32,
    pub note_min_spacing: i32,
    /// 이 글이 든 본문 문단은 무조건 한 줄 — 자간 · 장평을 한글 한계(장평 50% · 자간 -50%)까지(사용자 2026-12-13 PS-LTE 줄)
    pub one_line: Vec<String>,
    /// 본문 문단 왼쪽 정렬 + 오른쪽을 비우고 넘어간 낱말을 자간 · 장평으로 끌어올리기(사용자 2026-12-15 "꽉차게" —
    /// 양쪽 정렬은 왼쪽 줄 · 세로 칸이 어긋나 왼쪽으로). 끌어올리기 한도 — 장평 · 자간(%)
    pub fill: bool,
    pub fill_min_ratio: i32,
    pub fill_min_spacing: i32,
    /// 양쪽 정렬 문단 끌어올리기 — 더 세게 · 더 긴 낱말까지(양쪽 정렬은 못 올린 낱말 대신 낱말 사이를 벌린다. 사용자 2026-12-18 "글자 좀 많이 찌그러져도 좋으니")
    pub justify_min_ratio: i32,
    pub justify_min_spacing: i32,
    pub justify_max_word: usize,
}

impl Default for Tidy {
    fn default() -> Self {
        Tidy {
            gap: 800,       // 4pt
            head_gap: 1000, // 5pt
            title_pad: (1500, 1200),
            // 0 = 넓히지 않는다 — 미리보기는 A4 를 채우는 쪽이 아니라 글만큼 길어지는 문서(사용자 2026-12-17 "왜일케 많이 띄워짐")
            spread_max: 0,
            note_font: Some("맑은 고딕".into()),
            note_down: 2.0,
            min_ratio: 90,
            min_spacing: -10,
            note_min_ratio: 86,
            note_min_spacing: -14,
            one_line: vec!["(PS-LTE)".into()],
            fill: true,
            fill_min_ratio: 85,
            fill_min_spacing: -15,
            justify_min_ratio: 75,
            justify_min_spacing: -30,
            justify_max_word: 14,
        }
    }
}

/// 한 일
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TidyLog {
    /// 줄을 줄인 문단(덩어리) 수
    pub squeezed: usize,
    /// 줄이려다 못 줄여 되돌린 수
    pub gave_up: usize,
    /// 내어쓰기를 넣은 문단
    pub hung: usize,
    /// 위 여백을 넣은 문단
    pub gaps: usize,
    /// 쪽이 늘어 여백을 되돌렸나
    pub gaps_reverted: bool,
    /// 쪽 머리 상자에 여백을 넣었나
    pub title_padded: usize,
    /// 넓힌 본문 줄 간격(%) — 0 이면 그대로
    pub spread: i32,
    /// `*` · `※` 문단
    pub notes: usize,
    /// 다음 줄 첫 낱말을 윗줄로 끌어올린 수(자간 · 장평)
    pub pulled: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Loc {
    Body(usize, usize),
    Cell(usize, usize, usize, usize, usize),
    /// 글상자 · 표 안 표 속 칸 문단 — (구역, 본문 문단, 경로[깊이], 깊이). 경로 하나 = (개체, 칸, 문단), 마지막 문단이 그 문단
    Deep(usize, usize, [(usize, usize, usize); DEEP], usize),
}

/// 깊은 칸 경로 최대 깊이(글상자 → 표 → 표 안 표 → 칸)
const DEEP: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Class {
    Empty,
    Head,
    Bullet,
    Dash,
    Note,
    Cont,
    Plain,
}

/// 화면 px → 문단 모양 값(들여쓰기 · 여백은 HWPUNIT 의 두 배로 적힌다 — 96dpi 에서 1px = 150). 잴 수 없을 때만
const PX: f64 = 150.0;

/// 내어쓰기 값(문단 모양 저장값) — 늘 짝수. 홀수면 한글이 단위를 CHAR(글자 수)로 읽어 둘째 줄이 멀리 밀린다
fn hang_value(px: f64, f: f64) -> i64 {
    ((px * f / 2.0).round() as i64) * 2
}

/// 칸 문단이 괄호 한 덩어리 — '  (남/60대 외 1명)'
fn one_group(t: &str) -> bool {
    let t = t.trim();
    t.starts_with('(') && t.ends_with(')') && !t.contains('\n') && t[1..].find('(').is_none()
}

fn is_pua(c: char) -> bool {
    ('\u{F0000}'..='\u{FFFFD}').contains(&c) || ('\u{E000}'..='\u{F8FF}').contains(&c)
}

fn class_of(t: &str) -> Class {
    let lead = t.chars().take_while(|c| c.is_whitespace()).count();
    let Some(c) = t.chars().nth(lead) else {
        return Class::Empty;
    };
    match c {
        _ if is_pua(c) => Class::Head,
        '□' | '■' | '▣' | '◆' | '◇' => Class::Head,
        '●' | '○' | '◦' | '•' | '▪' | '◎' | '▶' | '►' => Class::Bullet,
        '-' | '·' | '‧' | '–' => Class::Dash,
        '※' | '*' => Class::Note,
        _ if lead > 0 => Class::Cont,
        _ => Class::Plain,
    }
}

/// 내어쓸 머리 길이(글자) — 앞 빈칸 + 머리표 + 뒤 빈칸. 머리표가 없으면 앞 빈칸만. 없으면 0
fn prefix_len(t: &str) -> usize {
    let cs: Vec<char> = t.chars().collect();
    let mut i = cs.iter().take_while(|c| c.is_whitespace()).count();
    let lead = i;
    if i < cs.len() && !matches!(class_of(t), Class::Cont | Class::Plain | Class::Empty) {
        i += 1;
        while i < cs.len() && cs[i].is_whitespace() {
            i += 1;
        }
        return i;
    }
    lead
}

impl Doc {
    fn para_at(&self, l: Loc) -> Option<&Paragraph> {
        let d = self.core.document();
        match l {
            Loc::Body(s, p) => d.sections.get(s)?.paragraphs.get(p),
            Loc::Cell(s, p, k, c, cp) => {
                let par = d.sections.get(s)?.paragraphs.get(p)?;
                match par.controls.get(k)? {
                    Control::Table(t) => t.cells.get(c)?.paragraphs.get(cp),
                    _ => None,
                }
            }
            Loc::Deep(s, p, path, n) => {
                let mut par = d.sections.get(s)?.paragraphs.get(p)?;
                for &(k, c, cp) in &path[..n] {
                    par = match par.controls.get(k)? {
                        Control::Table(t) => t.cells.get(c)?.paragraphs.get(cp)?,
                        Control::Shape(sh) => {
                            sh.drawing()?.text_box.as_ref()?.paragraphs.get(cp)?
                        }
                        _ => return None,
                    };
                }
                Some(par)
            }
        }
    }

    /// 줄 시작(글자 차례) — 첫 줄 0 포함
    fn line_starts(&self, l: Loc) -> Vec<usize> {
        let Some(p) = self.para_at(l) else {
            return vec![];
        };
        p.line_segs
            .iter()
            .map(|s| {
                p.char_offsets
                    .iter()
                    .position(|&o| o >= s.text_start)
                    .unwrap_or(p.text.chars().count())
            })
            .collect()
    }

    fn char_props(&self, l: Loc, off: usize) -> Value {
        let r = match l {
            Loc::Body(s, p) => self.core.get_char_properties_at_native(s, p, off),
            Loc::Cell(s, p, k, c, cp) => self
                .core
                .get_cell_char_properties_at_native(s, p, k, c, cp, off),
            Loc::Deep(s, p, path, n) => {
                // 경로로 읽는 것이 &mut 라 문서를 건드리지 않게 글자 모양 번호로 직접 꾸린다
                return self.deep_char_props(s, p, &path[..n], off);
            }
        };
        r.ok()
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or(Value::Null)
    }

    fn para_props(&self, l: Loc) -> Value {
        let r = match l {
            Loc::Body(s, p) => self.core.get_para_properties_at_native(s, p),
            Loc::Cell(s, p, k, c, cp) => {
                self.core.get_cell_para_properties_at_native(s, p, k, c, cp)
            }
            Loc::Deep(s, p, path, n) => {
                self.core
                    .get_cell_para_properties_at_by_path(s, p, &path[..n])
            }
        };
        r.ok()
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or(Value::Null)
    }

    fn set_para(&mut self, l: Loc, j: &Value) -> Result<()> {
        let j = j.to_string();
        match l {
            Loc::Body(s, p) => self.core.apply_para_format_native(s, p, &j).map(|_| ()),
            Loc::Cell(s, p, k, c, cp) => self
                .core
                .apply_para_format_in_cell_native(s, p, k, c, cp, &j)
                .map(|_| ()),
            Loc::Deep(s, p, path, n) => self
                .core
                .apply_para_format_in_cell_by_path(s, p, &path[..n], &j)
                .map(|_| ()),
        }
        .map_err(e)
    }

    fn set_char(&mut self, l: Loc, a: usize, b: usize, j: &Value) -> Result<()> {
        if b <= a {
            return Ok(());
        }
        let j = j.to_string();
        match l {
            Loc::Body(s, p) => self
                .core
                .apply_char_format_native(s, p, a, b, &j)
                .map(|_| ()),
            Loc::Cell(s, p, k, c, cp) => self
                .core
                .apply_char_format_in_cell_native(s, p, k, c, cp, a, b, &j)
                .map(|_| ()),
            Loc::Deep(s, p, path, n) => self
                .core
                .apply_char_format_in_cell_by_path(s, p, &path[..n], a, b, &j)
                .map(|_| ()),
        }
        .map_err(e)
    }

    /// 글자 앞 x(화면 px) — 본문 문단만
    fn x_at(&self, l: Loc, off: usize) -> Option<f64> {
        let Loc::Body(s, p) = l else { return None };
        let j: Value =
            serde_json::from_str(&self.core.get_cursor_rect_native(s, p, off).ok()?).ok()?;
        j["x"].as_f64()
    }

    /// 내어쓰기 값 하나가 화면 몇 px 인지 — 둘째 줄 둘째 글자 x 를 내어쓰기 K · 2K 로 재어 그 차이로(첫 글자 너비가 빠진다)
    fn hang_scale(&mut self, l: Loc) -> Option<f64> {
        const K: i64 = 3000;
        let mut xs = vec![];
        for k in [K, 2 * K] {
            self.set_para(l, &json!({"indent": -k})).ok()?;
            let st = self.line_starts(l);
            let o = *st.get(1)?;
            xs.push(self.x_at(l, o + 1)?);
        }
        self.set_para(l, &json!({"indent": 0})).ok()?;
        let d = xs[1] - xs[0];
        (d > 1.0).then_some(K as f64 / d)
    }

    /// [a, b) 안 줄 수
    fn lines_in(&self, l: Loc, a: usize, b: usize) -> Vec<usize> {
        let st = self.line_starts(l);
        let mut v: Vec<usize> = st.into_iter().filter(|&x| x > a && x < b).collect();
        v.insert(0, a);
        v
    }

    /// [a, b) 자간 · 장평을 2%씩 번갈아 줄여 `done` 이 참이 될 때까지. 한도까지 못 되면 처음 값으로 되돌리고 false
    fn squeeze_until(
        &mut self,
        l: Loc,
        a: usize,
        b: usize,
        min_r: i32,
        min_s: i32,
        done: &dyn Fn(&Self) -> bool,
    ) -> Result<bool> {
        let cp = self.char_props(l, a);
        let r0 = cp["ratios"][0].as_i64().unwrap_or(100) as i32;
        let s0 = cp["spacings"][0].as_i64().unwrap_or(0) as i32;
        let (mut r, mut sp) = (r0, s0);
        let mut turn = 0;
        loop {
            let can_s = sp - 2 >= min_s.min(s0);
            let can_r = r - 2 >= min_r.min(r0);
            if !can_s && !can_r {
                break;
            }
            if (turn % 2 == 0 && can_s) || !can_r {
                sp -= 2;
            } else {
                r -= 2;
            }
            turn += 1;
            self.set_char(
                l,
                a,
                b,
                &json!({"ratios": vec![r; 7], "spacings": vec![sp; 7]}),
            )?;
            if done(self) {
                return Ok(true);
            }
        }
        self.set_char(
            l,
            a,
            b,
            &json!({"ratios": vec![r0; 7], "spacings": vec![s0; 7]}),
        )?;
        Ok(false)
    }

    /// 줄마다 — 다음 줄 첫 낱말(`max_word` 글자 안)이 윗줄 오른쪽 빈 곳 때문에 넘어갔으면, 윗줄 + 그 낱말을 좁혀 끌어올린다
    fn pull_up(&mut self, l: Loc, min_r: i32, min_s: i32, max_word: usize) -> Result<usize> {
        let chars: Vec<char> = self
            .para_at(l)
            .map(|p| p.text.chars().collect())
            .unwrap_or_default();
        let mut n = 0;
        let mut k = 0;
        loop {
            let st = self.line_starts(l);
            if k + 1 >= st.len() {
                break;
            }
            let (a, nx) = (st[k], st[k + 1]);
            k += 1;
            if nx == 0 || nx > chars.len() || chars[nx - 1] == '\n' {
                continue;
            }
            let mut w = nx;
            while w < chars.len() && !chars[w].is_whitespace() {
                w += 1;
            }
            if w == nx || w - nx > max_word {
                continue;
            }
            let line = k; // 다음 줄 차례
            if self.squeeze_until(l, a, w, min_r, min_s, &|d: &Self| {
                d.line_starts(l).get(line).is_none_or(|&x| x >= w)
            })? {
                n += 1;
            }
        }
        Ok(n)
    }

    /// [a, b) 를 `want` 줄 안으로 — 자간 · 장평을 한 단계(2%)씩 번갈아 줄인다. 못 되면 처음 값으로 되돌림
    fn squeeze(
        &mut self,
        l: Loc,
        a: usize,
        b: usize,
        want: usize,
        min_r: i32,
        min_s: i32,
    ) -> Result<Option<bool>> {
        if self.lines_in(l, a, b).len() <= want {
            return Ok(None);
        }
        let cp = self.char_props(l, a);
        let r0 = cp["ratios"][0].as_i64().unwrap_or(100) as i32;
        let s0 = cp["spacings"][0].as_i64().unwrap_or(0) as i32;
        let (mut r, mut sp) = (r0, s0);
        let mut turn = 0;
        loop {
            let can_s = sp - 2 >= min_s.min(s0);
            let can_r = r - 2 >= min_r.min(r0);
            if !can_s && !can_r {
                break;
            }
            if (turn % 2 == 0 && can_s) || !can_r {
                sp -= 2;
            } else {
                r -= 2;
            }
            turn += 1;
            self.set_char(
                l,
                a,
                b,
                &json!({"ratios": vec![r; 7], "spacings": vec![sp; 7]}),
            )?;
            if self.lines_in(l, a, b).len() <= want {
                return Ok(Some(true));
            }
        }
        self.set_char(
            l,
            a,
            b,
            &json!({"ratios": vec![r0; 7], "spacings": vec![s0; 7]}),
        )?;
        Ok(Some(false))
    }

    /// 문단을 줄바꿈(\n)으로 나눈 덩어리 [a, b)
    fn chunks(&self, l: Loc) -> Vec<(usize, usize)> {
        let Some(p) = self.para_at(l) else {
            return vec![];
        };
        let mut v = vec![];
        let mut a = 0;
        for (i, c) in p.text.chars().enumerate() {
            if c == '\n' {
                v.push((a, i));
                a = i + 1;
            }
        }
        v.push((a, p.text.chars().count()));
        v
    }

    /// 2.5줄 → 2줄 — 마지막 줄이 반 줄 이하인 덩어리마다
    fn tidy_lines(&mut self, l: Loc, o: &Tidy, note: bool, log: &mut TidyLog) -> Result<()> {
        for (a, b) in self.chunks(l) {
            let ls = self.lines_in(l, a, b);
            let n = ls.len();
            let (min_r, min_s) = if note {
                (o.note_min_ratio, o.note_min_spacing)
            } else {
                (o.min_ratio, o.min_spacing)
            };
            let want = if note && n > 2 {
                2
            } else if n >= 2 {
                let last = b - ls[n - 1];
                let per = (ls[n - 1] - a) as f64 / (n - 1) as f64;
                if per <= 0.0 || last as f64 / per > 0.5 {
                    continue;
                }
                n - 1
            } else {
                continue;
            };
            match self.squeeze(l, a, b, want, min_r, min_s)? {
                Some(true) => log.squeezed += 1,
                Some(false) => log.gave_up += 1,
                None => {}
            }
        }
        Ok(())
    }

    /// 본문 표(맨 위 문단의 표) 칸 문단들
    /// 글상자 · 표 안 표 속 칸 문단들(본문 최상위 표 칸은 [`Loc::Cell`] 로 따로)
    fn deep_locs(&self) -> Vec<Loc> {
        fn walk(
            par: &Paragraph,
            s: usize,
            p: usize,
            path: &mut Vec<(usize, usize, usize)>,
            out: &mut Vec<Loc>,
        ) {
            if path.len() >= DEEP {
                return;
            }
            for (k, c) in par.controls.iter().enumerate() {
                let kids: Vec<(usize, &Vec<Paragraph>)> = match c {
                    // 본문 최상위 표는 Loc::Cell 이 맡는다 — 그 안 표만(경로가 이미 있을 때)
                    Control::Table(t) => t
                        .cells
                        .iter()
                        .enumerate()
                        .map(|(ci, cell)| (ci, &cell.paragraphs))
                        .collect(),
                    Control::Shape(sh) => match sh.drawing().and_then(|d| d.text_box.as_ref()) {
                        Some(tb) => vec![(0, &tb.paragraphs)],
                        None => vec![],
                    },
                    _ => vec![],
                };
                let top_table = path.is_empty() && matches!(c, Control::Table(_));
                for (ci, paras) in kids {
                    for (cp, q) in paras.iter().enumerate() {
                        path.push((k, ci, cp));
                        if !path.is_empty() && !top_table && matches!(c, Control::Table(_)) {
                            let mut arr = [(0, 0, 0); DEEP];
                            arr[..path.len()].copy_from_slice(path);
                            out.push(Loc::Deep(s, p, arr, path.len()));
                        }
                        walk(q, s, p, path, out);
                        path.pop();
                    }
                }
            }
        }
        let mut v = vec![];
        for (s, sec) in self.core.document().sections.iter().enumerate() {
            for (p, par) in sec.paragraphs.iter().enumerate() {
                walk(par, s, p, &mut vec![], &mut v);
            }
        }
        v
    }

    /// 깊은 칸 문단의 글자 모양(장평 · 자간 · 크기) — [`Doc::char_props`] 의 `ratios` · `spacings` · `fontSize` 꼴
    fn deep_char_props(
        &self,
        s: usize,
        p: usize,
        path: &[(usize, usize, usize)],
        off: usize,
    ) -> Value {
        let mut arr = [(0, 0, 0); DEEP];
        arr[..path.len()].copy_from_slice(path);
        let Some(par) = self.para_at(Loc::Deep(s, p, arr, path.len())) else {
            return Value::Null;
        };
        let id = par.char_shape_id_at(off).unwrap_or(0) as usize;
        let Some(cs) = self.core.document().doc_info.char_shapes.get(id) else {
            return Value::Null;
        };
        json!({"ratios": cs.ratios, "spacings": cs.spacings, "fontSize": cs.base_size})
    }

    fn cell_locs(&self) -> Vec<Loc> {
        let mut v = vec![];
        for (s, sec) in self.core.document().sections.iter().enumerate() {
            for (p, par) in sec.paragraphs.iter().enumerate() {
                for (k, c) in par.controls.iter().enumerate() {
                    if let Control::Table(t) = c {
                        for (ci, cell) in t.cells.iter().enumerate() {
                            for cp in 0..cell.paragraphs.len() {
                                v.push(Loc::Cell(s, p, k, ci, cp));
                            }
                        }
                    }
                }
            }
        }
        v
    }

    /// 채운 문서 다듬기 — 위 규칙 전부. 쪽 수는 늘리지 않는다(여백 탓이면 되돌림)
    /// 본문 문단 끝줄이 짧게(반 줄 이하) 넘어가면 자간 · 장평을 줄여 한 줄 덜 — 기상상황보고처럼 전체 다듬기를
    /// 걸지 않는 서식용(사용자 2026-12-15 '…유 / 의' 한 글자 넘어감). 줄인 문단 수
    pub fn squeeze_widows(&mut self, min_r: i32, min_s: i32) -> Result<usize> {
        let body: Vec<Loc> = self
            .core
            .document()
            .sections
            .iter()
            .enumerate()
            .flat_map(|(s, sec)| (0..sec.paragraphs.len()).map(move |p| Loc::Body(s, p)))
            .collect();
        let mut n = 0;
        for l in body {
            if self.para_at(l).is_none_or(|p| p.text.trim().is_empty()) {
                continue;
            }
            for (a, b) in self.chunks(l) {
                let ls = self.lines_in(l, a, b);
                let k = ls.len();
                if k < 2 {
                    continue;
                }
                let last = b - ls[k - 1];
                let per = (ls[k - 1] - a) as f64 / (k - 1) as f64;
                if per <= 0.0 || last as f64 / per > 0.5 {
                    continue;
                }
                if let Some(true) = self.squeeze(l, a, b, k - 1, min_r, min_s)? {
                    n += 1;
                }
            }
        }
        Ok(n)
    }

    pub fn tidy(&mut self, o: &Tidy) -> Result<TidyLog> {
        let mut log = TidyLog::default();
        // 채운 뒤 아직 쪽을 안 나눴으면 먼저 나눈다 — rhwp 가 글상자 속 표가 자란 만큼 글상자를 키우는 것은 쪽 나눌 때라,
        // 낡은 쪽 수를 기준으로 삼으면 다듬기 편집 뒤 늘어난 쪽을 다듬기 탓으로 보고 여백을 되돌린다
        self.core.repaginate_if_needed();
        let pages0 = self.core.page_count();
        let body: Vec<Loc> = self
            .core
            .document()
            .sections
            .iter()
            .enumerate()
            .flat_map(|(s, sec)| (0..sec.paragraphs.len()).map(move |p| Loc::Body(s, p)))
            .collect();
        let word = json!({"koreanBreakUnit": 0, "englishBreakUnit": 0});
        // 0. 쪽 머리 상자 — 위아래 한 줄쯤(사용자: 너무 위에 붙어 있고 그 밑도)
        let mut titles = vec![];
        if o.title_pad != (0, 0) {
            for l in &body {
                let Loc::Body(s, p) = *l else { continue };
                let Some(par) = self.para_at(*l) else {
                    continue;
                };
                if par.column_type != rhwp::model::paragraph::ColumnBreakType::Page
                    || !par.text.trim().is_empty()
                    || !matches!(par.controls.first(), Some(Control::Shape(_)))
                {
                    continue;
                }
                let Ok(j) = self.core.get_shape_properties_native(s, p, 0) else {
                    continue;
                };
                let j: Value = serde_json::from_str(&j).unwrap_or(Value::Null);
                if j["treatAsChar"] != json!(true)
                    || j["outerMarginTop"].as_i64().unwrap_or(1) != 0
                    || j["outerMarginBottom"].as_i64().unwrap_or(1) != 0
                {
                    continue;
                }
                let set =
                    json!({"outerMarginTop": o.title_pad.0, "outerMarginBottom": o.title_pad.1});
                if self
                    .core
                    .set_shape_properties_native(s, p, 0, &set.to_string())
                    .is_ok()
                {
                    titles.push((s, p));
                    log.title_padded += 1;
                }
            }
        }
        // 1. 표 칸 — 단어 단위 · 2.5줄. 글상자 · 표 안 표 속 칸도(일일상황보고 기상 상자 — 특보 · 오늘 · 내일, 사용자 2026-12-15)
        let mut cells = self.cell_locs();
        cells.extend(self.deep_locs());
        for l in cells {
            let t = self.para_at(l).map(|p| p.text.clone()).unwrap_or_default();
            if t.trim().is_empty() {
                continue;
            }
            self.set_para(l, &word)?;
            self.tidy_lines(l, o, false, &mut log)?;
            // 괄호 한 덩어리 칸('(남/60대 외 1명)') — 한 줄로(사용자 2026-12-13). 더 세게 줄인다
            if one_group(&t) {
                let n = t.chars().count();
                if let Some(true) =
                    self.squeeze(l, 0, n, 1, o.note_min_ratio - 6, o.note_min_spacing - 6)?
                {
                    log.squeezed += 1;
                }
            }
        }
        // 2. 본문
        let mut fx: Option<f64> = None; // 내어쓰기 값 / px
        let mut prev = Class::Empty;
        let mut gapped: Vec<(Loc, Value)> = vec![];
        let mut spread: Vec<(Loc, i32)> = vec![]; // 줄 간격 넓힐 본문 문단 · 처음 값
        for l in body {
            let t = self.para_at(l).map(|p| p.text.clone()).unwrap_or_default();
            let cls = class_of(&t);
            if cls == Class::Empty {
                prev = cls;
                continue;
            }
            self.set_para(l, &word)?;
            let pp = self.para_props(l);
            // *, ※ — 맑은 고딕 · 작게
            let note = cls == Class::Note;
            if note {
                let n = t.chars().count();
                let first = t.chars().take_while(|c| c.is_whitespace()).count();
                let size = self.char_props(l, first)["fontSize"]
                    .as_f64()
                    .unwrap_or(1300.0);
                let mut j = json!({"fontSize": ((size - o.note_down * 100.0).max(800.0)) as i64});
                if let Some(f) = &o.note_font {
                    j["fontId"] = json!(self.core.find_or_create_font_id_native(f));
                }
                self.set_char(l, 0, n, &j)?;
                log.notes += 1;
            }
            // 내어쓰기 — 줄바꿈 없는 문단, 들여쓰기가 비어 있을 때
            let pre = prefix_len(&t);
            if pre > 0
                && !t.contains('\n')
                && pp["indentRaw"].as_i64().unwrap_or(0) == 0
                && self.line_starts(l).len() >= 2
                && let (Some(x0), Some(x1)) = (self.x_at(l, 0), self.x_at(l, pre))
                && x1 > x0
            {
                let f = match fx {
                    Some(f) => f,
                    None => {
                        let f = self.hang_scale(l).unwrap_or(PX);
                        fx = Some(f);
                        f
                    }
                };
                // 짝수로 — 저장값이 홀수면 한글은 단위를 CHAR(글자 수)로 읽는다(rhwp write_margin_child: stored = 값×2 +1 이면 CHAR). 2026-12-13 ※ 문단 둘째 줄이 멀리 밀렸다
                self.set_para(l, &json!({"indent": -hang_value(x1 - x0, f)}))?;
                log.hung += 1;
            }
            // 2.5줄 → 2줄 · *, ※ 는 두 줄 안 · 무조건 한 줄
            if o.one_line.iter().any(|k| t.contains(k.as_str())) {
                let n = t.chars().count();
                if let Some(true) = self.squeeze(l, 0, n, 1, 50, -50)? {
                    log.squeezed += 1;
                }
            } else {
                self.tidy_lines(l, o, note, &mut log)?;
            }
            // 양쪽 정렬 · 넘어간 낱말 끌어올리기 — 제목 · 가운데 · 오른쪽 정렬 문단은 그대로
            if o.fill
                && cls != Class::Head
                && !matches!(pp["alignment"].as_str(), Some("center") | Some("right"))
            {
                // 양쪽 정렬로 둔 문단(서식 2쪽 훈련 줄 · 꼭지 줄 — '(' 앞 내어쓰기)은 그대로 — 오른쪽 끝을 맞춘다(사용자 2026-12-18 "우측 여백 최대한 없게")
                if !matches!(pp["alignment"].as_str(), Some("left") | Some("justify")) {
                    self.set_para(l, &json!({"alignment": "left"}))?;
                }
                let justify = pp["alignment"].as_str() == Some("justify");
                let (min_r, min_s) = if note {
                    (
                        o.note_min_ratio.min(o.fill_min_ratio),
                        o.note_min_spacing.min(o.fill_min_spacing),
                    )
                } else if justify {
                    (
                        o.justify_min_ratio.min(o.fill_min_ratio),
                        o.justify_min_spacing.min(o.fill_min_spacing),
                    )
                } else {
                    (o.fill_min_ratio, o.fill_min_spacing)
                };
                let max_word = if justify { o.justify_max_word } else { 8 };
                log.pulled += self.pull_up(l, min_r, min_s, max_word)?;
            }
            // 문단 위 여백 — 새 항목(제목 5pt · ● · - 4pt), 앞 문단이 비지 않았고 지금 여백이 없을 때
            let g = match cls {
                Class::Head => o.head_gap,
                Class::Bullet | Class::Dash => o.gap,
                _ => 0,
            };
            if g > 0 && prev != Class::Empty && pp["spacingBeforeRaw"].as_i64().unwrap_or(0) == 0 {
                gapped.push((l, json!({"spacingBefore": 0})));
                self.set_para(l, &json!({"spacingBefore": g}))?;
                log.gaps += 1;
            }
            if pp["lineSpacingType"] == json!("Percent")
                && self.para_at(l).is_some_and(|p| p.controls.is_empty())
            {
                spread.push((l, pp["lineSpacing"].as_f64().unwrap_or(0.0) as i32));
            }
            prev = cls;
        }
        if self.core.page_count() > pages0 && !gapped.is_empty() {
            for (l, back) in &gapped {
                self.set_para(*l, back)?;
            }
            log.gaps_reverted = true;
        }
        if self.core.page_count() > pages0 {
            for &(s, p) in &titles {
                let _ = self.core.set_shape_properties_native(
                    s,
                    p,
                    0,
                    r#"{"outerMarginTop":0,"outerMarginBottom":0}"#,
                );
            }
            log.title_padded = 0;
        }
        // 줄 간격 넓히기 — 모두 같은 값(가장 흔한 처음 값)에서 10%씩, 쪽 수가 늘기 직전 한 단계 아래
        if o.spread_max > 0 && !spread.is_empty() && self.core.page_count() <= pages0 {
            let mut base: Vec<i32> = spread.iter().map(|x| x.1).collect();
            base.sort();
            let b0 = base[base.len() / 2];
            let pages = self.core.page_count();
            let set = |d: &mut Doc, add: i32| -> Result<()> {
                for &(l, v) in &spread {
                    if v == b0 {
                        d.set_para(l, &json!({"lineSpacing": v + add}))?;
                    }
                }
                Ok(())
            };
            let mut ok = 0;
            let mut add = 10;
            while b0 + add <= o.spread_max {
                set(self, add)?;
                if self.core.page_count() > pages {
                    break;
                }
                ok = add;
                add += 10;
            }
            let keep = (ok - 10).max(0); // 한 단계 물림
            set(self, keep)?;
            log.spread = if keep > 0 { b0 + keep } else { 0 };
        }
        Ok(log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 괄호_한_덩어리_칸() {
        assert!(one_group("(남/60대 외 1명)"));
        assert!(one_group("      (남/40대)"));
        assert!(!one_group("(인명) 경상 1명"));
        assert!(!one_group("(남/50대) (여/30대)"));
    }

    #[test]
    fn 머리_갈래와_길이() {
        assert_eq!(class_of(" ● (조치사항) 가"), Class::Bullet);
        assert_eq!(class_of("  - 화재"), Class::Dash);
        assert_eq!(class_of("    ※ 안전"), Class::Note);
        assert_eq!(class_of("       * 제설"), Class::Note);
        assert_eq!(class_of("    (국립공원) 2개"), Class::Cont);
        assert_eq!(class_of("\u{F02B1} 재난대응"), Class::Head);
        assert_eq!(class_of("   "), Class::Empty);
        assert_eq!(prefix_len(" ● (조치사항)"), 3);
        assert_eq!(prefix_len("    (국립공원)"), 4);
        assert_eq!(prefix_len("평문"), 0);
        // 홀수가 나오지 않는다(50.7px × 150 = 7605 → 7606)
        assert_eq!(hang_value(50.7, 150.0), 7606);
        assert!((1..400).all(|i| hang_value(i as f64 * 0.37, 150.0) % 2 == 0));
    }
}
