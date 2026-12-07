//! 한글 파일 → PDF(rhwp 로 쪽을 그린다 — 한글이 없는 맥에서 모양 보기용)
//!   cargo run -q -p jaenan-hwp --example topdf -- <파일.hwp> <out.pdf>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = jaenan_hwp::Doc::open_path(&a[1]).expect("열기");
    let pdf = d.core.render_document_pdf_native().expect("PDF");
    std::fs::write(&a[2], pdf).expect("쓰기");
}
