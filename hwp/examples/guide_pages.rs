//! 완성본 한글 파일 → 작성 도우미 견본(`webui/static/guide/<카드>/`)의 재료: PDF(쪽 그림용) + 메모 목록(JSON)
//!   cargo run -q -p jaenan-hwp --example guide_pages -- <파일.hwp|hwpx> <out.pdf> <out.memos.json>
//! 기호 글꼴의 사용자 영역 글머리(U+F06D 등)는 rhwp 가 「?」 상자로 그려서 비슷한 글자로 바꿔 그린다(원본은 안 고침).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut d = jaenan_hwp::Doc::open_path(&a[1]).expect("열기");
    // 메모마다 붙은 본문 문단 글(anchor) — 쪽 그림에서 그 줄을 찾아 구역에 붙인다
    let mut memos: Vec<serde_json::Value> =
        serde_json::from_str(&d.core.get_memo_list_json()).unwrap_or_default();
    for m in memos.iter_mut() {
        let (s, p) = (m["sectionIndex"].as_u64(), m["paraIndex"].as_u64());
        if let (Some(s), Some(p)) = (s, p) {
            if let Some(para) = d
                .core
                .document()
                .sections
                .get(s as usize)
                .and_then(|x| x.paragraphs.get(p as usize))
            {
                m["anchor"] = serde_json::json!(
                    para.text
                        .chars()
                        .filter(|c| !('\u{E000}'..='\u{F8FF}').contains(c))
                        .collect::<String>()
                );
            }
        }
    }
    let memos = serde_json::to_string(&memos).unwrap();
    let mut pua = std::collections::BTreeSet::new();
    fn walk(ps: &[rhwp::model::paragraph::Paragraph], out: &mut std::collections::BTreeSet<char>) {
        for p in ps {
            out.extend(
                p.text
                    .chars()
                    .filter(|c| ('\u{E000}'..='\u{F8FF}').contains(c)),
            );
            for c in &p.controls {
                match c {
                    rhwp::model::control::Control::Table(t) => {
                        t.cells.iter().for_each(|c| walk(&c.paragraphs, out))
                    }
                    rhwp::model::control::Control::Shape(s) => {
                        if let Some(tb) = s.drawing().and_then(|d| d.text_box.as_ref()) {
                            walk(&tb.paragraphs, out)
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    for s in &d.core.document().sections {
        walk(&s.paragraphs, &mut pua);
    }
    for c in &pua {
        let to = match *c as u32 {
            0xF06C | 0xF06D | 0xF06F | 0xF0A1 | 0xF09F => "○",
            0xF06E | 0xF0A7 | 0xF0FC => "▪",
            0xF0D8 | 0xF0E8 => "▶",
            0xF071 | 0xF072 => "□",
            _ => "•",
        };
        let _ = d.replace_all(&c.to_string(), to);
    }
    let pdf = d.core.render_document_pdf_native().expect("PDF");
    std::fs::write(&a[2], pdf).expect("쓰기");
    std::fs::write(&a[3], memos).expect("쓰기");
    eprintln!(
        "기호 바꿈: {:?}",
        pua.iter()
            .map(|c| format!("{:04X}", *c as u32))
            .collect::<Vec<_>>()
    );
}
