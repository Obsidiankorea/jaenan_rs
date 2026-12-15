//! 조판 다듬기 — 어절 줄 나눔 · 합계 줄 칸 폭 · 꼭지 높이(사용자 2026-12-15)

use jaenan_hwp::Doc;
use rhwp::model::control::Control;
use std::path::PathBuf;

fn daily() -> Doc {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../template/서버/재난상황과/02_일일상황보고.template");
    Doc::open_path(&p).unwrap()
}

#[test]
fn 오늘_칸은_어절로_줄을_나눈다() {
    let mut d = daily();
    let n = d.keep_words("동네예보 통보문1").unwrap();
    assert!(n > 0, "바꾼 문단이 있다");
    // 이미 어절이면 다시 바꾸지 않는다(모양을 또 복제하지 않는다)
    let shapes = d.core.document().doc_info.para_shapes.len();
    assert_eq!(d.keep_words("동네예보 통보문1").unwrap(), 0);
    assert_eq!(d.core.document().doc_info.para_shapes.len(), shapes);
    assert_eq!(d.keep_words("없는 칸").unwrap(), 0);
}

#[test]
fn 합계_줄_건수_칸은_글에_맞춘다() {
    let mut d = daily();
    let t = d
        .tables()
        .into_iter()
        .find(|t| t.rows == 1 && t.cols == 6 && d.cell_text(t, 0, 1).starts_with("(화재"))
        .expect("합계 줄 표");
    let total = d.table_width(&t).unwrap();
    d.fit_cols(&t, &[1, 2, 3, 4, 5], 0, 300).unwrap();
    assert_eq!(d.table_width(&t).unwrap(), total, "표 폭은 그대로");
    let w1 = d.cell_text_width(&t, 0, 1).unwrap();
    let w4 = d.cell_text_width(&t, 0, 4).unwrap();
    assert!(w4 > w1, "'생활안전 0,' 이 '(화재 0,' 보다 길다: {w1} {w4}");
}

#[test]
fn 꼭지_동그라미는_바닥선에서_뜬다() {
    let mut d = daily();
    let dot = jaenan_hwp::Dot {
        ch: '●',
        mm: 2.0,
        rgb: "#466991".into(),
        lift_mm: 0.8,
    };
    let lines = vec![vec![jaenan_hwp::ParaRun {
        text: "● 시험 줄".into(),
        ..Default::default()
    }]];
    d.para_lines_with("예방활동", &lines, Some(&dot)).unwrap();
    let lifted = d.core.document().sections.iter().any(|s| {
        s.paragraphs.iter().any(|p| {
            p.controls.iter().any(|c| match c {
                Control::Shape(sh) => sh.common().treat_as_char && sh.common().margin.bottom > 0,
                _ => false,
            })
        })
    });
    assert!(lifted, "아래 바깥 여백이 있는 동그라미");
}
