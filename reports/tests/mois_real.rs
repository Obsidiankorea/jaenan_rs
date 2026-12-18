//! 행안부 실제 파일로 나누기 보기 — MOIS_DIR=… cargo test --test mois_real -- --ignored --nocapture
#[test]
#[ignore]
fn 실제_행안부_파일() {
    let dir = std::env::var("MOIS_DIR").unwrap();
    let mut fs: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    fs.sort();
    // 날짜로 찾기 — 그날 파일이 잡히고, 없는 날은 없음
    let d = std::path::PathBuf::from(std::env::var("MOIS_DIR").unwrap());
    let got = jaenan_reports::mois::find(std::slice::from_ref(&d), "261211").unwrap();
    assert!(
        got.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("261211")
    );
    assert!(jaenan_reports::mois::find(std::slice::from_ref(&d), "251211").is_none());
    println!(
        "찾음 261122 → {:?}",
        jaenan_reports::mois::find(&[d], "261122").map(|f| f.file_name().unwrap().to_owned())
    );
    for f in fs {
        let m = jaenan_reports::mois::read(&f).unwrap();
        println!(
            "## {}",
            f.file_name()
                .unwrap()
                .to_string_lossy()
                .chars()
                .take(6)
                .collect::<String>()
        );
        for b in &m.blocks {
            println!(
                "  □ {} ({}줄)",
                b.title.chars().take(40).collect::<String>(),
                b.lines.len()
            );
        }
        for a in &m.accidents {
            println!(
                "  ○ {} ({}줄)",
                a.title.chars().take(40).collect::<String>(),
                a.lines.len()
            );
        }
    }
}

/// 실제 행안부 파일 하나로 2쪽을 채워 SVG 로 — MOIS_FILE=… OUT=/tmp/p2 cargo test --test mois_real 둘째 -- --ignored
#[test]
#[ignore]
fn 둘째_쪽_그려_보기() {
    use jaenan_reports::mois;
    let f = std::env::var("MOIS_FILE").unwrap();
    let out = std::env::var("OUT").unwrap();
    let m = mois::read(std::path::Path::new(&f)).unwrap();
    let p = mois::Page2 {
        day: chrono::NaiveDate::from_ymd_opt(2026, 12, 11),
        ndms_kind: "한파".into(),
        ndms_time: "11:00".into(),
        etc: "도내 강수 및 짙은 안개에 따른 출근길 교통안전 모니터링 철저, 대형화재 등 각종 사고 발생 시 상황관리 철저 PS-LTE 전파, NDMS 안내 메시지 발송".into(),
        blocks: m.blocks,
        accidents: m.accidents,
        panels: mois::pick_panels(m.panels, None, None),
        ..Default::default()
    };
    let tpl = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../template/서버/재난상황과/02_일일상황보고.template");
    let mut d = jaenan_hwp::Doc::open_path(&tpl).unwrap();
    // 보고서와 같은 차례 — □1 훈련 칸 · 꼭지 줄 · 상자 · 조판 다듬기
    for (k, v) in mois::train_fields(&p).0 {
        d.fill(k, &v).unwrap();
    }
    d.para_lines_with("예방활동", &mois::lines(&p), Some(&mois::dot()))
        .unwrap();
    mois::put_panels(&mut d, &p).unwrap();
    d.tidy(&jaenan_hwp::Tidy::default()).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(format!("{out}/p2.hwpx"), d.export_hwpx().unwrap()).unwrap();
    let d = jaenan_hwp::Doc::open_path(format!("{out}/p2.hwpx")).unwrap();
    for i in 0..d.page_count() {
        std::fs::write(format!("{out}/page{i}.svg"), d.page_svg(i).unwrap()).unwrap();
    }
    println!("쪽 {}", d.page_count());
}
