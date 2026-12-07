//! 글자 모양 보기(개발용) — `cargo run -p jaenan-hwp --example charprops -- <파일> <문단> [글자 위치]`
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = jaenan_hwp::Doc::open_path(&a[1]).expect("열기");
    let p: usize = a[2].parse().unwrap();
    let o: usize = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(0);
    println!("{}", d.core.get_char_properties_at_native(0, p, o).unwrap());
    println!(
        "{}",
        d.core
            .get_para_properties_at_native(0, p)
            .unwrap_or_default()
    );
}
