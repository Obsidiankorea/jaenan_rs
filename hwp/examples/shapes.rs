//! 문단 모양 · 글자 모양 보기(개발용) — `cargo run -p jaenan-hwp --example shapes -- <파일> <문단 번호…>`
use jaenan_hwp::Doc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = Doc::open_path(&a[1]).expect("열기");
    let s = &d.core.document().sections[0];
    for i in a[2..].iter().filter_map(|x| x.parse::<usize>().ok()) {
        let p = &s.paragraphs[i];
        println!(
            "p{i} {:?} para_shape={} style={} break={:?} char_shapes={:?}",
            p.text,
            p.para_shape_id,
            p.style_id,
            p.column_type,
            p.char_shapes
                .iter()
                .map(|c| (c.start_pos, c.char_shape_id))
                .collect::<Vec<_>>()
        );
    }
}
