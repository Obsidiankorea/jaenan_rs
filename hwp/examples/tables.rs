//! 서식의 표 — `cargo run -p jaenan-hwp --example tables -- <서식>`
use rhwp::model::control::Control;
fn main() {
    for p in std::env::args().skip(1) {
        let d = jaenan_hwp::Doc::open_path(&p).expect("열기");
        for t in d.tables() {
            let Control::Table(tb) =
                &d.core.document().sections[t.section].paragraphs[t.para].controls[t.control]
            else {
                continue;
            };
            println!(
                "표 s{} p{} c{}  {}x{}  칸 {}개",
                t.section,
                t.para,
                t.control,
                t.rows,
                t.cols,
                tb.cells.len()
            );
            for (i, c) in tb.cells.iter().enumerate().take(12) {
                println!(
                    "   [{i}] r{} c{} rs{} cs{} {:?}",
                    c.row,
                    c.col,
                    c.row_span,
                    c.col_span,
                    c.paragraphs
                        .iter()
                        .map(|p| p.text.as_str())
                        .collect::<Vec<_>>()
                        .join("|")
                );
            }
        }
    }
}
