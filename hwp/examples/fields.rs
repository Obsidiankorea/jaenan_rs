//! 서식의 누름틀 · 표 목록 — `cargo run -p jaenan-hwp --example fields -- <서식>...`
fn main() {
    for p in std::env::args().skip(1) {
        let d = jaenan_hwp::Doc::open_path(&p).expect("열기");
        let fs = d.fields();
        println!("== {p}  누름틀 {}개 · 표 {}개", fs.len(), d.tables().len());
        for f in fs {
            let at = if f.location.path.is_empty() {
                "본문".into()
            } else {
                format!(
                    "{:?}",
                    f.location
                        .path
                        .iter()
                        .map(|x| x.kind.as_str())
                        .collect::<Vec<_>>()
                )
            };
            println!(
                "  {:<20} {:<16} {:?}",
                f.name,
                at,
                f.value.chars().take(30).collect::<String>()
            );
        }
    }
}
