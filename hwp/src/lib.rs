//! rhwp 크레이트로 한글 서식을 채운다 — 0단계 확인용 얇은 껍데기.
//!
//! 지금 파이썬 서버판은 세 갈래로 rhwp 를 부른다:
//! - `rhwp` CLI(`emergency/rhwp_report.py` — fill-fields · insert-table · plan run …)
//! - `@rhwp/core` 라이브러리판을 node 로(`server/rhwp_pictures.mjs` · `server/rhwp_table.mjs`)
//!
//! 여기서는 둘 다 **같은 `DocumentCore` 한 벌**로 한다. 함수 이름은 JS 쪽(`getFieldList` …)과
//! 짝이 맞게 두었다 — 3단계에서 `rhwp_report` 를 옮길 때 그대로 따라 쓰려고.
//!
//! ⚠️ CLI 쪽 함정(`\r\n` 을 넣으면 라이브러리판이 둘째 줄을 버린다, 차례: 라이브러리 먼저 → CLI 마지막)은
//! 한 벌로 하면 없어진다. 줄바꿈은 늘 `\n`(문단 안 줄 바꿈)으로 넣는다.

mod tidy;
pub use tidy::{Tidy, TidyLog};

use rhwp::DocumentCore;
use rhwp::model::control::Control;
use serde::Deserialize;
use serde_json::{Value, json};

pub type Result<T> = std::result::Result<T, String>;

fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

/// 다른 문서에서 떼어 온 문단 조각(원본 서식 그대로 붙이기용) — [`Doc::fragment`]
#[derive(Clone, Default)]
pub struct Frag(pub Option<std::sync::Arc<rhwp::model::document::Document>>);
impl std::fmt::Debug for Frag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Frag({})",
            if self.0.is_some() { "있음" } else { "없음" }
        )
    }
}
/// 견줄 때는 있나 없나만
impl PartialEq for Frag {
    fn eq(&self, o: &Self) -> bool {
        self.0.is_some() == o.0.is_some()
    }
}

/// 꼭지 동그라미 — 글 속 `ch` 를 지름 `mm` · 색 `rgb`('#rrggbb') 동그라미 도형으로
#[derive(Debug, Clone)]
pub struct Dot {
    pub ch: char,
    pub mm: f64,
    pub rgb: String,
    /// 바닥선에서 띄울 높이(mm) — 0 이면 바닥선에 앉는다
    pub lift_mm: f64,
    /// 꼭지 앞 · 뒤 간격(mm, 도형 바깥 여백) — 빈칸 글자 대신. 한글 · rhwp 가 빈칸 폭을 달리 잡아 내어쓰기가 어긋났다(사용자 2026-12-15)
    pub left_mm: f64,
    pub gap_mm: f64,
    /// 둘째 줄부터 맞출 내어쓰기(HWPUNIT) — 있으면 이 값 그대로(서식에서 한글 Shift+Tab 으로 잰 값), 없으면 앞 여백 + 지름 + 뒤 여백
    pub hang_hu: Option<i64>,
    /// 꼭지 문단을 양쪽 정렬로(오른쪽 끝을 맞춘다 — 사용자 2026-12-18 "우측 여백 최대한 없게")
    pub justify: bool,
}

/// '#rrggbb' → 한글 색 값(0x00BBGGRR)
pub fn bgr(rgb: &str) -> i64 {
    let h = rgb.trim_start_matches('#');
    let v = |i: usize| i64::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    v(0) | (v(2) << 8) | (v(4) << 16)
}

/// mm → HWPUNIT(1인치 = 7200)
pub fn mm(v: f64) -> u32 {
    (v * 7200.0 / 25.4).round() as u32
}

/// 칸 하나의 이름과 자리(구역 · 문단 · 표/글상자/캡션 길) — 형식을 바꿔 적은 뒤 같은 칸인지 견줄 때
pub fn field_key(f: &Field) -> String {
    let l = &f.location;
    let path: Vec<String> = l
        .path
        .iter()
        .map(|q| {
            format!(
                "{}:{}:{}:{}",
                q.kind, q.control_index, q.cell_index, q.para_index
            )
        })
        .collect();
    format!(
        "{}|{}|{}|{}",
        f.name,
        l.section_index,
        l.para_index,
        path.join("/")
    )
}

/// `getFieldList` 한 줄(쓰는 것만).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub name: String,
    #[serde(default)]
    pub value: String,
    pub location: Location,
    pub start_char_idx: usize,
    pub end_char_idx: usize,
    pub cell_field: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub section_index: usize,
    pub para_index: usize,
    #[serde(default)]
    pub path: Vec<PathEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathEntry {
    #[serde(rename = "type")]
    pub kind: String,
    pub control_index: usize,
    #[serde(default)]
    pub cell_index: usize,
    pub para_index: usize,
}

impl Location {
    /// 표 칸 · 글상자 속이면 by-path 함수용 경로 — 글상자는 칸 0 으로 친다(rhwp_pictures.mjs `경로`)
    pub fn cell_path(&self) -> Vec<(usize, usize, usize)> {
        self.path
            .iter()
            .map(|p| {
                let cell = if p.kind == "cell" { p.cell_index } else { 0 };
                (p.control_index, cell, p.para_index)
            })
            .collect()
    }
    fn cell_path_json(&self) -> String {
        let v: Vec<Value> = self
            .cell_path()
            .iter()
            .map(|(c, i, p)| json!({"controlIndex": c, "cellIndex": i, "cellParaIndex": p}))
            .collect();
        Value::Array(v).to_string()
    }
}

/// 본문 최상위 표 하나의 자리(CLI `export-tables` 의 차례와 같다)
#[derive(Debug, Clone, Copy)]
pub struct TableAt {
    pub section: usize,
    pub para: usize,
    pub control: usize,
    pub rows: u16,
    pub cols: u16,
}

/// 칸 자리 — (구역, 문단, rhwp 경로)
pub type CellLoc = (usize, usize, Vec<(usize, usize, usize)>);

/// 표 안 표(한 겹) — 바깥 최상위 표 칸 문단에 든 표(일일상황보고 기온 · 강수량 표). rhwp 경로(path) API 로 고친다
#[derive(Debug, Clone)]
pub struct InnerTable {
    pub section: usize,
    pub para: usize,
    /// 바깥 표까지 — [(바깥 표 control, 칸 차례, 칸 문단)]
    pub steps: Vec<(usize, usize, usize)>,
    /// 칸 문단 안에서 이 표의 control 차례
    pub control: usize,
    pub rows: u16,
    pub cols: u16,
}

impl InnerTable {
    fn path(&self) -> Vec<(usize, usize, usize)> {
        let mut v = self.steps.clone();
        v.push((self.control, 0, 0));
        v
    }
}

/// 조각 글자 하나 — rhwp_pictures.mjs `rich.runs` 의 한 줄
#[derive(Debug, Clone, Default)]
pub struct Run {
    pub text: String,
    pub superscript: bool,
    pub color: Option<String>,
    /// Some(true) 굵게 · Some(false) 굵게 끄기 · None 손대지 않음
    pub bold: Option<bool>,
    pub pt: Option<f64>,
    pub font: Option<String>,
    pub strike: bool,
}

/// 문단 목록 한 줄의 조각(rhwp_pictures.mjs `paras.lines` — [글자, 굵게, pt, 자간%, 글꼴?])
#[derive(Debug, Clone, Default)]
pub struct ParaRun {
    pub text: String,
    pub bold: bool,
    pub pt: Option<f64>,
    pub spacing: i32,
    pub font: Option<String>,
    /// 글자 색 '#rrggbb'(없으면 칸 것 그대로)
    pub color: Option<String>,
}

/// 그림을 칸에 맞추는 법 — rhwp_pictures.mjs `fit`
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fit {
    /// 높이 h_mm, 가로는 비율대로
    Height(f64),
    /// 칸 안쪽에 비율대로
    Fit,
    /// 칸 안쪽에 꽉
    Fill,
    /// 칸 폭 안 · 높이 h_mm 까지, 비율대로(로고 — 칸이 그림만큼 자란다)
    Width(Option<f64>),
    /// 정한 크기(mm) — 칸을 먼저 재서 그림을 칸 비율로 잘라 둔 'cover'
    Size(f64, f64),
}

pub struct Doc {
    pub core: DocumentCore,
}

impl Doc {
    pub fn open(bytes: &[u8]) -> Result<Self> {
        Ok(Self {
            core: DocumentCore::from_bytes(bytes).map_err(e)?,
        })
    }
    pub fn open_path(p: impl AsRef<std::path::Path>) -> Result<Self> {
        Self::open(&std::fs::read(p).map_err(e)?)
    }
    /// .hwp 바이트(옛 형식 — 보고서는 export_hwpx. 0.9.0 의 hwpx 는 누름틀 안 둘째 줄을 잃었으나 0.9.2 는 지킨다)
    pub fn export_hwp(&self) -> Result<Vec<u8>> {
        // 어댑터 길 — HWPX 서식(호우 대처상황)을 압축 HWP 로 맞춘다. native 는 비압축으로 써서 한글이 '손상된 스크립트' 경고(2026-11-26 윈도)
        self.core.export_hwp_with_adapter().map_err(e)
    }

    /// .hwpx 바이트 — 표준 문서 형식(OWPML). 보고서 · 서식 저장은 이것으로.
    /// rhwp 가 HWPX 로 적으며 빈 누름틀을 잃는 일이 있어(상황판단회의 `기상전망1` — 같은 문단 둘째 빈 칸) 다시 열어 칸을 견주고,
    /// 잃은 칸이 든 문단의 칸만 한 번 채웠다 비워 범위를 바로 세운 뒤 다시 적는다(모든 칸에 하면 빈 칸 안내문 그림이 달라져 그 문단만)
    pub fn export_hwpx(&mut self) -> Result<Vec<u8>> {
        let x = self.core.export_hwpx_native().map_err(e)?;
        let want = self.field_keys();
        let got = Doc::open(&x)?.field_keys();
        // 잃은 칸이 든 문단(같은 자리)의 칸 모두 — 앞 빈 칸과 붙어 있어 같이 바로 세워야 한다
        let spot = |k: &str| {
            k.split_once('|')
                .map(|(_, at)| at.to_string())
                .unwrap_or_default()
        };
        let lost_spots: Vec<String> = want
            .iter()
            .filter(|(k, _)| !got.iter().any(|(g, _)| g == k))
            .map(|(k, _)| spot(k))
            .collect();
        let lost: Vec<(String, usize)> = want
            .iter()
            .filter(|(k, _)| lost_spots.contains(&spot(k)))
            .map(|(_, n)| n.clone())
            .collect();
        let x = if lost.is_empty() {
            x
        } else {
            for (name, k) in &lost {
                self.core
                    .set_field_value_by_name_at(name, *k, " ")
                    .map_err(e)?;
                self.core
                    .set_field_value_by_name_at(name, *k, "")
                    .map_err(e)?;
            }
            self.core.export_hwpx_native().map_err(e)?
        };
        // 원본에 끝 표시 없이 남은 반쪽 누름틀(칸으로 안 보임)은 HWPX 가 온전한 빈 칸으로 되살린다 — 본문 문단의 것만 지운다
        let mut d = Doc::open(&x)?;
        let extra: Vec<Field> = d
            .fields()
            .into_iter()
            .filter(|f| {
                !f.name.is_empty()
                    && f.location.path.is_empty()
                    && !want.iter().any(|(k, _)| *k == field_key(f))
            })
            .collect();
        if extra.is_empty() {
            return Ok(x);
        }
        for f in extra.iter().rev() {
            d.core
                .remove_field_at(
                    f.location.section_index,
                    f.location.para_index,
                    f.start_char_idx,
                )
                .map_err(e)?;
        }
        d.core.export_hwpx_native().map_err(e)
    }
    /// 이름 있는 칸마다 (이름|자리, (이름, 같은 이름 중 몇째))
    fn field_keys(&self) -> Vec<(String, (String, usize))> {
        let mut seen: std::collections::HashMap<String, usize> = Default::default();
        self.fields()
            .into_iter()
            .filter(|f| !f.name.is_empty())
            .map(|f| {
                let k = seen.entry(f.name.clone()).or_default();
                let at = (f.name.clone(), *k);
                *k += 1;
                (field_key(&f), at)
            })
            .collect()
    }

    /// 문서의 글을 모두 바꾼다(CLI replace-text) — 서식에 박힌 예시 글(일일상황보고 '17시' → '07시'). 바꾼 결과 JSON
    pub fn replace_all(&mut self, find: &str, to: &str) -> Result<String> {
        self.core.replace_all_native(find, to, true).map_err(e)
    }

    // ── 누름틀 ─────────────────────────────────────────────

    pub fn fields(&self) -> Vec<Field> {
        serde_json::from_str(&self.core.get_field_list_json()).unwrap_or_default()
    }
    pub fn field_names(&self) -> std::collections::BTreeSet<String> {
        self.fields()
            .into_iter()
            .map(|f| f.name)
            .filter(|n| !n.is_empty())
            .collect()
    }
    /// 같은 이름 칸 **모두**에 같은 글자(CLI `fill-fields` 의 `이름[k]` 를 하나씩 — rhwp_report.서식채우기).
    /// 채운 칸 수를 돌려준다.
    pub fn fill(&mut self, name: &str, value: &str) -> Result<usize> {
        let value = value.replace("\r\n", "\n").replace('\r', "\n");
        let n = self.fields().iter().filter(|f| f.name == name).count();
        for k in 0..n {
            self.core
                .set_field_value_by_name_at(name, k, &value)
                .map_err(e)?;
        }
        Ok(n)
    }
    /// 같은 이름 칸 **모두**에서 둘째 문단부터 지운다(채우기 전에) → 지운 문단 수. 채우기는 첫 문단만 바꿔서, 서식에
    /// 줄을 바꿔 적어 둔 예시 글('북서내륙에는 곳에 따라 소나기')이 보고서마다 따라왔다(사용자 2026-12-22). 표 칸만
    pub fn drop_tail(&mut self, name: &str) -> Result<usize> {
        let mut n = 0;
        for f in self.fields().into_iter().filter(|f| f.name == name) {
            let l = &f.location;
            let (s, p) = (l.section_index, l.para_index);
            let mut path = l.cell_path();
            let Some(last) = path.last_mut() else {
                continue;
            };
            last.2 += 1;
            while let Ok(t) = self
                .core
                .get_text_in_cell_by_path(s, p, &path, 0, usize::MAX / 2)
            {
                let len = t.chars().count();
                if len > 0 {
                    self.core
                        .delete_text_in_cell_by_path(s, p, &path, 0, len)
                        .map_err(e)?;
                }
                self.core
                    .merge_paragraph_in_cell_by_path(s, p, &path)
                    .map_err(e)?;
                n += 1;
            }
        }
        Ok(n)
    }
    pub fn fill_many<'a>(
        &mut self,
        pairs: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Vec<String>> {
        let mut missing = vec![];
        for (k, v) in pairs {
            if self.fill(k, v)? == 0 {
                missing.push(k.to_string());
            }
        }
        Ok(missing)
    }

    /// 칸 글 속 표시 글자(`mark`)를 덧말로 — 본말 · 덧말 · 아래에. 한 칸 안에서 뒤에서부터 바꾼다(앞 자리가 밀리지 않게).
    /// 바꾼 수를 돌려준다. 못 찾은 표시는 그대로 남으니 부르는 쪽이 글로 바꾼다
    pub fn ruby_marks(
        &mut self,
        name: &str,
        items: &[(char, String, String, bool)],
    ) -> Result<usize> {
        let mut done = 0;
        let mut k = 0;
        while let Some(f) = self.fields().into_iter().filter(|f| f.name == name).nth(k) {
            k += 1;
            let l = &f.location;
            let a = f.start_char_idx;
            let len = f.end_char_idx.saturating_sub(a);
            done += self.ruby_in(l.section_index, l.para_index, &l.cell_path(), a, len, items)?;
        }
        Ok(done)
    }

    /// [`Doc::ruby_marks`] 의 자리판 — [`Doc::rich_at`] 으로 채운 칸들((구역, 문단, 경로, 글 길이))
    pub fn ruby_marks_at(
        &mut self,
        locs: &[(CellLoc, usize)],
        items: &[(char, String, String, bool)],
    ) -> Result<usize> {
        let mut done = 0;
        for ((s, p, path), len) in locs {
            done += self.ruby_in(*s, *p, path, 0, *len, items)?;
        }
        Ok(done)
    }

    fn ruby_in(
        &mut self,
        s: usize,
        p: usize,
        path: &[(usize, usize, usize)],
        a: usize,
        len: usize,
        items: &[(char, String, String, bool)],
    ) -> Result<usize> {
        let text = if path.is_empty() {
            self.core.get_text_range_native(s, p, a, len)
        } else {
            self.core.get_text_in_cell_by_path(s, p, path, a, len)
        }
        .map_err(e)?;
        // (자리, 덧말 차례) — 뒤에서부터
        let mut at: Vec<(usize, usize)> = text
            .chars()
            .enumerate()
            .filter_map(|(i, c)| items.iter().position(|it| it.0 == c).map(|n| (a + i, n)))
            .collect();
        at.sort_by_key(|x| std::cmp::Reverse(x.0));
        let mut done = 0;
        for (off, n) in at {
            let (_, main, ruby, below) = &items[n];
            let host = if path.is_empty() {
                self.core.delete_text_native(s, p, off, 1).map_err(e)?;
                rhwp::document_core::ComposeHost::Body { sec: s, para: p }
            } else {
                self.core
                    .delete_text_in_cell_by_path(s, p, path, off, 1)
                    .map_err(e)?;
                rhwp::document_core::ComposeHost::Cell {
                    sec: s,
                    parent_para: p,
                    path,
                }
            };
            let j = json!({"mainText": main, "rubyText": ruby, "below": below, "styleId": null})
                .to_string();
            self.core.insert_ruby_at(host, off, &j).map_err(e)?;
            done += 1;
        }
        Ok(done)
    }

    /// 칸 `name` 이 든 표에 그 줄 아래로 `extra` 줄을 더한다 — 다른 칸의 개체(꼭지 동그라미 등)는 새 줄에도 복사.
    /// 새 줄의 같은 칸 자리를 차례대로 돌려준다([`Doc::rich_at`] 으로 채운다). 칸이 표 안에 없으면 빈 목록
    pub fn field_add_rows(&mut self, name: &str, extra: usize) -> Result<Vec<CellLoc>> {
        let Some(f) = self.fields().into_iter().find(|f| f.name == name) else {
            return Ok(vec![]);
        };
        let l = &f.location;
        let (s, p, path) = (l.section_index, l.para_index, l.cell_path());
        let Some(&(tc, ci, _)) = path.last() else {
            return Ok(vec![]);
        };
        let cells = |d: &Self| -> Vec<(u16, u16, usize)> {
            d.table_by_path(s, p, &path)
                .map(|t| {
                    t.cells
                        .iter()
                        .map(|c| {
                            (
                                c.row,
                                c.col,
                                c.paragraphs.first().map_or(0, |q| q.controls.len()),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let before = cells(self);
        let Some(&(row, col, _)) = before.get(ci) else {
            return Ok(vec![]);
        };
        for _ in 0..extra {
            self.core
                .insert_table_row_by_path_native(s, p, &path, row, true)
                .map_err(e)?;
        }
        let after = cells(self);
        let idx = |r: u16, c: u16| after.iter().position(|x| x.0 == r && x.1 == c);
        let mut out = vec![];
        for k in 1..=extra as u16 {
            let r = row + k;
            // 같은 줄 다른 칸의 개체(꼭지) — 원래 줄 칸 0 문단의 개체를 새 칸 0 문단 앞에
            for &(r0, c0, n) in before
                .iter()
                .filter(|x| x.0 == row && x.1 != col && x.2 > 0)
            {
                let (Some(src), Some(dst)) = (idx(r0, c0), idx(r, c0)) else {
                    continue;
                };
                let mut sp = path.clone();
                *sp.last_mut().expect("경로") = (tc, src, 0);
                let mut dp = path.clone();
                *dp.last_mut().expect("경로") = (tc, dst, 0);
                for ctl in 0..n {
                    self.core.copy_control_native(s, p, &sp, ctl).map_err(e)?;
                    self.core
                        .paste_internal_in_cell_by_path_native(s, p, &dp, 0)
                        .map_err(e)?;
                }
            }
            if let Some(d) = idx(r, col) {
                let mut np = path.clone();
                *np.last_mut().expect("경로") = (tc, d, 0);
                out.push((s, p, np));
            }
        }
        Ok(out)
    }

    /// 경로(마지막이 표 개체)가 가리키는 표
    fn table_by_path(
        &self,
        s: usize,
        p: usize,
        path: &[(usize, usize, usize)],
    ) -> Option<&rhwp::model::table::Table> {
        let mut para = self.core.document().sections.get(s)?.paragraphs.get(p)?;
        for (i, &(ctl, cell, cp)) in path.iter().enumerate() {
            let c = para.controls.get(ctl)?;
            if i + 1 == path.len() {
                return match c {
                    Control::Table(t) => Some(t),
                    _ => None,
                };
            }
            para = match c {
                Control::Table(t) => t.cells.get(cell)?.paragraphs.get(cp)?,
                Control::Shape(sh) => sh.drawing()?.text_box.as_ref()?.paragraphs.get(cp)?,
                _ => return None,
            };
        }
        None
    }

    /// 칸 자리(구역, 문단, 경로)의 첫 문단에 조각 글자 — 새로 더한 빈 칸용([`Doc::field_add_rows`]). 넣은 글 길이를 돌려준다
    pub fn rich_at(&mut self, loc: &CellLoc, runs: &[Run]) -> Result<usize> {
        let (s, p, path) = (loc.0, loc.1, &loc.2);
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        let base = 0; // 새로 더한 빈 칸
        self.core
            .insert_text_in_cell_by_path(s, p, path, base, &text)
            .map_err(e)?;
        let mut at = base;
        for r in runs {
            let len = r.text.chars().count();
            let mut props = serde_json::Map::new();
            if r.superscript {
                props.insert("superscript".into(), json!(true));
            }
            if let Some(col) = &r.color {
                props.insert("textColor".into(), json!(col));
            }
            if let Some(b) = r.bold {
                props.insert("bold".into(), json!(b));
            }
            if let Some(pt) = r.pt {
                props.insert("fontSize".into(), json!((pt * 100.0).round() as i64));
            }
            if !props.is_empty() && len > 0 {
                self.core
                    .apply_char_format_in_cell_by_path(
                        s,
                        p,
                        path,
                        at,
                        at + len,
                        &Value::Object(props).to_string(),
                    )
                    .map_err(e)?;
            }
            at += len;
        }
        // 글 속 '\n' 은 칸 문단 나누기로 — 한글은 글자 '\n' 을 줄 바꿈으로 그리지만 rhwp 미리보기는 한 줄로 그었다
        // (특보 둘째 줄의 '※ 12/15 7시 완화 예정 …', 사용자 2026-12-15). 뒤에서부터 나눠 앞 자리가 밀리지 않게.
        // 돌려주는 길이는 첫 문단 것(덧말 자리 찾기는 첫 문단 안에서)
        let breaks: Vec<usize> = text
            .chars()
            .enumerate()
            .filter(|(_, c)| *c == '\n')
            .map(|(i, _)| i)
            .collect();
        if !breaks.is_empty() && !path.is_empty() {
            for &i in breaks.iter().rev() {
                self.core
                    .delete_text_in_cell_by_path(s, p, path, i, 1)
                    .map_err(e)?;
                self.core
                    .split_paragraph_in_cell_by_path(s, p, path, i, None)
                    .map_err(e)?;
            }
            return Ok(breaks[0]);
        }
        Ok(text.chars().count())
    }

    /// 같은 이름 칸 모두에 조각 글자 + 서식(rhwp_pictures.mjs `rich`).
    /// 칸 번호는 겹칠 수 있어 위치로 지우고 쓰며, 한 칸을 고치면 위치가 밀리므로 칸마다 목록을 다시 읽는다.
    pub fn rich(&mut self, name: &str, runs: &[Run]) -> Result<usize> {
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        let mut n = 0;
        while let Some(f) = self.fields().into_iter().filter(|f| f.name == name).nth(n) {
            let l = &f.location;
            let (s, p) = (l.section_index, l.para_index);
            let path = l.cell_path();
            let body = path.is_empty();
            let a = f.start_char_idx;
            let c = &mut self.core;
            if f.end_char_idx > a {
                if body {
                    c.delete_text_native(s, p, a, f.end_char_idx - a)
                        .map_err(e)?;
                } else {
                    c.delete_text_in_cell_by_path(s, p, &path, a, f.end_char_idx - a)
                        .map_err(e)?;
                }
            }
            if body {
                c.insert_text_native(s, p, a, &text).map_err(e)?;
            } else {
                c.insert_text_in_cell_by_path(s, p, &path, a, &text)
                    .map_err(e)?;
            }
            let mut at = a;
            for r in runs {
                let len = r.text.chars().count();
                let mut props = serde_json::Map::new();
                if r.superscript {
                    props.insert("superscript".into(), json!(true));
                }
                if r.strike {
                    props.insert("strikethrough".into(), json!(true));
                }
                if let Some(col) = &r.color {
                    props.insert("textColor".into(), json!(col));
                }
                if let Some(b) = r.bold {
                    props.insert("bold".into(), json!(b));
                }
                if let Some(pt) = r.pt {
                    props.insert("fontSize".into(), json!((pt * 100.0).round() as i64));
                }
                if let Some(font) = &r.font {
                    // 이름(fontFamily)은 조용히 무시된다 — 번호로
                    props.insert(
                        "fontId".into(),
                        json!(c.find_or_create_font_id_native(font)),
                    );
                }
                if !props.is_empty() && len > 0 {
                    let pj = Value::Object(props).to_string();
                    if body {
                        c.apply_char_format_native(s, p, at, at + len, &pj)
                            .map_err(e)?;
                    } else {
                        c.apply_char_format_in_cell_by_path(s, p, &path, at, at + len, &pj)
                            .map_err(e)?;
                    }
                }
                at += len;
            }
            n += 1;
        }
        Ok(n)
    }

    /// 본문 칸 하나를 줄마다 문단 하나씩으로(rhwp_pictures.mjs `paras` — 상황판단회의 Ⅱ장). 칸을 걷어 내고 첫 줄은 그 자리에,
    /// 다음 줄들은 문단을 갈라 새 문단에(칸 문단 모양을 물려받고, 칸 앞 글자를 똑같이 앞에 둔다)
    pub fn para_lines(&mut self, name: &str, lines: &[Vec<ParaRun>]) -> Result<()> {
        self.para_lines_with(name, lines, None)
    }

    /// [`para_lines`] + 꼭지 글자(`Dot.ch`)를 글자처럼 취급한 동그라미 도형으로 바꾼다 —
    /// 1쪽 '기상특보' 앞 동그라미(지름 2mm · 남색 · 선 없음)와 같은 개체로(사용자 2026-12-14)
    pub fn para_lines_with(
        &mut self,
        name: &str,
        lines: &[Vec<ParaRun>],
        dot: Option<&Dot>,
    ) -> Result<()> {
        let f = self
            .fields()
            .into_iter()
            .find(|f| f.name == name)
            .ok_or(format!("칸 없음: {name}"))?;
        if !f.location.cell_path().is_empty() {
            return Err(format!("{name}: 본문 칸이 아니다"));
        }
        let (s, a) = (f.location.section_index, f.start_char_idx);
        let mut p = f.location.para_index;
        self.core.set_field_value_by_name(name, "").map_err(e)?;
        let lead = self.core.get_text_range_native(s, p, 0, a).map_err(e)?;
        let lead_fmt = if a > 0 {
            let j: Value = serde_json::from_str(
                &self
                    .core
                    .get_char_properties_at_native(s, p, 0)
                    .map_err(e)?,
            )
            .map_err(e)?;
            Some(json!({"spacings": j["spacings"]}).to_string())
        } else {
            None
        };
        self.core.remove_field_at(s, p, a).map_err(e)?;
        let mut marks: Vec<(usize, usize, bool)> = vec![];
        for (i, runs) in lines.iter().enumerate() {
            if i > 0 {
                let len = self.core.get_paragraph_length_native(s, p).map_err(e)?;
                let r: Value = serde_json::from_str(
                    &self
                        .core
                        .split_paragraph_native(s, p, len, None)
                        .map_err(e)?,
                )
                .map_err(e)?;
                p = r["paraIdx"].as_u64().ok_or("문단 가르기 결과가 없다")? as usize;
                self.core.insert_text_native(s, p, 0, &lead).map_err(e)?;
                if let Some(lf) = &lead_fmt {
                    self.core
                        .apply_char_format_native(s, p, 0, a, lf)
                        .map_err(e)?;
                }
            }
            let text: String = runs.iter().map(|r| r.text.as_str()).collect();
            self.core.insert_text_native(s, p, a, &text).map_err(e)?;
            let mut at = a;
            for r in runs {
                let n = r.text.chars().count();
                let mut props = json!({"bold": r.bold, "spacings": vec![r.spacing; 7]});
                if let Some(pt) = r.pt {
                    props["fontSize"] = json!((pt * 100.0).round() as i64);
                }
                if let Some(font) = &r.font {
                    props["fontId"] = json!(self.core.find_or_create_font_id_native(font));
                }
                if let Some(c) = &r.color {
                    props["textColor"] = json!(c);
                }
                if n > 0 {
                    self.core
                        .apply_char_format_native(s, p, at, at + n, &props.to_string())
                        .map_err(e)?;
                }
                at += n;
            }
            if let Some(d) = dot {
                // 양쪽 정렬은 꼭지 줄만이 아니라 이 칸에 쓴 문단 모두(- · * 줄도 오른쪽 끝까지)
                if d.justify {
                    self.core
                        .apply_para_format_native(s, p, r#"{"alignment":"justify"}"#)
                        .map_err(e)?;
                }
                for (i, c) in text.chars().enumerate() {
                    if c == d.ch {
                        // 줄 첫머리 꼭지(앞에 빈칸만 있음)인가 — 내어쓰기 · 정렬은 그 문단에만
                        let head = text.chars().take(i).all(char::is_whitespace);
                        marks.push((p, a + i, head));
                    }
                }
            }
        }
        // 줄을 다 쓴 뒤 뒤에서부터 도형으로 — 쓰는 중에 넣으면 문단 가르기 길이가 어긋나 끝 글자가 다음 줄로 간다
        if let Some(d) = dot {
            for (p, off, head) in marks.into_iter().rev() {
                self.circle_at(s, p, off, d)?;
                if !head {
                    continue;
                }
                // 둘째 줄부터 글 시작에 맞게 내어쓰기 — 서식에서 잰 값, 없으면 앞 여백 + 지름 + 뒤 여백(mm 로 딱 — 재지 않는다)
                let hu = d.hang_hu.or_else(|| {
                    (d.left_mm + d.gap_mm > 0.0).then(|| mm(d.left_mm + d.mm + d.gap_mm) as i64)
                });
                let mut j = json!({});
                if let Some(hu) = hu {
                    j["indent"] = json!(-2 * hu); // 문단 모양 값 = HWPUNIT 의 두 배(1px = 150)
                }
                if d.justify {
                    j["alignment"] = json!("justify");
                }
                if j.as_object().is_some_and(|o| !o.is_empty()) {
                    self.core
                        .apply_para_format_native(s, p, &j.to_string())
                        .map_err(e)?;
                }
            }
        }
        Ok(())
    }

    /// 문단 (s, p) 의 off 자리 글자 하나를 동그라미 도형(글자처럼 취급)으로 바꾼다
    fn circle_at(&mut self, s: usize, p: usize, off: usize, d: &Dot) -> Result<()> {
        self.core.delete_text_native(s, p, off, 1).map_err(e)?;
        let w = mm(d.mm);
        let r: Value = serde_json::from_str(
            &self
                .core
                .create_shape_control_native(
                    s,
                    p,
                    off,
                    w,
                    w,
                    0,
                    0,
                    true,
                    "Square",
                    "ellipse",
                    false,
                    false,
                    &[],
                )
                .map_err(e)?,
        )
        .map_err(e)?;
        let (pi, ci) = (
            r["paraIdx"].as_u64().ok_or("도형 문단이 없다")? as usize,
            r["controlIdx"].as_u64().ok_or("도형 번호가 없다")? as usize,
        );
        let props = json!({
            "fillType": "solid",
            "fillBgColor": bgr(&d.rgb),
            "lineType": 0,
            "borderWidth": 0,
        });
        self.core
            .set_shape_properties_native(s, pi, ci, &props.to_string())
            .map_err(e)?;
        // 글자처럼 취급한 도형은 아래 끝이 글자 바닥선에 앉아 꼭지가 글보다 내려가 보인다(사용자 2026-12-15 — 손으로 만든 문서와 견줌).
        // 아래 바깥 여백만큼 위로 뜬다 — 동그라미 가운데가 글자 가운데쯤 오게
        if let Some(Control::Shape(sh)) = self
            .core
            .document_mut()
            .sections
            .get_mut(s)
            .and_then(|x| x.paragraphs.get_mut(pi))
            .and_then(|x| x.controls.get_mut(ci))
        {
            let m = &mut sh.common_mut().margin;
            m.bottom = mm(d.lift_mm) as _;
            m.left = mm(d.left_mm) as _;
            m.right = mm(d.gap_mm) as _;
        }
        Ok(())
    }

    /// 본문 칸 문단과 그 앞 before 개 문단을 통째로 지운다(rhwp_pictures.mjs `drop` — 끈 묶음 · 쓸 줄이 없는 칸).
    /// host = 표 칸 안 누름틀이면 그 표가 든 본문 문단을. 지웠으면 true
    pub fn drop_paras(&mut self, name: &str, before: usize, host: bool) -> Result<bool> {
        let Some(f) = self.fields().into_iter().find(|f| f.name == name) else {
            return Ok(false);
        };
        if !f.location.cell_path().is_empty() && !host {
            return Ok(false);
        }
        let (s, p) = (f.location.section_index, f.location.para_index);
        for q in (p.saturating_sub(before)..=p).rev() {
            self.core.delete_paragraph_native(s, q).map_err(e)?;
        }
        Ok(true)
    }

    // ── 그림 ───────────────────────────────────────────────

    /// 칸 안쪽 폭 · 높이(mm) — 표 칸 누름틀만
    pub fn cell_inner_mm(&self, f: &Field) -> Result<(f64, f64)> {
        let path = f.location.cell_path();
        let last = path.last().ok_or("표 칸 누름틀이 아니다")?;
        let j: Value = serde_json::from_str(
            &self
                .core
                .get_cell_properties_by_cell_path_native(
                    f.location.section_index,
                    f.location.para_index,
                    &path,
                    last.1,
                )
                .map_err(e)?,
        )
        .map_err(e)?;
        let g = |k: &str| j[k].as_f64().unwrap_or(0.0);
        let w = g("width") - g("paddingLeft") - g("paddingRight") - 60.0;
        let h = g("height") - g("paddingTop") - g("paddingBottom") - 60.0;
        Ok((w * 25.4 / 7200.0, h * 25.4 / 7200.0))
    }

    /// 누름틀 `name`(첫 칸) 자리에 PNG 를 글자처럼 넣는다(rhwp_pictures.mjs `icons`).
    /// 표 칸이면 칸 글자를 비우고 옛 그림을 지운 뒤, 본문 칸이면 그 자리에 높이 h_mm 로.
    pub fn picture_in_field(&mut self, name: &str, png: &[u8], fit: Fit) -> Result<()> {
        let f = self
            .fields()
            .into_iter()
            .find(|f| f.name == name)
            .ok_or(format!("칸 없음: {name}"))?;
        let (pw, ph) = png_size(png)?;
        let (s, p) = (f.location.section_index, f.location.para_index);
        if f.location.path.is_empty() {
            let (Fit::Height(h) | Fit::Width(Some(h)) | Fit::Size(_, h)) = fit else {
                return Err("본문 칸은 높이(h_mm)가 있어야 한다".into());
            };
            // 빈 칸이면 한글이 빨간 안내문을 그림 옆에 보인다 — 빈칸 하나로 막는다
            self.core.set_field_value_by_name(name, " ").map_err(e)?;
            let w = h * pw as f64 / ph as f64;
            let r = self
                .core
                .insert_picture_native(
                    s,
                    p,
                    f.start_char_idx,
                    &[],
                    png,
                    mm(w),
                    mm(h),
                    pw,
                    ph,
                    "png",
                    name,
                    None,
                    None,
                )
                .map_err(e)?;
            let ci = control_idx(&r)?;
            self.core
                .set_picture_properties_native(s, p, ci, r#"{"treatAsChar":true}"#)
                .map_err(e)?;
            return Ok(());
        }
        if f.location.path.last().map(|x| x.kind.as_str()) != Some("cell") {
            return Err(format!("{name}: 표 칸 누름틀이 아니다"));
        }
        self.core.set_field_value_by_name(name, "").map_err(e)?;
        let cpj = f.location.cell_path_json();
        // 칸에 이미 든 그림을 먼저 지운다(일일상황보고 서식은 지난 날씨 그림이 남아 있다)
        let mut i = 0;
        while i < 8 {
            if self
                .core
                .delete_cell_picture_control_by_path_native(s, p, &cpj, i)
                .is_err()
            {
                i += 1;
            }
        }
        let (cw, ch) = self.cell_inner_mm(&f)?;
        let (pwf, phf) = (pw as f64, ph as f64);
        let (w, h) = match fit {
            Fit::Height(h) => ((h * pwf / phf).round(), h), // 가로는 비율대로 · 정수 mm(rhwp_pictures.mjs Math.round)
            Fit::Fill => (cw, ch),
            Fit::Fit => {
                let k = (cw / pwf).min(ch / phf);
                (pwf * k, phf * k)
            }
            Fit::Size(w, h) => (w, h),
            Fit::Width(hmax) => {
                let k = (cw / pwf).min(hmax.unwrap_or(1e9) / phf);
                (pwf * k, phf * k)
            }
        };
        let path = f.location.cell_path();
        let r = self
            .core
            .insert_picture_in_cell_native(
                s,
                p,
                0,
                &path,
                png,
                mm(w),
                mm(h),
                pw,
                ph,
                "png",
                name,
                None,
                None,
            )
            .map_err(e)?;
        let ci = control_idx(&r)?;
        self.core
            .set_cell_picture_properties_by_path_native(s, p, &cpj, ci, r#"{"treatAsChar":true}"#)
            .map_err(e)?;
        Ok(())
    }

    /// 문단 `para` 의 `control` 번째 글상자 안에 그림(글자처럼) — rhwp_pictures.mjs `textboxes`(기상상황보고 날씨누리 지도)
    pub fn picture_in_textbox(
        &mut self,
        para: usize,
        control: usize,
        png: &[u8],
        w_mm: f64,
        h_mm: f64,
    ) -> Result<()> {
        let (pw, ph) = png_size(png)?;
        let path = [(control, 0usize, 0usize)];
        let r = self
            .core
            .insert_picture_in_cell_native(
                0,
                para,
                0,
                &path,
                png,
                mm(w_mm),
                mm(h_mm),
                pw,
                ph,
                "png",
                "map",
                None,
                None,
            )
            .map_err(e)?;
        let ci = control_idx(&r)?;
        let pj = json!([{"controlIndex": control, "cellIndex": 0, "cellParaIndex": 0}]).to_string();
        self.core
            .set_cell_picture_properties_by_path_native(0, para, &pj, ci, r#"{"treatAsChar":true}"#)
            .map_err(e)?;
        Ok(())
    }

    // ── 표 ─────────────────────────────────────────────────

    /// 본문 최상위 표들, 문서 차례대로
    pub fn tables(&self) -> Vec<TableAt> {
        let mut out = vec![];
        for (si, sec) in self.core.document().sections.iter().enumerate() {
            for (pi, para) in sec.paragraphs.iter().enumerate() {
                for (ci, ctl) in para.controls.iter().enumerate() {
                    if let Control::Table(t) = ctl {
                        out.push(TableAt {
                            section: si,
                            para: pi,
                            control: ci,
                            rows: t.row_count,
                            cols: t.col_count,
                        });
                    }
                }
            }
        }
        out
    }
    /// (행, 열) → 칸 번호. 합친 칸이 있는 표는 `행 * 열 수 + 열` 이 맞지 않는다(rhwp_table.mjs 는 새로 만든 표에만
    /// 써서 괜찮았다) — 칸 목록에서 그 자리에서 시작하는 칸을 찾는다. 합친 칸 안쪽이면 그 칸을 덮는 칸.
    pub fn cell_index(&self, t: &TableAt, r: u16, c: u16) -> Result<usize> {
        let Control::Table(tb) =
            &self.core.document().sections[t.section].paragraphs[t.para].controls[t.control]
        else {
            return Err("표가 아니다".into());
        };
        tb.cells
            .iter()
            .position(|x| x.row == r && x.col == c)
            .or_else(|| {
                tb.cells.iter().position(|x| {
                    (x.row..x.row + x.row_span).contains(&r)
                        && (x.col..x.col + x.col_span).contains(&c)
                })
            })
            .ok_or(format!("칸 없음: {r},{c}"))
    }
    /// 본문 누름틀 `field` 문단 바로 뒤에 새 표(CLI `insert-table --at-field` — 칸 정렬 가운데). widths = 열 비율(합 100)
    pub fn insert_table_at_field(
        &mut self,
        field: &str,
        rows: u16,
        cols: u16,
        widths_pct: &[f64],
    ) -> Result<TableAt> {
        use rhwp::document_core::{TableColumnWidths, TableCreationOptions};
        let fs: Vec<Field> = self
            .fields()
            .into_iter()
            .filter(|f| f.name == field)
            .collect();
        if fs.len() != 1 || !fs[0].location.cell_path().is_empty() {
            return Err(format!("본문 누름틀이 하나가 아니다: {field}"));
        }
        let (s, p) = (fs[0].location.section_index, fs[0].location.para_index + 1);
        self.core.insert_paragraph_native(s, p).map_err(e)?;
        let opts = TableCreationOptions {
            column_widths: Some(TableColumnWidths::Percent(widths_pct.to_vec())),
            column_alignments: Some(vec![rhwp::model::style::Alignment::Center; cols as usize]),
            ..Default::default()
        };
        let r: Value = serde_json::from_str(
            &self
                .core
                .create_table_with_options_native(s, p, 0, rows, cols, &opts)
                .map_err(e)?,
        )
        .map_err(e)?;
        let (Some(tp), Some(ci)) = (r["paraIdx"].as_u64(), r["controlIdx"].as_u64()) else {
            return Err("새 표 좌표가 없다".into());
        };
        Ok(TableAt {
            section: s,
            para: tp as usize,
            control: ci as usize,
            rows,
            cols,
        })
    }
    /// 칸 첫 문단 글자 [a, b) 에 글자 모양(rhwp_table.mjs `char` 의 start · end)
    pub fn cell_char_range(
        &mut self,
        t: &TableAt,
        r: u16,
        c: u16,
        props: Value,
        a: usize,
        b: usize,
    ) -> Result<()> {
        let ci = self.cell_index(t, r, c)?;
        if b > a {
            self.core
                .apply_char_format_in_cell_native(
                    t.section,
                    t.para,
                    t.control,
                    ci,
                    0,
                    a,
                    b,
                    &props.to_string(),
                )
                .map_err(e)?;
        }
        Ok(())
    }
    /// 칸 속성(높이 등 — set-cell-props JSON)
    pub fn cell_props(&mut self, t: &TableAt, r: u16, c: u16, props: Value) -> Result<()> {
        let ci = self.cell_index(t, r, c)?;
        self.core
            .set_cell_properties_native(t.section, t.para, t.control, ci, &props.to_string())
            .map_err(e)?;
        Ok(())
    }
    // ── 서식 표 모양 고치기(긴급상황보고 — 서식에 그려 둔 표의 열 · 줄 수를 맞춘다) ──

    /// 맨 왼쪽 위 칸 글자로 표를 찾는다(rhwp_report._문서.표찾기)
    pub fn find_table(&self, head: &str) -> Option<TableAt> {
        self.tables()
            .into_iter()
            .find(|t| self.cell_text(t, 0, 0) == head)
    }
    fn table_ref(&self, t: &TableAt) -> Result<&rhwp::model::table::Table> {
        match &self.core.document().sections[t.section].paragraphs[t.para].controls[t.control] {
            Control::Table(tb) => Ok(tb),
            _ => Err("표가 아니다".into()),
        }
    }
    /// 표 전체 폭(HWPUNIT) = 합친 칸 없이 열 수가 다 차는 줄의 칸 폭 합(표폭)
    pub fn table_width(&self, t: &TableAt) -> Result<u32> {
        let tb = self.table_ref(t)?;
        let mut rows: std::collections::BTreeMap<u16, Vec<u32>> = Default::default();
        for c in &tb.cells {
            if c.row_span == 1 && c.col_span == 1 {
                rows.entry(c.row).or_default().push(c.width);
            }
        }
        rows.values()
            .find(|w| w.len() == tb.col_count as usize)
            .map(|w| w.iter().sum())
            .ok_or_else(|| "폭을 잴 줄이 없다".into())
    }
    pub fn delete_col(&mut self, t: &TableAt, c: u16) -> Result<()> {
        self.core
            .delete_table_column_native(t.section, t.para, t.control, c)
            .map_err(e)?;
        Ok(())
    }
    pub fn insert_col(&mut self, t: &TableAt, c: u16, right: bool) -> Result<()> {
        self.core
            .insert_table_column_native(t.section, t.para, t.control, c, right)
            .map_err(e)?;
        Ok(())
    }
    pub fn set_col_widths(&mut self, t: &TableAt, w: Vec<u32>) -> Result<()> {
        self.core
            .set_table_column_widths_native(t.section, t.para, t.control, w)
            .map_err(e)?;
        Ok(())
    }
    /// 줄 [start, end) 를 n 번 복제해 before 앞에(모양이 그대로 — rhwp_report._줄늘리기)
    pub fn repeat_rows(
        &mut self,
        t: &TableAt,
        start: u16,
        end: u16,
        before: u16,
        n: usize,
    ) -> Result<()> {
        if n == 0 {
            return Ok(());
        }
        let r: rhwp::document_core::RepeatTableRowsRequest = serde_json::from_value(json!({
            "sectionIndex": t.section, "paragraphIndex": t.para, "controlIndex": t.control,
            "startRow": start, "endRow": end, "insertBefore": before, "bindings": [], "records": vec![json!({}); n]
        }))
        .map_err(e)?;
        self.core.repeat_and_fill_table_rows_native(&r).map_err(e)?;
        Ok(())
    }
    /// 표 행 하나 지우기(합친 칸은 rhwp 가 줄인다)
    pub fn delete_row(&mut self, t: &TableAt, r: u16) -> Result<()> {
        self.core
            .delete_table_row_native(t.section, t.para, t.control, r)
            .map_err(e)?;
        Ok(())
    }

    /// 칸(r, c) 문단마다 글자 모양 번호들(차례대로) — 견본 행의 글꼴을 그대로 쓰려고
    pub fn cell_shapes(&self, t: &TableAt, r: u16, c: u16) -> Result<Vec<Vec<u32>>> {
        let ci = self.cell_index(t, r, c)?;
        Ok(self.table_ref(t)?.cells[ci]
            .paragraphs
            .iter()
            .map(|p| p.char_shapes.iter().map(|x| x.char_shape_id).collect())
            .collect())
    }

    /// 한 줄 표의 `c` 칸을 글 폭(rhwp 가 그린 커서 x 로 잰 것) + 칸 안 여백 + `slack` 으로 줄이고, 줄인 만큼 `to` 칸에 더한다.
    /// 합계 줄 '󰊱 상황처리현황 684건' 뒤 빈 곳(사용자 2026-12-15). 넓히지는 않는다
    pub fn shrink_col_to_text(&mut self, t: &TableAt, c: u16, to: u16, slack: u32) -> Result<()> {
        let ci = self.cell_index(t, 0, c)?;
        let tb = self.table_ref(t)?;
        let cell = &tb.cells[ci];
        let len = cell
            .paragraphs
            .first()
            .map_or(0, |p| p.text.chars().count());
        let pad = cell.padding.left as u32 + cell.padding.right as u32;
        let mut w: Vec<u32> = (0..t.cols)
            .map(|k| {
                tb.cells
                    .iter()
                    .find(|x| x.row == 0 && x.col == k)
                    .map_or(0, |x| x.width)
            })
            .collect();
        let x = |off: usize| -> Option<f64> {
            let j: Value = serde_json::from_str(
                &self
                    .core
                    .get_cursor_rect_in_cell_native(t.section, t.para, t.control, ci, 0, off)
                    .ok()?,
            )
            .ok()?;
            j["x"].as_f64()
        };
        let (Some(x0), Some(x1)) = (x(0), x(len)) else {
            return Ok(());
        };
        let need = ((x1 - x0).max(0.0) * 75.0).ceil() as u32 + pad + slack; // 96dpi 1px = 75 HWPUNIT
        let (ci_, ti) = (c as usize, to as usize);
        if need >= w[ci_] || ti >= w.len() {
            return Ok(());
        }
        let give = w[ci_] - need;
        w[ci_] = need;
        w[ti] += give;
        self.set_col_widths(t, w)
    }

    /// 한 줄 표의 `from` 칸부터 끝까지 글을 `from` 칸 하나로 잇고(빈칸 하나로) 뒤 칸들은 지운다. 표 폭 · 앞 칸 폭은 그대로, 남는 폭은 `from` 칸에.
    /// 칸마다 폭이 정해진 합계 줄 '(화재 2, 구조 75, …)' 의 간격이 숫자 자릿수에 따라 들쭉날쭉하던 것(사용자 2026-12-15)
    pub fn join_cols(&mut self, t: &TableAt, from: u16) -> Result<TableAt> {
        let total = self.table_width(t)?;
        let tb = self.table_ref(t)?;
        let head: u32 = tb
            .cells
            .iter()
            .filter(|c| c.row == 0 && c.col < from)
            .map(|c| c.width)
            .sum();
        let keep: Vec<u32> = (0..from)
            .map(|c| {
                tb.cells
                    .iter()
                    .find(|x| x.row == 0 && x.col == c)
                    .map_or(0, |x| x.width)
            })
            .collect();
        let text = (from..t.cols)
            .map(|c| self.cell_text(t, 0, c).trim().to_string())
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        // 칸을 먼저 지우고 폭을 넓힌 뒤에 글을 넣는다 — 좁은 칸에 긴 글을 먼저 넣으면 여러 줄로 접혀 줄 높이가 커진 채 남아
        // 합계 줄 위아래가 크게 벌어졌다(사용자 2026-12-17 "왜일케 많이 띄워짐")
        for c in (from + 1..t.cols).rev() {
            self.delete_col(t, c)?;
        }
        let t2 = TableAt {
            cols: from + 1,
            ..*t
        };
        let mut w = keep;
        w.push(total.saturating_sub(head));
        self.set_col_widths(&t2, w)?;
        self.set_cell_text(&t2, 0, from, &text)?;
        Ok(t2)
    }

    /// 구역 수
    pub fn section_count(&self) -> usize {
        self.core.document().sections.len()
    }

    /// 표 안 표를 품은 칸 문단을 안쪽부터 다시 짠다 — 안쪽 표가 글로 커져도 바깥 칸 · 뒤 문단 자리가 저장 값 그대로라 겹치던 것(미리보기).
    /// 글은 그대로(빈칸 하나를 넣었다 지운다). 다시 짠 문단 수를 돌려준다
    pub fn reflow_nested(&mut self) -> Result<usize> {
        type Path = Vec<(usize, usize, usize)>;
        /// 문단 cp(자리 path) 안 표의 칸 문단 중 표를 품은 것 — 깊은 것부터
        /// 문단 cp(자리 path) 안 표 칸 · 글상자의 문단 중 표를 품은 것 — 깊은 것부터
        fn collect(cp: &rhwp::model::paragraph::Paragraph, path: &Path, out: &mut Vec<Path>) {
            let has = |q: &rhwp::model::paragraph::Paragraph| {
                q.controls.iter().any(|x| matches!(x, Control::Table(_)))
            };
            for (ci, c) in cp.controls.iter().enumerate() {
                // (칸 번호, 그 칸 문단들) — 표는 칸마다, 글상자는 칸 0
                let boxes: Vec<(usize, &[rhwp::model::paragraph::Paragraph])> = match c {
                    Control::Table(t) => t
                        .cells
                        .iter()
                        .enumerate()
                        .map(|(k, cell)| (k, cell.paragraphs.as_slice()))
                        .collect(),
                    Control::Shape(sh) => sh
                        .drawing()
                        .and_then(|d| d.text_box.as_ref())
                        .map(|tb| vec![(0, tb.paragraphs.as_slice())])
                        .unwrap_or_default(),
                    _ => vec![],
                };
                for (k, ps) in boxes {
                    for (jj, q) in ps.iter().enumerate() {
                        let mut p2 = path.clone();
                        p2.push((ci, k, jj));
                        collect(q, &p2, out);
                        if has(q) {
                            out.push(p2);
                        }
                    }
                }
            }
        }
        let mut todo: Vec<(usize, usize, Path)> = vec![];
        for (si, sec) in self.core.document().sections.iter().enumerate() {
            for (pi, para) in sec.paragraphs.iter().enumerate() {
                let mut out = vec![];
                collect(para, &vec![], &mut out);
                todo.extend(out.into_iter().map(|path| (si, pi, path)));
            }
        }
        let n = todo.len();
        for (si, pi, path) in todo {
            self.core
                .insert_text_in_cell_by_path(si, pi, &path, 0, " ")
                .map_err(e)?;
            self.core
                .delete_text_in_cell_by_path(si, pi, &path, 0, 1)
                .map_err(e)?;
        }
        Ok(n)
    }

    /// 본문 글상자를 안 글 높이에 맞춰 늘린다(줄이지는 않는다) — 한글은 열 때 글상자를 글에 맞춰 키우지만 rhwp 는 저장 크기 그대로 그려
    /// 넘친 글이 아래 본문 위로 겹쳤다(미리보기, 사용자 2026-12-14). [`Doc::reflow_nested`] 다음에. 늘린 글상자 수를 돌려준다
    pub fn fit_text_boxes(&mut self) -> Result<usize> {
        let mut todo: Vec<(usize, usize, usize, u32)> = vec![];
        for (si, sec) in self.core.document().sections.iter().enumerate() {
            for (pi, para) in sec.paragraphs.iter().enumerate() {
                for (ci, c) in para.controls.iter().enumerate() {
                    let Control::Shape(sh) = c else { continue };
                    let Some(tb) = sh.drawing().and_then(|d| d.text_box.as_ref()) else {
                        continue;
                    };
                    let segs = tb.paragraphs.iter().flat_map(|q| q.line_segs.iter());
                    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
                    for l in segs {
                        lo = lo.min(l.vertical_pos as i64);
                        hi = hi.max(l.vertical_pos as i64 + l.line_height as i64);
                    }
                    if lo > hi {
                        continue;
                    }
                    let need = (hi - lo) + tb.margin_top as i64 + tb.margin_bottom as i64;
                    let now = sh.common().height as i64;
                    if need > now {
                        todo.push((si, pi, ci, need as u32));
                    }
                }
            }
        }
        let n = todo.len();
        for (si, pi, ci, h) in todo {
            self.core
                .set_shape_properties_native(si, pi, ci, &format!("{{\"height\":{h}}}"))
                .map_err(e)?;
        }
        Ok(n)
    }

    /// 용지 높이를 `times` 배로(미리보기 — A4 에 안 맞아도 쪽을 넘기지 않고 길게). 쪽 나누기가 있는 곳은 그대로 나뉜다
    pub fn tall_pages(&mut self, times: u32) -> Result<()> {
        for i in 0..self.section_count() {
            let j: Value = serde_json::from_str(&self.core.get_page_def_native(i).map_err(e)?)
                .map_err(|x| format!("용지 설정: {x}"))?;
            let h = j["height"].as_u64().unwrap_or(84188) as u32;
            self.core
                .set_page_def_native(
                    i,
                    &format!("{{\"height\":{}}}", h.saturating_mul(times.max(1))),
                )
                .map_err(e)?;
        }
        Ok(())
    }

    /// 칸(r, c) 문단 수
    pub fn cell_para_count(&self, t: &TableAt, r: u16, c: u16) -> Result<usize> {
        let ci = self.cell_index(t, r, c)?;
        Ok(self.table_ref(t)?.cells[ci].paragraphs.len())
    }

    /// 칸(r, c) 의 i 번째 문단 글을 통째로 조각들(글, 글자 모양 번호)로 바꾼다 — 글자 모양은 서식에 있는 번호 그대로(글꼴이 어긋나지 않게).
    /// 글 안 '\n' 은 줄 바꿈
    pub fn set_cell_para(
        &mut self,
        t: &TableAt,
        r: u16,
        c: u16,
        i: usize,
        runs: &[(String, u32)],
    ) -> Result<()> {
        let ci = self.cell_index(t, r, c)?;
        let len = self.table_ref(t)?.cells[ci]
            .paragraphs
            .get(i)
            .ok_or(format!("칸 {r},{c} 에 {i} 번째 문단이 없다"))?
            .text
            .chars()
            .count();
        let path = [(t.control, ci, i)];
        let (s, p) = (t.section, t.para);
        if len > 0 {
            self.core
                .delete_text_in_cell_by_path(s, p, &path, 0, len)
                .map_err(e)?;
        }
        let text: String = runs.iter().map(|(x, _)| x.as_str()).collect();
        if text.is_empty() {
            return Ok(());
        }
        self.core
            .insert_text_in_cell_by_path(s, p, &path, 0, &text)
            .map_err(e)?;
        // 넣은 뒤 문단 글 길이(줄 바꿈이 한 글자로 들어가는지 rhwp 에 맡긴다)
        let total = self.table_ref(t)?.cells[ci].paragraphs[i]
            .text
            .chars()
            .count();
        let mut at = 0;
        let mut js = vec![];
        for (x, id) in runs {
            let n = x.chars().count();
            if n == 0 {
                continue;
            }
            let end = (at + n).min(total);
            if end > at {
                js.push(json!({"startOffset": at, "endOffset": end, "charShapeId": id}));
            }
            at = end;
        }
        if at < total
            && let Some(last) = js.last_mut()
        {
            last["endOffset"] = json!(total);
        }
        if !js.is_empty() {
            self.core
                .set_char_shape_runs_in_cell_by_path_native(
                    s,
                    p,
                    &path,
                    0,
                    total,
                    &Value::Array(js).to_string(),
                )
                .map_err(e)?;
        }
        Ok(())
    }

    /// 칸(r, c) 문단 i 를 앞 문단에 붙인다(합친 칸에 남은 빈 문단 걷기)
    pub fn join_cell_para(&mut self, t: &TableAt, r: u16, c: u16, i: usize) -> Result<()> {
        let ci = self.cell_index(t, r, c)?;
        self.core
            .merge_paragraph_in_cell_by_path(t.section, t.para, &[(t.control, ci, i)])
            .map_err(e)?;
        Ok(())
    }

    pub fn delete_table(&mut self, t: &TableAt) -> Result<()> {
        self.core
            .delete_table_control_native(t.section, t.para, t.control)
            .map_err(e)?;
        Ok(())
    }

    /// 칸 바탕색(rhwp_table.mjs `fill`)
    pub fn cell_fill(&mut self, t: &TableAt, r: u16, c: u16, rgb: &str) -> Result<()> {
        let j = json!({"fillType": "solid", "fillColor": rgb}).to_string();
        self.core
            .set_cell_properties_native(t.section, t.para, t.control, self.cell_index(t, r, c)?, &j)
            .map_err(e)?;
        Ok(())
    }
    /// 칸 첫 문단 글자 전부에 글자 모양(rhwp_table.mjs `char`). font = 글꼴 이름
    pub fn cell_char(
        &mut self,
        t: &TableAt,
        r: u16,
        c: u16,
        mut props: Value,
        font: Option<&str>,
    ) -> Result<()> {
        if let Some(f) = font {
            props["fontId"] = json!(self.core.find_or_create_font_id_native(f));
        }
        let ci = self.cell_index(t, r, c)?;
        let len = self
            .core
            .get_cell_paragraph_length_native(t.section, t.para, t.control, ci, 0)
            .map_err(e)?;
        if len > 0 {
            self.core
                .apply_char_format_in_cell_native(
                    t.section,
                    t.para,
                    t.control,
                    ci,
                    0,
                    0,
                    len,
                    &props.to_string(),
                )
                .map_err(e)?;
        }
        Ok(())
    }
    /// 칸 i 번째 문단의 [start, end) 글자에만 글자 모양(색 등)
    #[allow(clippy::too_many_arguments)]
    pub fn cell_char_at(
        &mut self,
        t: &TableAt,
        r: u16,
        c: u16,
        i: usize,
        start: usize,
        end: usize,
        props: Value,
    ) -> Result<()> {
        let ci = self.cell_index(t, r, c)?;
        self.core
            .apply_char_format_in_cell_native(
                t.section,
                t.para,
                t.control,
                ci,
                i,
                start,
                end,
                &props.to_string(),
            )
            .map_err(e)?;
        Ok(())
    }
    /// 칸(r, c) 글 전부의 색 — 글꼴 · 굵기 · 크기는 그대로(문단마다)
    pub fn cell_text_color(&mut self, t: &TableAt, r: u16, c: u16, rgb: &str) -> Result<()> {
        let ci = self.cell_index(t, r, c)?;
        let lens: Vec<usize> = self.table_ref(t)?.cells[ci]
            .paragraphs
            .iter()
            .map(|p| p.text.chars().count())
            .collect();
        for (i, n) in lens.into_iter().enumerate().filter(|(_, n)| *n > 0) {
            self.cell_char_at(t, r, c, i, 0, n, json!({"textColor": rgb}))?;
        }
        Ok(())
    }
    /// 칸 첫 문단 모양(정렬 등 — rhwp_table.mjs `para`)
    pub fn cell_para(&mut self, t: &TableAt, r: u16, c: u16, props: Value) -> Result<()> {
        self.core
            .apply_para_format_in_cell_native(
                t.section,
                t.para,
                t.control,
                self.cell_index(t, r, c)?,
                0,
                &props.to_string(),
            )
            .map_err(e)?;
        Ok(())
    }
    pub fn merge(&mut self, t: &TableAt, r0: u16, c0: u16, r1: u16, c1: u16) -> Result<()> {
        self.core
            .merge_table_cells_native(t.section, t.para, t.control, r0, c0, r1, c1)
            .map_err(e)?;
        Ok(())
    }
    /// 칸 글자 바꾸기(첫 문단 글자를 지우고 새로)
    pub fn set_cell_text(&mut self, t: &TableAt, r: u16, c: u16, text: &str) -> Result<()> {
        let ci = self.cell_index(t, r, c)?;
        let path = [(t.control, ci, 0usize)];
        let len = self
            .core
            .get_cell_paragraph_length_native(t.section, t.para, t.control, ci, 0)
            .map_err(e)?;
        if len > 0 {
            self.core
                .delete_text_in_cell_by_path(t.section, t.para, &path, 0, len)
                .map_err(e)?;
        }
        self.core
            .insert_text_in_cell_by_path(t.section, t.para, &path, 0, text)
            .map_err(e)?;
        Ok(())
    }
    /// 칸 글자(모든 문단, 줄바꿈으로 잇는다) — 골든 비교용
    pub fn cell_text(&self, t: &TableAt, r: u16, c: u16) -> String {
        let sec = &self.core.document().sections[t.section];
        let Control::Table(tb) = &sec.paragraphs[t.para].controls[t.control] else {
            return String::new();
        };
        tb.cells
            .iter()
            .find(|x| x.row == r && x.col == c)
            .map(|x| {
                x.paragraphs
                    .iter()
                    .map(|p| p.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    }
}

impl Doc {
    /// 표 안 표(몇 겹이든)를 모두 — 차례는 본문 차례
    pub fn inner_tables(&self) -> Vec<InnerTable> {
        fn walk(
            t: &rhwp::model::table::Table,
            si: usize,
            pi: usize,
            steps: Vec<(usize, usize, usize)>,
            out: &mut Vec<InnerTable>,
        ) {
            for (k, cell) in t.cells.iter().enumerate() {
                for (cp, p) in cell.paragraphs.iter().enumerate() {
                    for (ic, c) in p.controls.iter().enumerate() {
                        if let Control::Table(it) = c {
                            let mut st = steps.clone();
                            if let Some(last) = st.last_mut() {
                                last.1 = k;
                                last.2 = cp;
                            }
                            out.push(InnerTable {
                                section: si,
                                para: pi,
                                steps: st.clone(),
                                control: ic,
                                rows: it.row_count,
                                cols: it.col_count,
                            });
                            st.push((ic, 0, 0));
                            walk(it, si, pi, st, out);
                        }
                    }
                }
            }
        }
        let mut out = vec![];
        for (si, sec) in self.core.document().sections.iter().enumerate() {
            for (pi, para) in sec.paragraphs.iter().enumerate() {
                for (ci, ctl) in para.controls.iter().enumerate() {
                    match ctl {
                        Control::Table(t) => walk(t, si, pi, vec![(ci, 0, 0)], &mut out),
                        // 글상자 안 표(일일상황보고 둥근 상자) — rhwp 경로는 첫 단계만 글상자를 받는다
                        Control::Shape(sh) => {
                            let Some(tb) = sh
                                .textbox_shape_at(0)
                                .and_then(|x| x.drawing())
                                .and_then(|d| d.text_box.as_ref())
                            else {
                                continue;
                            };
                            for (cp, p) in tb.paragraphs.iter().enumerate() {
                                for (ic, c) in p.controls.iter().enumerate() {
                                    if let Control::Table(it) = c {
                                        out.push(InnerTable {
                                            section: si,
                                            para: pi,
                                            steps: vec![(ci, 0, cp)],
                                            control: ic,
                                            rows: it.row_count,
                                            cols: it.col_count,
                                        });
                                        walk(it, si, pi, vec![(ci, 0, cp), (ic, 0, 0)], &mut out);
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        out
    }
    fn inner_ref(&self, it: &InnerTable) -> Option<&rhwp::model::table::Table> {
        let para = self
            .core
            .document()
            .sections
            .get(it.section)?
            .paragraphs
            .get(it.para)?;
        let mut ctls = &para.controls;
        for (i, &(ci, k, cp)) in it.steps.iter().enumerate() {
            let ps = match ctls.get(ci)? {
                Control::Table(t) => &t.cells.get(k)?.paragraphs,
                Control::Shape(sh) if i == 0 => {
                    &sh.textbox_shape_at(k)?
                        .drawing()?
                        .text_box
                        .as_ref()?
                        .paragraphs
                }
                _ => return None,
            };
            ctls = &ps.get(cp)?.controls;
        }
        match ctls.get(it.control)? {
            Control::Table(x) => Some(x),
            _ => None,
        }
    }
    /// 다시 잰 줄 · 열 수(줄을 넣고 뺀 뒤)
    pub fn inner_refresh(&self, it: &InnerTable) -> InnerTable {
        let mut n = it.clone();
        if let Some(t) = self.inner_ref(it) {
            n.rows = t.row_count;
            n.cols = t.col_count;
        }
        n
    }
    fn inner_cell(&self, it: &InnerTable, r: u16, c: u16) -> Option<(usize, String)> {
        let t = self.inner_ref(it)?;
        t.cells
            .iter()
            .enumerate()
            .find(|(_, x)| x.row == r && x.col == c)
            .map(|(i, x)| {
                (
                    i,
                    x.paragraphs
                        .iter()
                        .map(|p| p.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            })
    }
    pub fn inner_cell_text(&self, it: &InnerTable, r: u16, c: u16) -> String {
        self.inner_cell(it, r, c).map(|x| x.1).unwrap_or_default()
    }
    pub fn inner_delete_row(&mut self, it: &InnerTable, r: u16) -> Result<()> {
        self.core
            .delete_table_row_by_path_native(it.section, it.para, &it.path(), r)
            .map_err(e)?;
        Ok(())
    }
    /// 줄 r 아래(below) 또는 위에 같은 모양 빈 줄
    pub fn inner_insert_row(&mut self, it: &InnerTable, r: u16, below: bool) -> Result<()> {
        self.core
            .insert_table_row_by_path_native(it.section, it.para, &it.path(), r, below)
            .map_err(e)?;
        Ok(())
    }
    /// 칸 첫 문단 글을 바꾼다(글자 모양은 그 자리 것)
    pub fn inner_set_cell_text(
        &mut self,
        it: &InnerTable,
        r: u16,
        c: u16,
        text: &str,
    ) -> Result<()> {
        let (ci, _) = self.inner_cell(it, r, c).ok_or("칸이 없다")?;
        let mut path = it.steps.clone();
        path.push((it.control, ci, 0));
        let len = self
            .inner_ref(it)
            .and_then(|t| t.cells.get(ci))
            .and_then(|x| x.paragraphs.first())
            .map_or(0, |p| p.text.chars().count());
        if len > 0 {
            self.core
                .delete_text_in_cell_by_path(it.section, it.para, &path, 0, len)
                .map_err(e)?;
        }
        if !text.is_empty() {
            self.core
                .insert_text_in_cell_by_path(it.section, it.para, &path, 0, text)
                .map_err(e)?;
        }
        Ok(())
    }

    /// 칸 첫 문단 글자 모양(색 · 크기) — 주지 않은 것은 그대로
    pub fn inner_cell_char(&mut self, it: &InnerTable, r: u16, c: u16, props: Value) -> Result<()> {
        let (ci, text) = self.inner_cell(it, r, c).ok_or("칸이 없다")?;
        let len = text.split('\n').next().unwrap_or("").chars().count();
        let mut path = it.steps.clone();
        path.push((it.control, ci, 0));
        if len > 0 {
            self.core
                .apply_char_format_in_cell_by_path(
                    it.section,
                    it.para,
                    &path,
                    0,
                    len,
                    &props.to_string(),
                )
                .map_err(e)?;
        }
        Ok(())
    }

    /// 쪽 수 · 쪽 하나를 SVG 로(눈으로 보는 시험용)
    pub fn page_count(&self) -> u32 {
        self.core.page_count()
    }
    pub fn page_svg(&self, page: u32) -> Result<String> {
        self.core.render_page_svg_native(page).map_err(e)
    }

    /// 본문 최상위 문단 글 — 문단 하나에 한 줄(구역 차례대로). 표 · 글상자 안 글은 넣지 않는다(행안부 일일상황 읽기 — reports::mois)
    /// 모든 문단 글 — 본문 차례대로, 표 칸 · 글상자 안까지(문단 글 다음에 그 문단의 표 · 글상자)
    /// 문서의 타원 도형 수 — 표 · 글상자 안까지(꼭지 동그라미 시험)
    pub fn ellipse_count(&self) -> usize {
        fn walk(ps: &[rhwp::model::paragraph::Paragraph]) -> usize {
            let mut n = 0;
            for p in ps {
                for c in &p.controls {
                    match c {
                        Control::Table(t) => {
                            n += t.cells.iter().map(|c| walk(&c.paragraphs)).sum::<usize>()
                        }
                        Control::Shape(s) => {
                            if matches!(**s, rhwp::model::shape::ShapeObject::Ellipse(_)) {
                                n += 1;
                            }
                            if let Some(tb) = s.drawing().and_then(|d| d.text_box.as_ref()) {
                                n += walk(&tb.paragraphs);
                            }
                        }
                        _ => {}
                    }
                }
            }
            n
        }
        self.core
            .document()
            .sections
            .iter()
            .map(|s| walk(&s.paragraphs))
            .sum()
    }

    /// 문서의 덧말 — (본말, 덧말, 아래인가). 표 · 글상자 안까지
    pub fn rubies(&self) -> Vec<(String, String, bool)> {
        fn walk(ps: &[rhwp::model::paragraph::Paragraph], out: &mut Vec<(String, String, bool)>) {
            for p in ps {
                for c in &p.controls {
                    match c {
                        Control::Ruby(r) => {
                            out.push((r.main_text.clone(), r.ruby_text.clone(), r.pos_type == 1))
                        }
                        Control::Table(t) => t.cells.iter().for_each(|c| walk(&c.paragraphs, out)),
                        Control::Shape(s) => {
                            if let Some(tb) = s.drawing().and_then(|d| d.text_box.as_ref()) {
                                walk(&tb.paragraphs, out)
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        let mut out = vec![];
        for s in &self.core.document().sections {
            walk(&s.paragraphs, &mut out);
        }
        out
    }

    pub fn all_lines(&self) -> Vec<String> {
        self.lines_with(false)
    }

    /// [`Doc::all_lines`] 인데 덧말(루비)을 `⟦기준글⟧⟨덧말⟩` 로 붙인다 — 소방 일일상황 『』 위 '통영대전고속도로 통영방향' 같은 것(사용자 2026-12-16)
    pub fn all_lines_ruby(&self) -> Vec<String> {
        self.lines_with(true)
    }

    fn lines_with(&self, ruby: bool) -> Vec<String> {
        fn walk(ps: &[rhwp::model::paragraph::Paragraph], out: &mut Vec<String>, ruby: bool) {
            for p in ps {
                out.push(para_text(p, ruby));
                for c in &p.controls {
                    match c {
                        Control::Table(t) => {
                            t.cells.iter().for_each(|c| walk(&c.paragraphs, out, ruby))
                        }
                        Control::Shape(s) => {
                            if let Some(tb) = s.drawing().and_then(|d| d.text_box.as_ref()) {
                                walk(&tb.paragraphs, out, ruby)
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        let mut out = vec![];
        for s in &self.core.document().sections {
            walk(&s.paragraphs, &mut out, ruby);
        }
        out
    }

    pub fn body_lines(&self) -> Vec<String> {
        let doc = self.core.document();
        doc.sections
            .iter()
            .flat_map(|s| s.paragraphs.iter().map(|p| p.text.clone()))
            .collect()
    }

    /// 본문 문단마다 (글, 그 문단에 든 표들의 글 줄) — 표 글 줄은 칸 차례 · 칸 안 문단 차례로(빈 줄 뺌).
    /// 행안부 문서의 '< 제목 >' 뒤 상자(1칸 표)를 읽으려고(사용자 2026-12-15)
    pub fn body_items(&self) -> Vec<(String, Vec<Vec<String>>)> {
        let doc = self.core.document();
        doc.sections
            .iter()
            .flat_map(|s| s.paragraphs.iter())
            .map(|p| {
                let tables = p
                    .controls
                    .iter()
                    .filter_map(|c| match c {
                        Control::Table(t) => Some(
                            t.cells
                                .iter()
                                .flat_map(|cell| cell.paragraphs.iter())
                                .map(|q| q.text.trim_end().to_string())
                                .filter(|x| !x.trim().is_empty())
                                .collect::<Vec<_>>(),
                        ),
                        _ => None,
                    })
                    .collect();
                (p.text.clone(), tables)
            })
            .collect()
    }

    /// 본문 문단 몇 개(본문 전체를 이은 차례 — [`Doc::body_items`] 와 같은 번호)만 떼어 낸 조각 문서 — 글자 모양 · 테두리 · 글꼴 표는 통째로 들고 간다.
    /// 다른 문서에 [`Doc::paste_frags_at_marks`] 로 원본 그대로 붙인다(행안부 상자, 사용자 2026-12-15 "그대로 복붙이 이쁘다")
    pub fn fragment(&self, flat: &[usize]) -> Frag {
        let doc = self.core.document();
        let mut at: Vec<(usize, usize)> = vec![];
        let mut n = 0;
        for (s, sec) in doc.sections.iter().enumerate() {
            for p in 0..sec.paragraphs.len() {
                if flat.contains(&n) {
                    at.push((s, p));
                }
                n += 1;
            }
        }
        let Some(&(s0, _)) = at.first() else {
            return Frag(None);
        };
        let mut d = doc.clone();
        let sec = d.sections.swap_remove(s0);
        let paras = at
            .iter()
            .filter(|(s, _)| *s == s0)
            .filter_map(|(_, p)| sec.paragraphs.get(*p).cloned())
            .collect();
        d.sections = vec![rhwp::model::document::Section {
            paragraphs: paras,
            raw_stream: None,
            ..sec
        }];
        Frag(Some(std::sync::Arc::new(d)))
    }

    /// 글이 `mark` + 번호 하나뿐인 본문 문단 자리에 `frags[번호]` 조각을 원본 그대로 붙인다(조각이 없는 번호는 남겨 둔다). 붙인 수
    pub fn paste_frags_at_marks(&mut self, mark: char, frags: &[Frag]) -> Result<usize> {
        let mut ps = self.marked_paras(mark);
        ps.reverse();
        let mut n = 0;
        for (s, p, text) in ps {
            let Some(doc) = text[mark.len_utf8()..]
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|i| frags.get(i))
                .and_then(|f| f.0.clone())
            else {
                continue;
            };
            self.core
                .delete_text_native(s, p, 0, text.chars().count())
                .map_err(e)?;
            self.core
                .paste_foreign_document_native(s, p, 0, (*doc).clone())
                .map_err(e)?;
            n += 1;
        }
        Ok(n)
    }

    /// 본문에서 글이 `mark` 로 시작하는 문단 — (구역, 문단, 글)
    fn marked_paras(&self, mark: char) -> Vec<(usize, usize, String)> {
        let mut v = vec![];
        for (s, sec) in self.core.document().sections.iter().enumerate() {
            for (p, par) in sec.paragraphs.iter().enumerate() {
                if par.text.starts_with(mark) {
                    v.push((s, p, par.text.clone()));
                }
            }
        }
        v
    }

    /// `mark` 로 시작하는 본문 문단 — 표시 글자를 지우고 가운데 정렬(상자 제목 '< … >' 줄)
    pub fn center_marks(&mut self, mark: char) -> Result<usize> {
        let ps = self.marked_paras(mark);
        for (s, p, _) in &ps {
            self.core.delete_text_native(*s, *p, 0, 1).map_err(e)?;
            self.core
                .apply_para_format_native(
                    *s,
                    *p,
                    &json!({"alignment": "center", "indent": 0}).to_string(),
                )
                .map_err(e)?;
        }
        Ok(ps.len())
    }

    /// 글이 `mark` + 번호 하나뿐인 본문 문단을 1칸 표(상자)로 — 칸 안은 `boxes[번호]` 줄들(줄마다 문단, 글꼴 · 크기).
    /// 뒤 문단부터(앞 문단 번호가 밀리지 않게). 넣은 상자 수
    pub fn boxes_at_marks(
        &mut self,
        mark: char,
        boxes: &[Vec<String>],
        font: &str,
        pt: f64,
    ) -> Result<usize> {
        use rhwp::document_core::{TableColumnWidths, TableCreationOptions};
        let mut ps = self.marked_paras(mark);
        ps.reverse();
        let mut n = 0;
        let font_id = self.core.find_or_create_font_id_native(font);
        for (s, p, text) in ps {
            let Some(lines) = text[mark.len_utf8()..]
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|i| boxes.get(i))
            else {
                continue;
            };
            self.core
                .delete_text_native(s, p, 0, text.chars().count())
                .map_err(e)?;
            self.core
                .apply_para_format_native(
                    s,
                    p,
                    &json!({"alignment": "center", "indent": 0, "marginLeft": 0}).to_string(),
                )
                .map_err(e)?;
            let opts = TableCreationOptions {
                column_widths: Some(TableColumnWidths::Percent(vec![100.0])),
                column_alignments: Some(vec![rhwp::model::style::Alignment::Left]),
                ..Default::default()
            };
            let r: Value = serde_json::from_str(
                &self
                    .core
                    .create_table_with_options_native(s, p, 0, 1, 1, &opts)
                    .map_err(e)?,
            )
            .map_err(e)?;
            let (Some(tp), Some(ci)) = (r["paraIdx"].as_u64(), r["controlIdx"].as_u64()) else {
                return Err("새 상자 표 좌표가 없다".into());
            };
            let (tp, ci) = (tp as usize, ci as usize);
            let props =
                json!({"fontId": font_id, "fontSize": (pt * 100.0).round() as i64}).to_string();
            for (i, l) in lines.iter().enumerate() {
                if i > 0 {
                    let prev = [(ci, 0usize, i - 1)];
                    let len = lines[i - 1].chars().count();
                    self.core
                        .split_paragraph_in_cell_by_path(s, tp, &prev, len, None)
                        .map_err(e)?;
                }
                let path = [(ci, 0usize, i)];
                self.core
                    .insert_text_in_cell_by_path(s, tp, &path, 0, l)
                    .map_err(e)?;
                let len = l.chars().count();
                if len > 0 {
                    self.core
                        .apply_char_format_in_cell_by_path(s, tp, &path, 0, len, &props)
                        .map_err(e)?;
                }
            }
            n += 1;
        }
        Ok(n)
    }

    /// 기준 자료(골든) — 누름틀 값(문서 차례, 같은 이름은 차례로) · 본문 최상위 표 글자 · 그림 수/크기(mm, 0.1 단위).
    /// 파이썬 판이 만든 hwp 와 Rust 판이 만든 hwp 를 이 꼴로 뽑아 견준다(docs/Rust 리빌드 계획.md 0단계).
    /// 그림은 바이트가 아니라 개수 · 크기만 — 그림 파일 자체의 비교는 4단계(그림)에서 눈으로.
    pub fn snapshot(&self) -> Value {
        let fields: Vec<Value> = self
            .fields()
            .into_iter()
            .filter(|f| !f.name.is_empty())
            .map(|f| json!([f.name, f.value]))
            .collect();
        let doc = self.core.document();
        let mut tables = vec![];
        for t in self.tables() {
            let Control::Table(tb) =
                &doc.sections[t.section].paragraphs[t.para].controls[t.control]
            else {
                continue;
            };
            let mut rows = vec![vec![String::new(); t.cols as usize]; t.rows as usize];
            for c in &tb.cells {
                if let Some(slot) = rows
                    .get_mut(c.row as usize)
                    .and_then(|r| r.get_mut(c.col as usize))
                {
                    *slot = c
                        .paragraphs
                        .iter()
                        .map(|p| p.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                }
            }
            tables.push(json!(rows));
        }
        let mut pics = vec![];
        fn walk(ps: &[rhwp::model::paragraph::Paragraph], out: &mut Vec<Value>) {
            for p in ps {
                for c in &p.controls {
                    match c {
                        Control::Picture(pic) => {
                            let r = |v: u32| ((v as f64) * 25.4 / 7200.0 * 10.0).round() / 10.0;
                            out.push(json!([r(pic.common.width), r(pic.common.height)]));
                        }
                        Control::Table(t) => t.cells.iter().for_each(|c| walk(&c.paragraphs, out)),
                        Control::Shape(s) => {
                            if let Some(tb) = s.drawing().and_then(|d| d.text_box.as_ref()) {
                                walk(&tb.paragraphs, out)
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        for s in &doc.sections {
            walk(&s.paragraphs, &mut pics);
        }
        json!({"fields": fields, "tables": tables, "pictures": pics})
    }
}

fn control_idx(r: &str) -> Result<usize> {
    let j: Value = serde_json::from_str(r).map_err(e)?;
    if j["ok"] != json!(true) {
        return Err(r.to_string());
    }
    j["controlIdx"]
        .as_u64()
        .map(|x| x as usize)
        .ok_or(r.to_string())
}

/// PNG 머리(IHDR)의 가로 · 세로 픽셀
pub fn png_size(b: &[u8]) -> Result<(u32, u32)> {
    if b.len() > 24 && &b[1..4] == b"PNG" {
        let rd = |o: usize| u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        return Ok((rd(16), rd(20)));
    }
    Err("PNG 가 아닙니다".into())
}

/// 문단 글 — 덧말(루비)의 기준 글은 rhwp 가 `text` 에 넣지 않고 컨트롤에 둔다(#1587). 제자리(글자 위치 틈 — 컨트롤 하나에 8)에
/// 기준 글을 끼우고, `ruby` 면 `⟦기준⟧⟨덧말⟩` 꼴로. 덧말이 없으면 `text` 그대로
pub fn para_text(p: &rhwp::model::paragraph::Paragraph, ruby: bool) -> String {
    let has = p.controls.iter().any(|c| matches!(c, Control::Ruby(_)));
    if !has || p.char_offsets.len() != p.text.chars().count() {
        return p.text.clone();
    }
    let put = |out: &mut String, c: Option<&Control>| {
        if let Some(Control::Ruby(r)) = c {
            if ruby && !r.ruby_text.trim().is_empty() {
                out.push('⟦');
                out.push_str(&r.main_text);
                out.push_str("⟧⟨");
                out.push_str(r.ruby_text.trim());
                out.push('⟩');
            } else {
                out.push_str(&r.main_text);
            }
        }
    };
    let (mut out, mut want, mut k) = (String::new(), 0u32, 0usize);
    for (ch, &off) in p.text.chars().zip(&p.char_offsets) {
        while off >= want + 8 {
            put(&mut out, p.controls.get(k));
            k += 1;
            want += 8;
        }
        out.push(ch);
        want = off + ch.len_utf16() as u32;
    }
    while k < p.controls.len() {
        put(&mut out, p.controls.get(k));
        k += 1;
    }
    out
}
