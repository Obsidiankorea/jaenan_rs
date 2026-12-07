//! 문서 글 뽑기(개발용) — `cargo run -p jaenan-hwp --example dump -- <파일.hwp|hwpx|template>`
//! 문단 번호 · 누름틀 이름 · 표(줄|칸) · 그림 크기를 차례대로 찍는다 — 서식과 실제 문서를 나란히 견줄 때.
use jaenan_hwp::Doc;
use rhwp::model::control::Control;
use rhwp::model::paragraph::Paragraph;

fn walk(ps: &[Paragraph], depth: usize, tag: &str) {
    let pad = "  ".repeat(depth);
    for (i, p) in ps.iter().enumerate() {
        let t = p.text.replace('\n', "⏎");
        if !t.trim().is_empty() || std::env::var("FULL").is_ok() {
            println!(
                "{pad}{tag}{i}: {t}{}",
                if p.controls.is_empty() { "" } else { " ◆" }
            );
        }
        for c in &p.controls {
            match c {
                Control::Table(tb) => {
                    println!("{pad}  [표 {}x{}]", tb.row_count, tb.col_count);
                    for cell in &tb.cells {
                        let s: Vec<String> = cell
                            .paragraphs
                            .iter()
                            .map(|q| q.text.replace('\n', "⏎"))
                            .filter(|s| !s.trim().is_empty())
                            .collect();
                        if !s.is_empty() {
                            println!("{pad}    ({},{}) {}", cell.row, cell.col, s.join(" ⏐ "));
                        }
                        for q in &cell.paragraphs {
                            for c2 in &q.controls {
                                if let Control::Picture(pic) = c2 {
                                    println!(
                                        "{pad}    ({},{}) [그림 {:.0}x{:.0}mm]",
                                        cell.row,
                                        cell.col,
                                        pic.common.width as f64 * 25.4 / 7200.0,
                                        pic.common.height as f64 * 25.4 / 7200.0
                                    );
                                }
                                if let Control::Table(_) = c2 {
                                    println!("{pad}    ({},{}) [안쪽 표]", cell.row, cell.col);
                                    walk(std::slice::from_ref(q), depth + 3, "c");
                                }
                            }
                        }
                    }
                }
                Control::Picture(pic) => println!(
                    "{pad}  [그림 {:.0}x{:.0}mm]",
                    pic.common.width as f64 * 25.4 / 7200.0,
                    pic.common.height as f64 * 25.4 / 7200.0
                ),
                Control::Shape(s) => {
                    if let Some(tb) = s.drawing().and_then(|d| d.text_box.as_ref()) {
                        println!("{pad}  [글상자]");
                        walk(&tb.paragraphs, depth + 2, "b");
                    }
                }
                _ => {}
            }
        }
    }
}

fn main() {
    let p = std::env::args().nth(1).expect("파일");
    let d = Doc::open_path(&p).expect("열기");
    println!("== 누름틀");
    for f in d.fields() {
        if !f.name.is_empty() {
            println!(
                "  {} = {:?}",
                f.name,
                f.value.chars().take(60).collect::<String>()
            );
        }
    }
    for (si, s) in d.core.document().sections.iter().enumerate() {
        println!("== 구역 {si}");
        walk(&s.paragraphs, 0, "p");
    }
}
