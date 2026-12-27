//! 보고서마다 '자료 → 서식' 한 벌(3단계). 서버판 `server/jobs._상황보고` · `_기상그림` 을 옮긴다.
//!
//! 차례(서버판과 같다 — 라이브러리판으로 그림 · 조각 글자를 먼저, 글자 칸은 맨 뒤):
//! 1. 날씨 칸 아이콘(+1w1 ~ +10w, 시군이 많은 갈래 · 같으면 더 궂은 갈래, 밤 칸은 맑음 · 구름많음 밤 그림) · 로고
//! 2. 날씨누리 특보 지도 두 장(기상상황보고 문단 3 의 글상자 0 · 1) — 받아 온 그림이 있을 때만
//! 3. 조각 글자 — 요일 색(토 파랑 · 일/공휴일 빨강) · [특보](윗첨자 · 굵게 · 예정 파랑) · 통보문 아래 그 날 예상 강수 줄(맑은 고딕 10pt)
//! 4. 나머지 칸 글자 — 그림 · 조각으로 넣은 칸은 다시 덮지 않는다

pub mod alert_img;
pub mod check;
pub mod climate;
pub mod defaults;
pub mod emergency;
pub mod fire;
pub mod kakao;
pub mod mois;
pub mod nature;
pub mod put;
pub mod quick;
pub mod respond;
pub mod slide;
pub mod table;
pub mod temp_table;
pub mod tide;
pub mod typhoon;
pub mod typhoon_brief;
pub mod web;

use jaenan_core::{Ctx, Full, Kind};
use jaenan_hwp::{Doc, Fit, Run};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// 보고서가 쓴 자료의 발표 · 기준 시각 하나 — 서버 응답 `basis` 의 `{name, at}`(jobs._기준).
/// 보고서 창 '자세히'가 띄운다(예: `동네예보 통보문` · `12.08. 17:00 발표`)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Basis {
    pub name: String,
    pub at: String,
}
impl Basis {
    pub fn new(name: impl Into<String>, at: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            at: at.into(),
        }
    }
}

// ── 서식 — 실린 것 · 내 서식(직접 고친 사본) ─────────────────────────────

/// 직접 고친 서식 사본 폴더(앱 폴더 안). 설치 묶음에 없는 파일이라 업데이트 때 넘겨받는다(app `update.rs` shipped.txt)
pub const MY_TPL_DIR: &str = "내 서식";

static MY_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// 내 서식 폴더를 앱 폴더 밖으로 — 보고서 서버는 설정 폴더(`/config/내 서식`)에 둔다(앱 폴더는 이미지 안이라 업데이트 때 사라진다). 한 번만
pub fn set_my_dir(p: PathBuf) {
    let _ = MY_DIR.set(p);
}

/// 내 서식 폴더 — [`set_my_dir`] 로 정했으면 그것, 아니면 `<앱 폴더>/내 서식`
pub fn my_dir(root: &Path) -> PathBuf {
    MY_DIR
        .get()
        .cloned()
        .unwrap_or_else(|| root.join(MY_TPL_DIR))
}

/// 보고서(카드 키 · 작업 이름) → 실린 서식(앱 폴더 기준 상대 경로)
pub fn template_of(job: &str) -> Option<&'static str> {
    Some(match job {
        "weather" => "template/서버/재난상황과/01_기상상황보고.template",
        "daily" => "template/서버/재난상황과/02_일일상황보고.template",
        "emergency" | "report" => "template/서버/재난상황과/03_긴급상황보고.template",
        "nature" => "template/서버/풍수해/01_자연재난과호우.template",
        "meeting" => "template/서버/풍수해/02_상황판단회의.template",
        "outlook" => "template/서버/풍수해/03_풍수해기상전망보고.template",
        "typhoon" => "template/서버/풍수해/04_태풍예상경로보고.template",
        "typhoon_meeting" => "template/서버/풍수해/05_태풍상황판단회의.template",
        "rainfc" => "template/서버/풍수해/06_기상상황및강우예상보고.template",
        "winter" => "template/서버/기후재난/01_기후기상전망보고.template",
        "winter5" => "template/서버/기후재난/02_상세기상전망보고.template",
        "cold" => "template/서버/기후재난/03_한파대처상황보고.template",
        "respond" => respond::TEMPLATE,
        "snow" => "template/서버/기후재난/04_대설대처상황보고.template",
        _ => return None,
    })
}

/// 내 서식 사본 경로 — `내 서식/<이름>.hwp`(속이 HWPX 면 .hwpx — 한글이 확장자로 고른다). 실린 서식 바이트를 보고 정한다
pub fn my_template(root: &Path, rel: &str) -> PathBuf {
    let stem = Path::new(rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("서식");
    let dir = my_dir(root);
    for ext in ["hwp", "hwpx"] {
        let p = dir.join(format!("{stem}.{ext}"));
        if p.is_file() {
            return p;
        }
    }
    let zip = std::fs::read(root.join(rel))
        .ok()
        .is_some_and(|b| b.starts_with(b"PK"));
    dir.join(format!("{stem}.{}", if zip { "hwpx" } else { "hwp" }))
}

/// 보고서가 여는 서식 — 내 서식 사본이 있으면 그것, 없으면 실린 것
pub fn tpl(root: &Path, rel: &str) -> PathBuf {
    let my = my_template(root, rel);
    if my.is_file() { my } else { root.join(rel) }
}

/// 날씨 칸 — +1~+7 은 오전(1) · 오후(2), +8~+10 은 한 칸
fn weather_cells() -> Vec<String> {
    let mut v: Vec<String> = (1..=7)
        .flat_map(|d| [format!("+{d}w1"), format!("+{d}w2")])
        .collect();
    v.extend(["+8w".into(), "+9w".into(), "+10w".into()]);
    v
}

/// 날씨 아이콘 고르기 — 파이썬 weather_icons(분류 · 세기 · 대표 · 그림)
pub mod icons {
    use regex::Regex;
    use std::path::{Path, PathBuf};
    use std::sync::LazyLock;

    static RAIN_SNOW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"비\s*/\s*눈|눈\s*/\s*비|비\s*또는\s*눈|눈\s*또는\s*비|비눈|눈비").unwrap()
    });
    static RAIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|[\s/])비($|[\s/,])").unwrap());
    static WS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
    static NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*?)(\d+)$").unwrap());

    fn badness(k: &str) -> f64 {
        match k {
            "맑음" => 0.0,
            "구름많음" => 1.0,
            "흐림" => 2.0,
            "가끔비" => 3.0,
            "가끔 비 또는 눈" => 3.5,
            "소나기" => 4.0,
            "비" => 5.0,
            "비 또는 눈" => 6.0,
            "눈" => 7.0,
            _ => 0.0,
        }
    }

    /// 날씨 낱말 → 아이콘 갈래(= 그림 파일 이름)
    pub fn classify(w: &str) -> Option<&'static str> {
        let w = WS
            .replace_all(w.trim().trim_matches('"').replace('_', " ").as_str(), " ")
            .trim()
            .to_string();
        if w.is_empty() || matches!(w.as_str(), "none" | "nan" | "-99" | "None" | "null") {
            return None;
        }
        let some = w.contains("가끔") || w.contains("한때");
        Some(if w.contains("소나기") {
            "소나기"
        } else if RAIN_SNOW.is_match(&w) {
            if some {
                "가끔 비 또는 눈"
            } else {
                "비 또는 눈"
            }
        } else if w.contains('눈') {
            "눈"
        } else if RAIN.is_match(&w) {
            if some { "가끔비" } else { "비" }
        } else if w.contains('흐') {
            "흐림"
        } else if w.contains("구름") {
            "구름많음"
        } else if w.contains('맑') {
            "맑음"
        } else {
            return None;
        })
    }

    /// 칸 값('흐리고_비14,구름많음1' 또는 중기 낱말 하나) → 대표 갈래: 시군이 가장 많은 것, 같으면 더 궂은 것(먼저 나온 것)
    pub fn representative(value: &str) -> Option<&'static str> {
        let mut counts: Vec<(&'static str, i64)> = vec![];
        for piece in value.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (word, n) = match NUM.captures(piece) {
                Some(c) => (
                    c.get(1).unwrap().as_str().to_string(),
                    c[2].parse::<i64>().unwrap_or(1),
                ),
                None => (piece.to_string(), 1),
            };
            if let Some(k) = classify(&word) {
                match counts.iter_mut().find(|x| x.0 == k) {
                    Some(x) => x.1 += n,
                    None => counts.push((k, n)),
                }
            }
        }
        let mut best: Option<(&'static str, i64)> = None;
        for (k, n) in counts {
            if best.is_none_or(|(bk, bn)| (n, badness(k)) > (bn, badness(bk))) {
                best = Some((k, n));
            }
        }
        best.map(|b| b.0)
    }

    /// 갈래 → 그림 파일. 밤 칸(이름 끝 2)이면 맑음 · 구름많음은 밤 그림(…1.png)
    pub fn picture(dir: &Path, key: &str, cell: &str) -> Option<PathBuf> {
        let night = cell.ends_with('2') && cell.contains('w') && matches!(key, "맑음" | "구름많음");
        let p = dir.join(if night {
            format!("{key}1.png")
        } else {
            format!("{key}.png")
        });
        p.is_file().then_some(p)
    }
}

pub struct WeatherOpts {
    /// 날씨 칸을 아이콘으로(서버 기본) — false 면 시군 집계 글자
    pub icons: bool,
    pub icon_mm: f64,
    /// template/icons/weather
    pub icon_dir: PathBuf,
    /// 고른 로고(없으면 [로고] 칸은 그대로)
    pub logo: Option<PathBuf>,
    /// 날씨누리 특보 지도(발효현황 · 예비특보) PNG — 받은 것만
    pub maps: Vec<Option<Vec<u8>>>,
    /// 일일상황보고 [다우지점] — [(mm, 시군, 지점)] 넣을 차례대로. 비면 칸을 건드리지 않는다
    /// (서버판 `_일일다우조각` 이 [] 일 때 — 비 온 곳이 없거나, '강우/강풍 보고서 기준'인데 스방을 못 받았다)
    pub daw: Vec<(f64, String, String)>,
    /// [다우지점] 을 뽑을 기상청 강수 표를 못 받았다 — 빈칸(비 온 곳 없음) 대신 그렇게 적는다
    pub daw_lost: bool,
    /// 일일상황보고 [다우지점] 줄을 뺀다(고르기 창의 다우지점 체크를 끔) — 그 문단을 지운다
    pub daw_off: bool,
    /// 특보 줄 끝 ' 해제 …' — 지금처럼(Plain) · 해제 일시 전체 위첨자(Sup) · 덧말(Ruby, 아래면 true)
    pub alert_end: AlertEnd,
    /// 일일상황보고 2쪽 「재난안전 예방활동 등」([예방활동] 칸) — None 이면 그 쪽(제목 상자 · 칸)을 지운다
    pub page2: Option<mois::Page2>,
    /// 일일상황보고 1쪽 「재난안전 상황관리 현황」 — 소방 일일상황에서 고른 사건 · 사고와 상황처리 합계. None 이면 서식 견본 그대로
    pub page1: Option<fire::Page1>,
    /// 조판 — 넘어간 글을 끌어올릴 때 장평 · 자간 한도(%) — 전역 설정 fit_min_ratio · fit_min_spacing(사용자 2026-12-15)
    pub fit: (i32, i32),
}

/// [`WeatherOpts::fit`] 기본 — 장평 85% · 자간 -15%
pub const FIT_DEFAULT: (i32, i32) = (85, -15);

/// 설정에서 장평 · 자간 한도 — 장평 50~100 · 자간 -50~0 으로 자른다(숫자 · 글 모두)
pub fn fit_from(p: &serde_json::Map<String, serde_json::Value>) -> (i32, i32) {
    let n = |k: &str, d: i32| {
        p.get(k)
            .and_then(|v| {
                v.as_f64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            })
            .map(|x| x.round() as i32)
            .unwrap_or(d)
    };
    (
        n("fit_min_ratio", FIT_DEFAULT.0).clamp(50, 100),
        n("fit_min_spacing", FIT_DEFAULT.1).clamp(-50, 0),
    )
}

/// 특보 해제 표시(사용자 2026-12-14) — 덧말은 같은 해제 시각의 해역 · 시군 글 전체 위(가운데)에 한 번
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AlertEnd {
    #[default]
    Plain,
    Sup,
    Ruby {
        below: bool,
    },
}
impl AlertEnd {
    /// 옵션 값 'plain' · 'sup' · 'ruby'(+ 아래) — 안 고르면 덧말 위(사용자 2026-12-15)
    pub fn from_opt(style: Option<&str>, below: bool) -> Self {
        match style.unwrap_or("ruby") {
            "sup" => Self::Sup,
            "ruby" => Self::Ruby { below },
            "ruby_below" => Self::Ruby { below: true },
            _ => Self::Plain,
        }
    }
}

/// 덧말 표시 글자 — 개인 영역 글자(보고서 글에 나오지 않는다)
const RUBY_MARK: u32 = 0xE100;

/// 특보 한 줄을 해제 표시에 맞게 — 덧말이면 해역 · 시군 글을 표시 글자 하나로 바꾸고 (표시, 본말, 덧말)을 돌려준다
fn alert_end_runs(
    line: &[jaenan_core::alerts::Run],
    how: AlertEnd,
    k: usize,
) -> (
    Vec<jaenan_core::alerts::Run>,
    Option<(char, String, String)>,
) {
    let Some(j) = line.iter().position(|r| r.end) else {
        return (line.to_vec(), None);
    };
    let mut out = line.to_vec();
    match how {
        AlertEnd::Plain => {}
        AlertEnd::Sup => {
            let t = out[j].text.trim_start().to_string();
            let lead = out[j].text.len() - t.len();
            let sp = out[j].text[..lead].to_string();
            out[j].text = t;
            out[j].sup = true;
            if !sp.is_empty() {
                out.insert(j, jaenan_core::alerts::Run::plain(&sp));
            }
        }
        AlertEnd::Ruby { .. } => {
            // '<풍랑주의보> ' 뒤부터 해제 앞까지가 본말
            let st = line
                .iter()
                .position(|r| r.text == ">")
                .map(|i| i + 1)
                .unwrap_or(0);
            let st = if line.get(st).is_some_and(|r| r.text.trim().is_empty()) {
                st + 1
            } else {
                st
            };
            let main: String = line[st..j]
                .iter()
                .map(|r| r.text.as_str())
                .collect::<String>()
                .trim()
                .to_string();
            let Some(mark) = char::from_u32(RUBY_MARK + k as u32).filter(|_| !main.is_empty())
            else {
                return (out, None);
            };
            let ruby = line[j].text.trim().to_string();
            let mut v = line[..st].to_vec();
            v.push(jaenan_core::alerts::Run::plain(&mark.to_string()));
            v.extend(line[j + 1..].iter().cloned());
            return (v, Some((mark, main, ruby)));
        }
    }
    (out, None)
}

/// 일일상황보고 고르기 창 — 소방 파일의 상황처리 합계와 사건 · 사고 목록(PC · 웹 같은 꼴). 처음 고르기(점수)는 `first`
pub fn daily_fire_json(f: &std::path::Path) -> std::result::Result<serde_json::Value, String> {
    let m = fire::read(f)?;
    let first: Vec<String> = fire::default_pick(&m.items)
        .into_iter()
        .map(|i| i.id)
        .collect();
    let items: Vec<serde_json::Value> = m
        .items
        .iter()
        .map(|i| {
            let r = i.row();
            serde_json::json!({
                "id": i.id, "sec": i.sec, "kind": r.kind.replace(' ', ""),
                "head": format!("{} {} {}{}", r.date, r.time, r.place, r.tail),
                "body": r.body.trim(), "people": r.people, "who": r.who, "money": r.money,
                "raw": i.raw, "first": first.contains(&i.id),
            })
        })
        .collect();
    Ok(serde_json::json!({
        "name": file_name_shown(f),
        "end": m.end.map(|d| d.format("%Y%m%d").to_string()).unwrap_or_default(),
        "total": m.total(), "summary": m.summary(), "items": items,
    }))
}

/// 일일상황보고 고르기 창 — 행안부 파일의 대처상황 묶음 · 주요 사고
pub fn daily_mois_json(f: &std::path::Path) -> std::result::Result<serde_json::Value, String> {
    let m = mois::read(f)?;
    let b = |v: Vec<mois::Block>| -> Vec<serde_json::Value> {
        v.into_iter()
            .map(|b| serde_json::json!({"title": b.title, "lines": b.lines}))
            .collect()
    };
    Ok(
        serde_json::json!({"name": file_name_shown(f), "blocks": b(m.blocks), "accidents": b(m.accidents),
            "panels": m.panels.iter().map(|x| serde_json::json!({"block": x.block, "caption": x.caption, "lines": x.lines, "auto": mois::panel_default(&x.caption)})).collect::<Vec<_>>()}),
    )
}

/// 보일 파일 이름 — 서버에 받아 둔 'fire__' · 'mois__' 머리는 뗀다
pub fn file_name_shown(f: &std::path::Path) -> String {
    let n = f
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    match n.split_once("__") {
        Some((k, b)) if k == "fire" || k == "mois" => b.to_string(),
        _ => n,
    }
}

/// 일일상황보고 [현재기온 및 평균 강수량] 표의 강수량 줄 — core 가 남긴 '강수량줄'(줄 수) · '강수량이름@k' · '{n}강@k' 대로.
/// 0 이면 줄을 지우고 제목에서 '및 평균 강수량'을 뺀다. 2 면 첫 줄을 복제해 둘째 줄 값을 넣는다. 표시가 없으면(옛 한 줄) 그대로
pub fn rain_layout(doc: &mut jaenan_hwp::Doc, v: &jaenan_core::Values) -> jaenan_hwp::Result<()> {
    let Some(n) = v.get("강수량줄").and_then(|s| s.parse::<usize>().ok()) else {
        return Ok(());
    };
    // 바깥 상자 표 안의 표 — 셋째 줄 첫 칸이 '강수량(mm)'
    let Some(t) = doc
        .inner_tables()
        .into_iter()
        .find(|t| t.rows >= 3 && t.cols >= 19 && doc.inner_cell_text(t, 2, 0).contains("강수량"))
    else {
        return Err("기온 · 강수량 표를 못 찾음".into());
    };
    if n == 0 {
        doc.inner_delete_row(&t, 2)?;
        doc.replace_all("및 평균 강수량", "")?;
        doc.replace_all("현재기온 ]", "현재기온]")?;
        return Ok(());
    }
    if let Some(l) = v.get("강수량이름@0")
        && doc.inner_cell_text(&t, 2, 0).trim() != l
    {
        doc.inner_set_cell_text(&t, 2, 0, l)?;
    }
    for k in 1..n {
        let r = 2 + k as u16;
        doc.inner_insert_row(&t, r - 1, true)?;
        let t = doc.inner_refresh(&t);
        if let Some(l) = v.get(&format!("강수량이름@{k}")) {
            doc.inner_set_cell_text(&t, r, 0, l)?;
        }
        for c in 1..=18u16 {
            let x = v
                .get(&format!("{c}강@{k}"))
                .filter(|s| !s.is_empty() && *s != "none")
                .map_or(" ", String::as_str)
                .to_string();
            doc.inner_set_cell_text(&t, r, c, &x)?;
        }
    }
    Ok(())
}

/// 강수량 `k`째 줄(0 부터) 18칸에 빨간 '미확인' — [`rain_layout`] 뒤에 부른다
fn rain_unknown(doc: &mut jaenan_hwp::Doc, k: usize) -> jaenan_hwp::Result<()> {
    if k == 0 {
        for n in 1..=18 {
            doc.rich(&format!("{n}강"), &[unknown_small()])?;
        }
        return Ok(());
    }
    let t = doc
        .inner_tables()
        .into_iter()
        .find(|t| t.rows >= 3 && t.cols >= 19 && doc.inner_cell_text(t, 1, 0).contains("기온"))
        .ok_or("기온 · 강수량 표를 못 찾음")?;
    for c in 1..=18u16 {
        doc.inner_set_cell_text(&t, 2 + k as u16, c, UNKNOWN)?;
        doc.inner_cell_char(
            &t,
            2 + k as u16,
            c,
            serde_json::json!({"textColor": "#ff0000", "fontSize": 800}),
        )?;
    }
    Ok(())
}

/// 일일상황보고 고르기 창 미리보기 — 서식에 1쪽 소방 · 2쪽 행안부만 넣고 쪽마다 SVG(날씨 칸은 서식 그대로)
pub fn daily_preview(
    tpl: &std::path::Path,
    p1: Option<&fire::Page1>,
    p2: Option<&mois::Page2>,
    rain_rows: Option<&[u32]>,
) -> std::result::Result<Vec<String>, String> {
    let mut d = jaenan_hwp::Doc::open_path(tpl).map_err(|e| e.to_string())?;
    if let Some(r) = rain_rows {
        let mut v = jaenan_core::Values::new();
        jaenan_core::rain::layout_marks(&mut v, r);
        rain_layout(&mut d, &v).map_err(|e| e.to_string())?;
    }
    match p1 {
        Some(p) => fire::fill(&mut d, p)?,
        None => fire::example(&mut d)?,
    }
    if let Some(p) = p2 {
        d.para_lines_with("예방활동", &mois::lines(p), Some(&mois::dot()))
            .map_err(|e| e.to_string())?;
        mois::put_panels(&mut d, p)?;
    } else {
        d.drop_paras("예방활동", 1, false)
            .map_err(|e| e.to_string())?;
    }
    // 만들기와 같은 조판 다듬기 — 미리보기도 내려받을 모양 그대로
    d.tidy(&jaenan_hwp::Tidy::default())
        .map_err(|e| e.to_string())?;
    (0..d.page_count())
        .map(|i| d.page_svg(i).map_err(|e| e.to_string()))
        .collect()
}

/// 실시간 미리보기 쪽 그림 — 용지를 길게 늘려(A4 에 안 맞아도 다음 쪽으로 넘기지 않고) 그리고, 내용 아래 빈 곳은 잘라 낸다(A4 보다 짧게는 안 자름).
/// 쪽 나누기(1쪽 · 2쪽)는 그대로 나뉜다
pub fn live_pages(path: &std::path::Path) -> std::result::Result<Vec<String>, String> {
    const TIMES: u32 = 4;
    let mut d = jaenan_hwp::Doc::open_path(path).map_err(|e| e.to_string())?;
    // 표 안 표가 글로 커진 만큼 바깥 칸도 늘린다(rhwp 는 바깥 칸을 다시 짜지 않아 겹쳤다 — 한글은 열 때 다시 짠다)
    d.reflow_nested().map_err(|e| e.to_string())?;
    d.fit_text_boxes().map_err(|e| e.to_string())?;
    d.tall_pages(TIMES).map_err(|e| e.to_string())?;
    (0..d.page_count())
        .map(|i| {
            d.page_svg(i)
                .map(|s| trim_svg(&s, TIMES))
                .map_err(|e| e.to_string())
        })
        .collect()
}

/// 늘린 쪽 SVG 의 높이를 내용 끝(+ 여백)으로 — 원래 높이(늘리기 전)보다 짧게는 안 자른다
pub fn trim_svg(svg: &str, times: u32) -> String {
    static H: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r#"^<svg[^>]*?\bheight="([0-9.]+)"[^>]*?viewBox="0 0 ([0-9.]+) ([0-9.]+)""#,
        )
        .unwrap()
    });
    // 그린 것의 아래 끝 — 글(y) · 선(y1 y2) · 그림 · 칸 상자(y + height, 자르기 틀은 빼고)
    static Y: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"<(text|tspan|line|path|image|rect|use)\b[^>]*>"#).unwrap()
    });
    static A: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"\b(y|y1|y2|height)="(-?[0-9.]+)""#).unwrap()
    });
    let Some(c) = H.captures(svg) else {
        return svg.to_string();
    };
    let (full_h, w): (f64, &str) = (
        c[3].parse().unwrap_or(0.0),
        c.get(2).map(|m| m.as_str()).unwrap_or("0"),
    );
    if full_h <= 0.0 {
        return svg.to_string();
    }
    let page_h = full_h / times.max(1) as f64;
    let body = svg.split("</defs>").last().unwrap_or(svg); // 자르기 틀(clipPath)은 defs 안
    let mut bottom: f64 = 0.0;
    for m in Y.find_iter(body) {
        let t = m.as_str();
        let (mut y, mut h, mut y2) = (None, 0.0, None::<f64>);
        for a in A.captures_iter(t) {
            let v: f64 = a[2].parse().unwrap_or(0.0);
            match &a[1] {
                "y" | "y1" => y = Some(v),
                "y2" => y2 = Some(v),
                _ => h = v,
            }
        }
        let b = y
            .map(|y| y + if h < full_h * 0.9 { h } else { 0.0 })
            .unwrap_or(0.0)
            .max(y2.unwrap_or(0.0));
        if b < full_h * 0.98 {
            bottom = bottom.max(b);
        }
    }
    let new_h = (bottom + 40.0).max(page_h).min(full_h);
    let head = c.get(0).unwrap();
    let new_head = head
        .as_str()
        .replacen(
            &format!("height=\"{}\"", &c[1]),
            &format!("height=\"{new_h}\""),
            1,
        )
        .replacen(
            &format!("viewBox=\"0 0 {w} {}\"", &c[3]),
            &format!("viewBox=\"0 0 {w} {new_h}\""),
            1,
        );
    format!("{new_head}{}", &svg[head.end()..])
}

/// 글 속 시각 괄호 '(06~12시)' · '(21~24)' 를 윗첨자 조각으로 — 앞말과 빈칸 없이 붙어 있어 어절 줄 나눔에서 함께 다닌다
pub fn time_sup(t: &str) -> Vec<Run> {
    static RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\(\d{2}~\d{2}시?\)").unwrap());
    let mut out = vec![];
    let mut at = 0;
    for m in RE.find_iter(t) {
        if m.start() > at {
            out.push(run(&t[at..m.start()]));
        }
        out.push(Run {
            text: m.as_str().into(),
            superscript: true,
            ..Default::default()
        });
        at = m.end();
    }
    if at < t.len() || out.is_empty() {
        out.push(run(&t[at..]));
    }
    out
}

/// 오늘 · 내일 통보문이 같은 글인가(빈 글은 아님) — 이틀 묶음 항목('○ (오늘~내일, 14~15일) …')
pub fn same_days(days: &[String]) -> bool {
    matches!(days, [a, b, ..] if !a.trim().is_empty() && a != "none" && a.trim() == b.trim())
}

/// 기상 글 다듬기 — 일일상황보고 · 기상상황보고 공용(사용자 2026-12-15 "기상상황보고에도 다 적용").
/// [기상현황](종합) · 날마다 통보문(일일 2일 · 기상 3일) · [강수량](예상 강수량)에 — 그날 다듬은 글(옵션 wx_now · wx_d1~3 · wx_prc,
/// wx_day 가 그날)이 있으면 그것, 없으면 원문에 규칙(부산 · 울산 빼기 · 경남 줄여 쓰기, 강수량은 경남 것만). 기본은 기상청 원문 그대로 — wx_pick 'ai' 일 때만 다듬는다(사용자 2026-12-16 "AI 가 불안정, 기상청 것 그대로").
/// 일일상황보고는 [기상전망](동네예보 통보문) 칸을 비우고(참고용), 이틀 묶음이면 내일 칸도 비운다
pub fn wx_text(
    full: &jaenan_core::Full,
    kind: Kind,
    p: &serde_json::Map<String, serde_json::Value>,
    tm12: &str,
) -> jaenan_core::Full {
    use jaenan_core::notice::{gn_precip, gn_rules};
    let mut f = jaenan_core::Full::clone(full);
    let days = if kind == Kind::Daily {
        f.v.insert("동네예보 통보문".into(), String::new());
        if same_days(&f.notice.days) {
            f.notice.days[1] = "none".into();
            f.v.insert("동네예보 통보문2".into(), String::new());
        }
        2
    } else {
        3
    };
    // 기상상황보고 날마다 칸(동네예보 통보문1~3) 아래 '* 예상 강수량' 줄 — 옵션 prc_days 를 켤 때만(기본 끔, 사용자 2026-12-15)
    let on = |k: &str| {
        p.get(k)
            .is_some_and(|v| v.as_bool() == Some(true) || matches!(v.as_str(), Some("1" | "true")))
    };
    if kind == Kind::Weather && !on("prc_days") {
        // 강수 줄이 있던 날은 notice::fill 이 칸 값을 비워 둔다(본문 + 강수 줄을 서식 글로 함께 넣으려고).
        // 줄을 빼면 서식 글도 안 만들어지므로 그 칸에 본문을 돌려 넣는다 — 안 그러면 비 오는 날 칸이 빈다(사용자 2026-12-18 '통보문3 에 안 들어감')
        for i in 0..f.notice.precip.len().min(f.notice.days.len()) {
            if f.notice.precip[i].is_empty() {
                continue;
            }
            f.notice.precip[i].clear();
            let k = format!("동네예보 통보문{}", i + 1);
            if f.v.get(&k).is_some_and(|s| s.trim().is_empty()) {
                let body = f.notice.days[i].clone();
                f.v.insert(k, body);
            }
        }
    }
    // 옵션 키 — 일일상황보고 wx_* (고르기 창), 기상상황보고 wxw_* (만들 때 AI). 섞이면 아침에 다듬은 글이 저녁 보고에 들어간다
    let pre = if kind == Kind::Daily { "wx_" } else { "wxw_" };
    if p.get(&format!("{pre}pick")).and_then(|v| v.as_str()) != Some("ai") {
        return f;
    }
    let today = p.get(&format!("{pre}day")).and_then(|v| v.as_str()) == tm12.get(..8);
    // 다듬은 글은 그 글을 다듬을 때의 원문({pre}src.{키})이 지금 원문과 같을 때만 — 기상청이 새로 발표하면(05시 → 11시)
    // 옛 원문을 다듬은 글이 남아 '오전까지 빗방울' 이 '저녁까지 가끔 비' 로 들어갔다(사용자 2026-12-15). 원문 기록이 없는 예전 글도 버린다
    let src = p.get(&format!("{pre}src")).cloned().unwrap_or_default();
    let same_src = |key: &str, raw: &str| src[key].as_str().is_some_and(|s| s.trim() == raw.trim());
    let mine_any = |key: &str| {
        p.get(&format!("{pre}{key}"))
            .and_then(|v| v.as_str())
            .filter(|s| today && !s.trim().is_empty())
            .map(String::from)
    };
    let mine = |key: &str, raw: &str| mine_any(key).filter(|_| same_src(key, raw));
    let ok = |s: &str| !s.trim().is_empty() && s != "none";
    if let Some(raw) = f.v.get("종합").cloned().filter(|s| ok(s)) {
        let t = mine("now", &raw).unwrap_or_else(|| gn_rules(&raw));
        f.v.insert("종합".into(), t);
    }
    for i in 0..days.min(f.notice.days.len()) {
        let Some(raw) = f.notice.days.get(i).cloned().filter(|s| ok(s)) else {
            continue;
        };
        let t = mine(&format!("d{}", i + 1), &raw).unwrap_or_else(|| gn_rules(&raw));
        let k = format!("동네예보 통보문{}", i + 1);
        if f.v.get(&k).is_some_and(|s| ok(s)) {
            f.v.insert(k, t.clone());
        }
        f.notice.days[i] = t;
    }
    if let Some(raw) = f.v.get("강수량").cloned().filter(|s| ok(s)) {
        // 다듬은 글에도 한 번 더 — 예전 프롬프트(강수량 규칙 없음)로 다듬은 것에 울산 · 부산이 남지 않게
        let t = gn_precip(&mine("prc", &raw).unwrap_or(raw));
        f.v.insert(
            "강수량".into(),
            if t.trim().is_empty() {
                "none".into()
            } else {
                t
            },
        );
    }
    f
}

/// [다우지점] 칸 머리(kma_data_processor.다우지점_머리글)
pub const DAW_HEAD: &str = "※다우지점 : ";

/// [다우지점] 조각 — 머리 + 시군 두 글자 윗첨자 + '지점 12.5mm', 쉼표로(서버판 `_다우런` · PC `_다우지점쓰기`). 비면 []
pub fn daw_runs(picks: &[(f64, String, String)]) -> Vec<Run> {
    if picks.is_empty() {
        return vec![];
    }
    let mut runs = vec![run(DAW_HEAD)];
    for (i, (v, sg, name)) in picks.iter().enumerate() {
        if i > 0 {
            runs.push(run(", "));
        }
        runs.push(Run {
            text: sg.chars().take(2).collect(),
            superscript: true,
            ..Default::default()
        });
        runs.push(run(&format!("{name} {v:.1}mm")));
    }
    runs
}

/// 일일상황보고 [다우지점] 기상청 AWS 길 — 이틀 누계 상위, 시군당 per · 모두 total(서버판 `_다우지점조각`: build_rain_table(days=2) → 다우지점고르기).
/// 강수 표를 못 만들었거나 하나도 못 받았으면 None — 빈 목록(비 온 곳 없음)과 다르다
pub fn daily_daw_kma(
    ctx: &mut Ctx,
    root: &Path,
    per: usize,
    total: usize,
) -> Option<Vec<(f64, String, String)>> {
    use jaenan_core::rtable;
    let base = chrono::NaiveDateTime::parse_from_str(
        &format!(
            "{:0<12}",
            ctx.tm
                .chars()
                .filter(|c| c.is_ascii_digit())
                .take(12)
                .collect::<String>()
        ),
        "%Y%m%d%H%M",
    )
    .ok();
    let st = rtable::load_stations(root);
    let t = rtable::build(ctx, &st, base, 2, None, true)?;
    let top = rtable::top_stations(&t, per, total);
    (!top.is_empty() || !t.avg.total.is_nan()).then_some(top)
}

/// 무엇을 넣었나(로그 · 시험)
#[derive(Debug, Default)]
pub struct Made {
    pub icons: usize,
    pub maps: usize,
    pub rich: Vec<String>,
    pub skipped: Vec<String>,
    /// 조판 다듬기(일일상황보고)
    pub tidy: Option<jaenan_hwp::TidyLog>,
}

fn run(text: &str) -> Run {
    Run {
        text: text.to_string(),
        ..Default::default()
    }
}

fn red(text: &str) -> Run {
    Run {
        text: text.to_string(),
        color: Some("#ff0000".into()),
        ..Default::default()
    }
}

/// 시군 칸(폭 10mm)의 빨간 '미확인' — 서식 글씨 크기로는 두 줄로 접혀 표가 커진다
fn unknown_small() -> Run {
    Run {
        pt: Some(8.0),
        ..red(UNKNOWN)
    }
}

/// 특보 조회가 실패한 날 — 빈칸이면 '특보 없음' 으로 읽힌다
pub const WRN_FAIL: &str = "특보 조회 실패 — 날씨누리에서 확인";
/// 폭이 좁은 표 칸(기온 · 강수량 · 파고 · 날씨)을 받지 못했을 때
pub const UNKNOWN: &str = "미확인";

/// 받지 못한 핵심 칸 — (칸, 빨간 글)과 알림에 적을 이름(사용자 2026-12-27 "못 받은 자료를 없음으로 쓰지 않게").
/// 정말 값이 없는 칸(예상 강수가 없는 날, 단기와 중기 사이 4일째 …)까지 빨개지지 않게, 자료 한 벌이 통째로 없을 때만 그 칸들을 적는다.
/// 강수량 줄은 줄마다라 [`missing_rain`] 이 따로 본다
fn missing_cells(
    kind: Kind,
    full: &Full,
    names: &BTreeSet<String>,
) -> (Vec<(String, String)>, Vec<&'static str>) {
    let no = |k: &str| {
        full.v
            .get(k)
            .is_none_or(|s| s.trim().is_empty() || s.trim().eq_ignore_ascii_case("none"))
    };
    let (mut cells, mut what) = (vec![], vec![]);
    let mut group = |name: &'static str, keys: Vec<String>, text: &str| -> bool {
        let keys: Vec<String> = keys.into_iter().filter(|k| names.contains(k)).collect();
        let miss = !keys.is_empty() && keys.iter().all(|k| no(k));
        if miss {
            cells.extend(keys.into_iter().map(|k| (k, text.to_string())));
            what.push(name);
        }
        miss
    };
    if full.alert_lines.is_empty() {
        group("기상특보", vec!["특보".into()], WRN_FAIL);
    }
    // 통보문은 한 번에 받는다 — 발표 시각이 없고 [기상현황]도 'none' 이면 통째로 못 받은 것(받았는데 그날 글만 없는 칸은 그대로 빈칸)
    if full.notice.issue.is_empty() && full.v.get("종합").is_some_and(|s| s == "none") {
        let days = if kind == Kind::Daily { 2 } else { 3 };
        let keys = std::iter::once("종합".to_string())
            .chain((1..=days).map(|i| format!("동네예보 통보문{i}")))
            .collect();
        group("통보문", keys, "통보문을 받지 못함 — 직접 확인");
        group(
            "예상 강수량",
            vec!["강수량".into()],
            "예상 강수량을 받지 못함 — 직접 확인",
        );
    }
    if kind == Kind::Daily {
        group(
            "현재기온",
            jaenan_core::SIGUN.iter().map(|s| s.to_string()).collect(),
            UNKNOWN,
        );
        // '(기온 -8 ~ 13℃,' · '파고 [칸] )' — 서식의 괄호가 짝이 맞게
        group("오늘 기온", vec!["+0cc".into()], "(기온 미확인,");
        group("내일 기온", vec!["+1cc".into()], "(기온 미확인,");
        group("오늘 파고", vec!["+0파고".into()], UNKNOWN);
        group("내일 파고", vec!["+1파고".into()], UNKNOWN);
    }
    // 날마다 날씨 표 — 단기예보(+1~+3일) · 중기예보(+5일부터). 사이의 4일째는 둘 다 받은 날에도 비는 때가 있어, 한쪽이라도 못 받은 날에만
    // 날씨와 기온은 따로 받는다(중기는 주소도 다르다) — 둘 다 없으면 한 이름으로, 한쪽만 없으면 그쪽만
    let day = |d: i32| -> Vec<String> {
        ["w1", "w2", "w", "g1", "g2", "g"]
            .iter()
            .map(|x| format!("+{d}{x}"))
            .collect()
    };
    let mut pair = |days: std::ops::RangeInclusive<i32>, wx: &'static str, ta: &'static str| {
        let w: Vec<String> = days.clone().flat_map(day).collect();
        let c: Vec<String> = days.map(|d| format!("+{d}c")).collect();
        if group(wx, [w.clone(), c.clone()].concat(), UNKNOWN) {
            return (true, true);
        }
        (group(wx, w, UNKNOWN), group(ta, c, UNKNOWN))
    };
    let short = pair(1..=3, "단기예보 날씨", "단기예보 기온");
    let mid = pair(5..=10, "중기예보 날씨", "중기예보 기온");
    match (short.0 || mid.0, short.1 || mid.1) {
        (true, true) => {
            pair(4..=4, "4일째 날씨", "4일째 기온");
        }
        (true, false) => {
            group("4일째 날씨", day(4), UNKNOWN);
        }
        (false, true) => {
            group("4일째 기온", vec!["+4c".into()], UNKNOWN);
        }
        _ => {}
    }
    // 기상상황보고의 아침(최저) · 낮(최고) 기온 — 단기예보와 오늘 관측에서. 하루치가 둘 다 없을 때만
    for (i, name) in [
        "오늘 아침 · 낮 기온",
        "내일 아침 · 낮 기온",
        "모레 아침 · 낮 기온",
    ]
    .into_iter()
    .enumerate()
    {
        let keys = ["오전최저최고", "오후최저최고"].map(|k| format!("+{i}{k}"));
        if group(name, keys.to_vec(), UNKNOWN) || i > 0 {
            continue;
        }
        // 오늘 것은 아침 · 낮을 따로 묻는다 — 물었는데 못 받은 쪽만
        for (k, name) in keys.into_iter().zip(["오늘 아침 기온", "오늘 낮 기온"]) {
            if full.lost.contains(&k) {
                group(name, vec![k], UNKNOWN);
            }
        }
    }
    (cells, what)
}

/// 강수량 줄이 통째로 비었나 — 있는 줄(옵션으로 뺀 줄은 빼고) 가운데 18개 시군이 모두 없는 줄 번호
fn missing_rain(v: &jaenan_core::Values) -> Vec<usize> {
    let rows = v
        .get("강수량줄")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(1);
    (0..rows)
        .filter(|k| {
            (1..=18).all(|n| {
                let key = if *k == 0 {
                    format!("{n}강")
                } else {
                    format!("{n}강@{k}")
                };
                v.get(&key)
                    .is_none_or(|s| s.trim().is_empty() || s == "none")
            })
        })
        .collect()
}

/// 현재기온에 기준 정시가 아닌 값을 썼으면 그 시각 글 — '05:00'(날이 다르면 '12.26. 23:00')
fn other_hour(full: &Full, tm: &str) -> Option<String> {
    let u = full
        .temp_tm
        .as_deref()
        .filter(|u| u.get(..10) != tm.get(..10))?;
    let hm = format!("{}:{}", u.get(8..10)?, u.get(10..12).unwrap_or("00"));
    if u.get(..8) == tm.get(..8) {
        return Some(hm);
    }
    let (m, d) = (
        u.get(4..6)?.trim_start_matches('0'),
        u.get(6..8)?.trim_start_matches('0'),
    );
    Some(format!("{m}.{d}. {hm}"))
}

/// [상황날짜] 칸 — '11.⁠ 16.(월)' · 줄 바꿈 · 빨간 '20:00'. 월 · 일 사이는 고정폭 빈 칸(U+2007, 한 자리 월은 두 칸 — 서식 견본대로).
/// 날짜는 기준일 **전날** — 07시 보고에 넣는 사건 · 사고는 대개 전날 것이다(2026-12 사용자). 시각은 기준 시각 그대로(손으로 고치는 자리)
fn situation_date(tm: &str) -> Option<Vec<Run>> {
    use chrono::Datelike;
    const WD: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];
    let d =
        chrono::NaiveDate::parse_from_str(tm.get(..8)?, "%Y%m%d").ok()? - chrono::Duration::days(1);
    let (m, day, wd) = (
        d.month(),
        d.day(),
        WD[d.weekday().num_days_from_monday() as usize],
    );
    let sp = "\u{2007}".repeat(if m >= 10 { 1 } else { 2 });
    let hh = tm.get(8..10)?;
    let mi = tm.get(10..12).filter(|x| !x.is_empty()).unwrap_or("00");
    let col = match wd {
        "토" => Some("#0000ff".to_string()),
        "일" => Some("#ff0000".to_string()),
        _ => None,
    };
    Some(vec![
        run(&format!("{m}.{sp}{day}.(")),
        Run {
            text: wd.to_string(),
            color: col,
            ..Default::default()
        },
        run(")"),
        run("\n"),
        Run {
            text: format!("{hh}:{mi:0<2}"),
            color: Some("#ff0000".into()),
            ..Default::default()
        },
    ])
}

/// 기상상황보고 · 일일상황보고 한 벌 — `template` 서식에 `full`(core) 을 넣어 `out` 에 .hwp 로
pub fn situation(
    ctx: &Ctx,
    full: &Full,
    template: &Path,
    out: &Path,
    o: &WeatherOpts,
) -> Result<Made, String> {
    let mut doc = Doc::open_path(template)?;
    let mut made = Made::default();
    if ctx.kind == Kind::Daily {
        // 서식 날짜 옆에 박힌 '17시' → 07시 보고(아침). 채우기 전에 바꿔 특보 글의 '17시'는 건드리지 않는다
        let _ = doc.replace_all("17시", "07시");
    }
    let names = doc.field_names();
    if ctx.kind == Kind::Weather {
        // 글 칸에 남은 예시 글 둘째 줄부터 — PC 의 '내 서식'에 남아 있어도 따라오지 않게
        for k in [
            "특보",
            "종합",
            "동네예보 통보문1",
            "동네예보 통보문2",
            "동네예보 통보문3",
            "강수량",
        ] {
            doc.drop_tail(k)?;
        }
    }
    let mut placed: BTreeSet<String> = BTreeSet::new();
    // 1. 날씨 아이콘 · 로고
    if o.icons {
        for cell in weather_cells().into_iter().filter(|c| names.contains(c)) {
            let raw = full
                .weather_raw
                .get(&cell)
                .map(String::as_str)
                .unwrap_or("none");
            if raw == "none" {
                continue;
            }
            let Some(png) =
                icons::representative(raw).and_then(|k| icons::picture(&o.icon_dir, k, &cell))
            else {
                continue;
            };
            let bytes = std::fs::read(&png).map_err(|e| e.to_string())?;
            match doc.picture_in_field(&cell, &bytes, Fit::Height(o.icon_mm)) {
                Ok(()) => {
                    made.icons += 1;
                    placed.insert(cell);
                }
                Err(e) => made.skipped.push(format!("{cell}: {e}")),
            }
        }
    }
    if names.contains("로고")
        && let Some(logo) = &o.logo
    {
        let bytes = std::fs::read(logo).map_err(|e| e.to_string())?;
        match doc.picture_in_field("로고", &bytes, Fit::Width(Some(11.0))) {
            Ok(()) => {
                placed.insert("로고".into());
            }
            Err(e) => made.skipped.push(format!("로고: {e}")),
        }
    }
    // 2. 날씨누리 지도 — 기상상황보고 문단 3 의 글상자 0 · 1 (서식에 이름이 없다 — 상자가 옮겨지면 여기도)
    if ctx.kind == Kind::Weather || names.contains("이미지") {
        for (i, m) in o.maps.iter().enumerate() {
            if let Some(png) = m {
                match doc.picture_in_textbox(3, i, png, 74.0, 58.0) {
                    Ok(()) => made.maps += 1,
                    Err(e) => made.skipped.push(format!("지도 {i}: {e}")),
                }
            }
        }
    }
    // 3. 조각 글자
    let mut rich: Vec<(String, Vec<Run>)> = vec![];
    // 현재기온 — 대표지점이 빠져 대신 채운 시군은 빨간 글씨(값이 없으면 '자료없음')
    for s in &full.temp_subs {
        let t = if s.at.is_some() {
            full.v.get(s.sigun).cloned().unwrap_or_else(|| s.cell(1))
        } else {
            s.cell(1)
        };
        rich.push((
            s.sigun.to_string(),
            vec![Run {
                text: t,
                color: Some("#ff0000".into()),
                ..Default::default()
            }],
        ));
    }
    for (cell, idx) in &full.weekday {
        let v = full.v.get(cell).cloned().unwrap_or_default();
        let cs: Vec<char> = v.chars().collect();
        if (*idx == 5 || *idx == 6) && cs.len() >= 3 && v.ends_with(')') {
            let head: String = cs[..cs.len() - 2].iter().collect();
            let day = Run {
                text: cs[cs.len() - 2].to_string(),
                color: Some(if *idx == 5 { "#0000ff" } else { "#ff0000" }.into()),
                ..Default::default()
            };
            rich.push((cell.clone(), vec![run(&head), day, run(")")]));
        }
    }
    let mut rubies: Vec<(char, String, String)> = vec![];
    let mut alert_rows: Vec<Vec<Run>> = vec![]; // 일일상황보고 — 특보 한 건마다 표 한 줄(사용자 2026-12-15)
    if !full.alert_lines.is_empty() {
        let mut runs = vec![];
        let mut starts: Vec<usize> = vec![];
        for (i, line) in full.alert_lines.iter().enumerate() {
            if i > 0 {
                runs.push(run("\n"));
            }
            starts.push(runs.len());
            let (line, rb) = alert_end_runs(line, o.alert_end, rubies.len());
            rubies.extend(rb);
            for r in &line {
                let mut t = if !r.text.is_empty() && r.text.chars().all(|c| c == '\r' || c == '\n')
                {
                    "\n".to_string()
                } else {
                    r.text.clone()
                };
                // 특보 이름은 끝까지('<풍랑주의' → '<풍랑주의보') — 일일(사용자 2026-12-14) · 기상상황보고(2026-12-15) 둘 다
                if t.starts_with('<') && t.ends_with("주의") {
                    t.push('보');
                }
                runs.push(Run {
                    text: t,
                    superscript: r.sup,
                    color: r.color.clone(),
                    bold: r.bold.then_some(true),
                    ..Default::default()
                });
            }
        }
        if ctx.kind == Kind::Daily && starts.len() > 1 {
            // 건마다 시작 자리로 나눈다(건 안의 줄바꿈은 그대로, 건 사이 '\n' 은 뺀다) — 첫 건은 특보 칸, 나머지는 표에 더한 줄로(아래)
            let mut ends: Vec<usize> = starts.iter().skip(1).map(|i| i - 1).collect();
            ends.push(runs.len());
            for (st, en) in starts.iter().zip(ends) {
                alert_rows.push(runs[*st..en].to_vec());
            }
            rich.push(("특보".into(), alert_rows.remove(0)));
        } else {
            rich.push(("특보".into(), runs));
        }
    }
    for i in 0..4 {
        let lines = &full.notice.precip[i];
        // 일일상황보고는 예상 강수량을 [강수량] 칸에 둔다 — 날마다 칸 아래로 나누지 않는다(사용자 2026-12-15 되돌림)
        if ctx.kind == Kind::Daily {
            // 오늘 · 내일 칸 — 글은 그날 것만, '(06~12시)' 시각은 윗첨자로 앞말에 붙인다(사용자 2026-12-15)
            let k = format!("동네예보 통보문{}", i + 1);
            let ok = |s: &str| !s.trim().is_empty() && s.trim() != "none";
            let body = full
                .v
                .get(&k)
                .filter(|s| ok(s))
                .cloned()
                .or_else(|| full.notice.days.get(i).filter(|s| ok(s)).cloned());
            if let Some(b) = body
                && names.contains(&k)
            {
                rich.push((k, time_sup(&b)));
            }
            continue;
        }
        if lines.is_empty() {
            continue;
        }
        let body = &full.notice.days[i];
        let mut runs = if body != "none" {
            vec![run(body)]
        } else {
            vec![]
        };
        for l in lines {
            if !runs.is_empty() {
                runs.push(run("\n"));
            }
            runs.push(Run {
                text: l.clone(),
                pt: Some(10.0),
                font: Some("맑은 고딕".into()),
                ..Default::default()
            });
        }
        rich.push((format!("동네예보 통보문{}", i + 1), runs));
    }
    if let Some(p1) = &o.page1 {
        // 소방 사건 · 사고 표 — 줄 · 날짜를 다 쓰므로 [상황날짜] 칸은 따로 채우지 않는다
        match fire::fill(&mut doc, p1) {
            Ok(()) => made.rich.push("상황처리현황".into()),
            Err(e) => made.skipped.push(format!("상황처리현황: {e}")),
        }
        placed.insert("상황날짜".to_string());
    } else if ctx.kind == Kind::Daily {
        // 소방 자료 없음 — 예시 4건은 두되 날짜 자리에 빨간 '예시', 글씨는 빨갛게(어제 날짜를 찍으면 실제 사건처럼 보인다)
        if let Err(e) = fire::example(&mut doc) {
            made.skipped.push(format!("상황처리현황 예시 표시: {e}"));
        }
        placed.insert("상황날짜".to_string());
    } else if names.contains("상황날짜")
        && let Some(r) = situation_date(&ctx.tm)
    {
        rich.push(("상황날짜".into(), r));
    }
    if o.daw_off && names.contains("다우지점") {
        // 문단째 지운다('※다우지점 :' 글까지). 칸 안이라 못 지우면 빈칸으로
        if !doc.drop_paras("다우지점", 0, false)? {
            doc.fill("다우지점", " ")?;
        }
        placed.insert("다우지점".to_string());
    }
    let daw_lost = o.daw_lost && o.daw.is_empty() && names.contains("다우지점") && !o.daw_off;
    let daw = if daw_lost {
        vec![run(DAW_HEAD), red(climate::LOST_RAIN)]
    } else if names.contains("다우지점") && !o.daw_off {
        daw_runs(&o.daw)
    } else {
        vec![]
    };
    // 조각(윗첨자) 넣기가 실패해도 [다우지점] 칸이 비지 않게 평문도 값에 둔다 — 성공하면 placed 라 다시 덮지 않는다(서버판 _조각평문)
    let daw_plain: String = daw.iter().map(|r| r.text.as_str()).collect();
    if !daw.is_empty() {
        rich.push(("다우지점".into(), daw));
    }
    // 받지 못한 핵심 칸 — 빈칸으로 두지 않고 빨간 글로
    let (miss, mut miss_what) = missing_cells(ctx.kind, full, &names);
    if daw_lost {
        miss_what.push("다우지점");
    }
    for (cell, text) in miss.into_iter().filter(|c| !placed.contains(&c.0)) {
        let r = if jaenan_core::SIGUN.contains(&cell.as_str()) {
            unknown_small()
        } else {
            red(&text)
        };
        rich.push((cell, vec![r]));
    }
    for (cell, runs) in rich {
        match doc.rich(&cell, &runs) {
            Ok(n) if n > 0 => {
                made.rich.push(cell.clone());
                placed.insert(cell);
            }
            Ok(_) => {}
            Err(e) => made.skipped.push(format!("{cell}: {e}")),
        }
    }
    // 특보 둘째 줄부터 — 표에 줄을 더해 꼭지와 함께(못 더하면 첫 줄 칸 끝에 줄바꿈으로 이어 붙인다)
    let mut alert_locs: Vec<(jaenan_hwp::CellLoc, usize)> = vec![];
    if !alert_rows.is_empty() {
        match doc.field_add_rows("특보", alert_rows.len()) {
            Ok(locs) if locs.len() == alert_rows.len() => {
                for (loc, rs) in locs.into_iter().zip(&alert_rows) {
                    let n = doc.rich_at(&loc, rs)?;
                    alert_locs.push((loc, n));
                }
            }
            other => {
                if let Err(er) = other {
                    made.skipped.push(format!("특보 줄 더하기: {er}"));
                }
            }
        }
    }
    if !rubies.is_empty() {
        let below = matches!(o.alert_end, AlertEnd::Ruby { below: true });
        let items: Vec<(char, String, String, bool)> = rubies
            .iter()
            .map(|(m, a, b)| (*m, a.clone(), b.clone(), below))
            .collect();
        if let Err(er) = doc.ruby_marks("특보", &items) {
            made.skipped.push(format!("특보 덧말: {er}"));
        }
        if let Err(er) = doc.ruby_marks_at(&alert_locs, &items) {
            made.skipped.push(format!("특보 덧말(더한 줄): {er}"));
        }
        for (m, a, b) in &rubies {
            let _ = doc.replace_all(&m.to_string(), &format!("{a} {b}"));
        }
    }
    if names.contains("예방활동") {
        match &o.page2 {
            Some(p) => {
                // □1 훈련 · 점검 — 서식 글 그대로, 날짜 · 시각 · 내용 칸만(사용자 2026-12-18). NDMS 훈련이 없는 날은 그 줄을 지운다
                let (train, ndms) = mois::train_fields(p);
                if !ndms {
                    doc.drop_paras("NDMS날짜", 0, false)?;
                }
                for (k, v) in &train {
                    if names.contains(*k) && (ndms || !k.starts_with("NDMS")) {
                        if *k == "NDMS내용" && mois::odd_season(p) {
                            doc.rich(k, &[red(v)])?; // 여름에 '한파' 훈련 — 종류를 안 바꾼 것
                        } else {
                            doc.fill(k, v)?;
                        }
                        placed.insert(k.to_string());
                    }
                }
                if p.missing {
                    miss_what.push("행안부 일일상황");
                }
                doc.para_lines_with("예방활동", &mois::lines(p), Some(&mois::dot()))?;
                made.rich.push("예방활동".into());
                if let Err(er) = mois::put_panels(&mut doc, p) {
                    made.skipped.push(format!("행안부 상자: {er}"));
                }
            }
            None => {
                // 2쪽 없이 — □1 훈련 꼭지(제목 · 두 줄)까지
                doc.drop_paras("예방활동", 3, false)?;
            }
        }
    }
    // 4. 나머지 칸 글자 — 빈 글 · 'none'(미수집) 은 빈칸 하나(빈 글이면 한글이 칸 안내문을 보인다). 서버판 서식채우기 와 같다
    let mut vals = full.v.clone();
    if ctx.kind == Kind::Daily {
        // 예상 강수량은 [강수량] 칸에 그대로(사용자 2026-12-15) — 오늘 · 내일 칸은 그날 글만
        for (i, day) in full.notice.days.iter().enumerate().take(4) {
            let k = format!("동네예보 통보문{}", i + 1);
            if vals.get(&k).is_some_and(|s| s.trim().is_empty()) {
                vals.insert(k, day.clone());
            }
        }
    }
    if !daw_plain.is_empty() && !o.daw_off {
        vals.insert("다우지점".into(), daw_plain);
    }
    if ctx.kind == Kind::Daily
        && let Some(at) = other_hour(full, &ctx.tm)
    {
        // 표 위 글은 '(…, 금일 06:00 기준)' — 기온만 앞 정시 값이면 그 시각을 앞에 적는다(사용자 2026-12-27)
        let r = vals.get("기준강수량").map(|s| s.trim()).unwrap_or("");
        let t = match r {
            "" | "none" => format!("기온 {at} 관측"),
            r if r.starts_with(|c: char| c.is_ascii_digit()) => {
                format!("기온 {at} 관측, 강수량 {r}")
            }
            r => format!("기온 {at} 관측, {r}"),
        };
        vals.insert("기준강수량".into(), t);
    }
    for (k, v) in &vals {
        if placed.contains(k) || !names.contains(k) {
            continue;
        }
        let v = if v.is_empty() || v.trim().eq_ignore_ascii_case("none") {
            " "
        } else {
            v.as_str()
        };
        doc.fill(k, v)?;
    }
    if ctx.kind == Kind::Daily {
        // 강수량 줄 — 빼거나(제목 '및 평균 강수량'도) 둘째 줄(N일간)을 붙인다(사용자 2026-12-13)
        if let Err(e) = rain_layout(&mut doc, &vals) {
            made.skipped.push(format!("강수량 줄: {e}"));
        }
        // 강수량이 통째로 없는 줄 — 빈칸이면 0mm 로 읽힌다. 첫 줄은 누름틀, 둘째 줄부터는 표에 더한 줄
        let gone = if names.contains("1강") {
            missing_rain(&vals)
        } else {
            vec![]
        };
        if !gone.is_empty() {
            miss_what.push("강수량");
        }
        for k in gone {
            if let Err(e) = rain_unknown(&mut doc, k) {
                made.skipped.push(format!("강수량 '미확인' 표시: {e}"));
            }
        }
        // 조판 다듬기 — 단어 단위 줄 나눔 · 2.5줄→2줄 · 내어쓰기 · 문단 위 여백 · *, ※ 작은 맑은 고딕(jaenan_hwp::tidy)
        made.tidy = Some(doc.tidy(&jaenan_hwp::Tidy {
            fill_min_ratio: o.fit.0,
            fill_min_spacing: o.fit.1,
            ..Default::default()
        })?);
    } else if let Err(e) = doc.squeeze_widows(o.fit.0, o.fit.1) {
        // 기상상황보고 — 끝줄에 한두 글자만 넘어간 문단은 자간 · 장평으로 한 줄로(사용자 2026-12-15)
        made.skipped.push(format!("끝줄 끌어올리기: {e}"));
    }
    if !miss_what.is_empty() {
        jaenan_core::temps::push_note(format!(
            "받지 못한 자료 — {}. 보고서의 빨간 글씨 칸을 직접 확인하세요",
            miss_what.join(" · ")
        ));
    }
    std::fs::write(out, doc.export_hwpx()?).map_err(|e| e.to_string())?;
    Ok(made)
}

#[cfg(test)]
mod trim_tests {
    #[test]
    fn 내용_끝까지_자르되_a4_보다_짧게는_안_자른다() {
        let s = r#"<svg xmlns="x" width="100" height="400" viewBox="0 0 100 400"><defs><clipPath id="c"><rect x="0" y="0" width="10" height="390"/></clipPath></defs><text x="1" y="150">가</text><rect x="0" y="160" width="5" height="20"/></svg>"#;
        let t = super::trim_svg(s, 4);
        assert!(
            t.starts_with(r#"<svg xmlns="x" width="100" height="220" viewBox="0 0 100 220">"#),
            "{t}"
        );
        let short = s
            .replace(r#"y="150""#, r#"y="10""#)
            .replace(r#"y="160""#, r#"y="20""#);
        assert!(
            super::trim_svg(&short, 4).contains(r#"height="100""#),
            "A4(400/4) 아래로는 안 자름"
        );
    }
}
