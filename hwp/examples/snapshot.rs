//! 한글 파일 → 기준 자료 JSON — `cargo run -p jaenan-hwp --example snapshot -- <in.hwp> [out.json]`
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let d = jaenan_hwp::Doc::open_path(&a[0]).expect("열기");
    let j = serde_json::to_string_pretty(&d.snapshot()).unwrap();
    match a.get(1) {
        Some(o) => std::fs::write(o, j + "\n").unwrap(),
        None => println!("{j}"),
    }
}
