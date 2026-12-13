//! 경남소방 실제 파일로 나누기 보기 — FIRE_DIR=… cargo test --test fire_real -- --ignored --nocapture
#[test]
#[ignore]
fn 실제_소방_파일() {
    let dir = std::env::var("FIRE_DIR").unwrap();
    let mut fs: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    fs.sort();
    for f in fs {
        let m = jaenan_reports::fire::read(&f).unwrap();
        println!(
            "## {:?}~{:?} 합 {} {}",
            m.start,
            m.end,
            m.total(),
            m.summary()
        );
        for it in &m.items {
            let r = it.row();
            println!(
                "  [{}] {} {} | {}{} | {} | {} {} | {}",
                r.kind,
                r.date,
                r.time,
                r.place,
                r.tail,
                r.body.replace('\n', " / "),
                r.people,
                r.who,
                r.money
            );
        }
        assert!(m.start.is_some() && m.end.is_some(), "{f:?}");
        assert!(
            m.items
                .iter()
                .all(|i| i.date.is_some() && !i.time.is_empty() && !i.place.is_empty()),
            "{f:?}"
        );
    }
}

/// 실제 소방 파일로 1쪽 표를 채워 SVG 로 — FIRE_FILE=… OUT=/tmp/f1 cargo test --test fire_real 첫 -- --ignored
#[test]
#[ignore]
fn 첫_쪽_그려_보기() {
    use jaenan_reports::fire;
    let m = fire::read(std::path::Path::new(&std::env::var("FIRE_FILE").unwrap())).unwrap();
    let out = std::env::var("OUT").unwrap();
    let items = fire::default_pick(&m.items);
    let p = fire::Page1 {
        rows: fire::rows(&items),
        fire: m,
    };
    let tpl = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../template/서버/재난상황과/02_일일상황보고.template");
    let mut d = jaenan_hwp::Doc::open_path(&tpl).unwrap();
    fire::fill(&mut d, &p).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(format!("{out}/p1.hwpx"), d.export_hwpx().unwrap()).unwrap();
    let d = jaenan_hwp::Doc::open_path(format!("{out}/p1.hwpx")).unwrap();
    for i in 0..d.page_count() {
        std::fs::write(format!("{out}/page{i}.svg"), d.page_svg(i).unwrap()).unwrap();
    }
    println!("쪽 {}", d.page_count());
    for t in d.tables() {
        println!("표 {}x{} {:?}", t.rows, t.cols, d.cell_text(&t, 0, 0));
    }
}

/// 고르기 창 미리보기 — FIRE_FILE · MOIS_FILE · OUT
#[test]
#[ignore]
fn 미리보기_그리기() {
    use jaenan_reports::{fire, mois};
    let m = fire::read(std::path::Path::new(&std::env::var("FIRE_FILE").unwrap())).unwrap();
    let p1 = fire::Page1 {
        rows: fire::rows(&fire::default_pick(&m.items)),
        fire: m,
    };
    let g = mois::read(std::path::Path::new(&std::env::var("MOIS_FILE").unwrap())).unwrap();
    let p2 = mois::Page2 {
        blocks: g.blocks,
        accidents: g.accidents,
        ndms_kind: "한파".into(),
        ndms_time: "11:00".into(),
        ..Default::default()
    };
    let tpl = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../template/서버/재난상황과/02_일일상황보고.template");
    let t = std::time::Instant::now();
    let pages = jaenan_reports::daily_preview(&tpl, Some(&p1), Some(&p2), Some(&[1, 5])).unwrap();
    println!("쪽 {} · {:?}", pages.len(), t.elapsed());
    let out = std::env::var("OUT").unwrap();
    std::fs::create_dir_all(&out).unwrap();
    for (i, s) in pages.iter().enumerate() {
        std::fs::write(format!("{out}/pv{i}.svg"), s).unwrap();
    }
}
