//! 0단계 확인 — rhwp 크레이트로 지금 서버판이 하는 일이 되는가.
//! (docs/Rust 리빌드 계획.md 0단계: 누름틀 채우기 · 표 칸 글자/서식 · 글꼴 번호 · 그림 넣기)
//!
//! 매번 저장 → 다시 열어 값이 살아 있는지 본다. 결과 파일은 target/probe/ 에 남긴다
//! (한글로 열어 보는 확인은 윈도 PC 에서 — 이 파일들을 그대로 연다).

use jaenan_hwp::{Doc, Fit, Run};
use serde_json::json;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}
fn tpl(rel: &str) -> PathBuf {
    root().join("template/서버").join(rel)
}
fn out(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/probe");
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}
fn save_reopen(d: &Doc, name: &str) -> Doc {
    let bytes = d.export_hwp().expect("저장");
    std::fs::write(out(name), &bytes).unwrap();
    Doc::open(&bytes).expect("다시 열기")
}
/// 날씨 아이콘 하나 — 그림 넣기 시험용
fn png() -> Vec<u8> {
    std::fs::read(root().join("template/icons/weather/구름많음.png")).expect("날씨 아이콘 png")
}
fn value(d: &Doc, name: &str, k: usize) -> String {
    d.fields()
        .into_iter()
        .filter(|f| f.name == name)
        .nth(k)
        .map(|f| f.value)
        .unwrap_or_default()
}

/// 서버판 서식 14개가 모두 열리고, 그대로 저장 → 다시 열어도 누름틀 이름이 같다
#[test]
fn all_server_templates_roundtrip() {
    let mut n = 0;
    for grp in ["재난상황과", "풍수해", "기후재난"] {
        for e in std::fs::read_dir(tpl(grp)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_none_or(|x| x != "template") {
                continue;
            }
            let d = Doc::open_path(&p).unwrap_or_else(|x| panic!("{p:?}: {x}"));
            let before = d.field_names();
            assert!(!before.is_empty(), "{p:?}: 누름틀 없음");
            let again = Doc::open(&d.export_hwp().unwrap()).unwrap();
            assert_eq!(before, again.field_names(), "{p:?}");
            n += 1;
        }
    }
    assert_eq!(n, 14, "서버판 서식 수"); // 05_대처상황보고(2026-12-16)
}

/// 누름틀 채우기 — 같은 이름 칸 모두(`연도` ×3) · 줄바꿈(`\n`, CLI 의 CRLF 함정이 없는지) · 본문/표/글상자 칸
#[test]
fn fill_fields() {
    let mut d = Doc::open_path(tpl("재난상황과/01_기상상황보고.template")).unwrap();
    assert_eq!(d.fill("연도", "2026.").unwrap(), 3);
    d.fill("날짜", "2026. 11. 26.(목)").unwrap();
    d.fill("종합", "첫 줄\r\n둘째 줄").unwrap();
    let missing = d.fill_many([("+1c", "3/12℃"), ("없는칸", "x")]).unwrap();
    assert_eq!(missing, vec!["없는칸"]);
    let d = save_reopen(&d, "fill_기상상황보고.hwp");
    assert_eq!(value(&d, "날짜", 0), "2026. 11. 26.(목)");
    assert_eq!(value(&d, "+1c", 0), "3/12℃");
    let z = value(&d, "종합", 0);
    assert!(
        z.contains("첫 줄") && z.contains("둘째 줄"),
        "둘째 줄이 사라짐: {z:?}"
    );

    // 일일상황보고: 글상자 속 표 칸
    let mut d = Doc::open_path(tpl("재난상황과/02_일일상황보고.template")).unwrap();
    d.fill("창원", "-3/12").unwrap();
    let d = save_reopen(&d, "fill_일일상황보고.hwp");
    assert_eq!(value(&d, "창원", 0), "-3/12");
}

/// 서식 칸에 줄을 바꿔 남은 예시 글 — 채우기 전에 걷는다(기상상황보고 '북서내륙 소나기')
#[test]
fn drop_tail_of_cell() {
    let k = "동네예보 통보문1";
    let mut d = Doc::open_path(tpl("재난상황과/01_기상상황보고.template")).unwrap();
    assert_eq!(d.drop_tail(k).unwrap(), 0, "실린 서식에는 예시 글이 없다");
    d.fill(k, "예시 첫 줄 예시 둘째 줄 예시 셋째 줄").unwrap();
    let f = d.fields().into_iter().find(|f| f.name == k).unwrap();
    let (s, p, path) = (
        f.location.section_index,
        f.location.para_index,
        f.location.cell_path(),
    );
    for at in [13, 6] {
        d.core
            .split_paragraph_in_cell_by_path(s, p, &path, at, None)
            .unwrap();
    }
    let mut d = save_reopen(&d, "tail_기상상황보고.hwp");
    assert_eq!(d.drop_tail(k).unwrap(), 2);
    d.fill(k, "맑음").unwrap();
    let d = save_reopen(&d, "tail2_기상상황보고.hwp");
    assert_eq!(value(&d, k, 0), "맑음");
    let mut left = vec![];
    for i in 0..3 {
        let mut q = path.clone();
        q.last_mut().unwrap().2 = i;
        left.extend(d.core.get_text_in_cell_by_path(s, p, &q, 0, 100).ok());
    }
    assert_eq!(left, ["맑음"]);
}

/// 조각 글자 — 윗첨자 · 색 · 굵게 · 크기 · 글꼴(이름 → 번호) · 가로줄
#[test]
fn rich_runs_and_font_id() {
    let mut d = Doc::open_path(tpl("재난상황과/01_기상상황보고.template")).unwrap();
    let id1 = d.core.find_or_create_font_id_native("맑은 고딕");
    let id2 = d.core.find_or_create_font_id_native("맑은 고딕");
    assert!(id1 >= 0 && id1 == id2, "글꼴 번호: {id1} {id2}");
    let runs = vec![
        Run {
            text: "호우경보".into(),
            color: Some("#ff0000".into()),
            bold: Some(true),
            ..Default::default()
        },
        Run {
            text: "1)".into(),
            superscript: true,
            ..Default::default()
        },
        Run {
            text: " 창원".into(),
            pt: Some(11.0),
            font: Some("맑은 고딕".into()),
            ..Default::default()
        },
        Run {
            text: " 해제".into(),
            strike: true,
            bold: Some(false),
            ..Default::default()
        },
    ];
    assert_eq!(d.rich("특보", &runs).unwrap(), 1);
    let d = save_reopen(&d, "rich_기상상황보고.hwp");
    assert_eq!(value(&d, "특보", 0), "호우경보1) 창원 해제");
}

/// 그림 — 표 칸(w · 높이 상한, 로고), 칸 꽉(fill), 글상자 속 표 칸(일일상황보고 날씨), 옛 그림 지우기
#[test]
fn pictures_in_cells() {
    let png = png();
    let mut d = Doc::open_path(tpl("재난상황과/01_기상상황보고.template")).unwrap();
    d.picture_in_field("로고", &png, Fit::Width(Some(11.0)))
        .unwrap();
    d.picture_in_field("+1w1", &png, Fit::Fit).unwrap();
    d.picture_in_field("+2w1", &png, Fit::Height(6.0)).unwrap();
    let d2 = save_reopen(&d, "pic_기상상황보고.hwp");
    let pics = count_pictures(&d2);
    assert!(pics >= 3, "그림 수 {pics}");

    let mut d = Doc::open_path(tpl("재난상황과/02_일일상황보고.template")).unwrap();
    let before = count_pictures(&d);
    d.picture_in_field("+2w1", &png, Fit::Height(6.0)).unwrap();
    d.picture_in_field("+2w1", &png, Fit::Height(6.0)).unwrap(); // 두 번 넣어도 한 장(옛 그림 지움)
    let d2 = save_reopen(&d, "pic_일일상황보고.hwp");
    assert!(
        count_pictures(&d2) <= before + 1,
        "옛 그림이 안 지워짐: {before} → {}",
        count_pictures(&d2)
    );
}

fn count_pictures(d: &Doc) -> usize {
    use rhwp::model::control::Control;
    fn walk(ps: &[rhwp::model::paragraph::Paragraph]) -> usize {
        ps.iter()
            .flat_map(|p| p.controls.iter())
            .map(|c| match c {
                Control::Picture(_) => 1,
                Control::Table(t) => t.cells.iter().map(|c| walk(&c.paragraphs)).sum(),
                Control::Shape(s) => s
                    .drawing()
                    .and_then(|d| d.text_box.as_ref())
                    .map(|t| walk(&t.paragraphs))
                    .unwrap_or(0),
                _ => 0,
            })
            .sum()
    }
    d.core
        .document()
        .sections
        .iter()
        .map(|s| walk(&s.paragraphs))
        .sum()
}

/// 표 — 칸 글자 · 바탕색 · 글자 모양(글꼴 번호) · 문단 정렬 · 합치기 (rhwp_table.mjs 의 op 전부)
#[test]
fn table_ops() {
    let mut d = Doc::open_path(tpl("재난상황과/03_긴급상황보고.template")).unwrap();
    let tables = d.tables();
    assert!(!tables.is_empty(), "표 없음");
    // 합친 칸이 있는 다우지점 표(3x14, 첫 줄에 rs2 · cs11) — 칸 번호를 자리로 찾는지 본다
    let t = *tables
        .iter()
        .find(|t| t.rows == 3 && t.cols == 14)
        .expect("다우지점 표");
    d.set_cell_text(&t, 2, 0, "창원시").unwrap();
    d.set_cell_text(&t, 2, 1, "12.5").unwrap();
    d.cell_fill(&t, 2, 1, "#ffd966").unwrap();
    d.cell_char(
        &t,
        2,
        1,
        json!({"bold": true, "fontSize": 1000}),
        Some("맑은 고딕"),
    )
    .unwrap();
    d.cell_para(&t, 2, 1, json!({"alignment": "center"}))
        .unwrap();
    let d = save_reopen(&d, "table_긴급상황보고.hwp");
    let t2 = d
        .tables()
        .into_iter()
        .find(|x| x.para == t.para && x.control == t.control)
        .unwrap();
    assert_eq!(d.cell_text(&t2, 2, 0), "창원시");
    assert_eq!(d.cell_text(&t2, 2, 1), "12.5");

    let mut d = d;
    d.merge(&t2, 2, 2, 2, 3).unwrap();
    let d = save_reopen(&d, "table_merge_긴급상황보고.hwp");
    let t3 = d
        .tables()
        .into_iter()
        .find(|x| x.para == t.para && x.control == t.control)
        .unwrap();
    assert_eq!(
        d.cell_index(&t3, 2, 3).unwrap(),
        d.cell_index(&t3, 2, 2).unwrap(),
        "합친 칸"
    );
}

/// 기준 자료(golden, tools/golden_hwp.py 가 파이썬 판으로 만든 것)가 있고 꼴이 맞다.
/// 파이썬 판 한글 파일이 target/golden 에 남아 있으면 같은 snapshot 이 나오는지도 본다.
#[test]
fn golden_files() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../golden");
    let mut n = 0;
    for e in std::fs::read_dir(&dir).expect("golden") {
        let p = e.unwrap().path();
        if p.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let want: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert!(
            want["fields"].as_array().is_some_and(|f| !f.is_empty()),
            "{p:?}"
        );
        let hwp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target/golden")
            .join(p.file_stem().unwrap())
            .with_extension("hwp");
        if hwp.exists() {
            assert_eq!(Doc::open_path(&hwp).unwrap().snapshot(), want, "{hwp:?}");
        }
        n += 1;
    }
    assert!(n >= 8, "기준 자료 {n}개");
}
