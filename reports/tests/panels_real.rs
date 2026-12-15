//! 행안부 상자(< 제목 > 뒤 표) — 실제 파일로 읽고 2쪽에 넣어 보기.
//! MOIS_FILE=… OUT=… cargo test -p jaenan-reports --test panels_real -- --ignored --nocapture
use jaenan_hwp::Doc;
use jaenan_reports::mois;
use std::path::PathBuf;

#[test]
#[ignore]
fn 실제_행안부_상자() {
    let f = PathBuf::from(std::env::var("MOIS_FILE").unwrap());
    let m = mois::read(&f).unwrap();
    for x in &m.panels {
        println!(
            "[{}] < {} > 기본 {} — {:?}",
            x.block,
            x.caption,
            mois::panel_default(&x.caption),
            x.lines
        );
    }
    assert!(!m.panels.is_empty(), "상자가 읽힌다");
    let n = m.panels.len();
    let p = mois::Page2 {
        blocks: m.blocks.clone(),
        accidents: m.accidents.clone(),
        panels: m.panels.clone(),
        ..Default::default()
    };
    let tpl = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../template/서버/재난상황과/02_일일상황보고.template");
    let mut d = Doc::open_path(&tpl).unwrap();
    let t0 = d.tables().len();
    d.para_lines_with("예방활동", &mois::lines(&p), Some(&mois::dot()))
        .unwrap();
    let put = mois::put_panels(&mut d, &p).unwrap();
    assert_eq!(put, n, "상자마다 표");
    assert_eq!(d.tables().len(), t0 + n);
    let all = d.body_lines();
    assert!(
        !all.iter()
            .any(|l| l.contains(mois::BOX_MARK) || l.contains(mois::CAP_MARK)),
        "표시 글자가 남지 않는다"
    );
    let log = d.tidy(&jaenan_hwp::Tidy::default()).unwrap();
    println!("다듬기 {log:?}");
    if let Ok(o) = std::env::var("OUT") {
        std::fs::write(&o, d.export_hwpx().unwrap()).unwrap();
        for i in 0..d.page_count() {
            std::fs::write(format!("{o}.{i}.svg"), d.page_svg(i).unwrap()).unwrap();
        }
    }
}
