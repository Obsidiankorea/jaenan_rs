//! 상황판단회의 서식(서버판)에 칸 더 심기 — 2026-07-18 호우 상황판단회의 원본(자연재난과)에 있던 항목.
//!   cargo run -q -p jaenan-hwp --example plant_meeting -- <서식> <out>
//! - `산사태그림`: '(산사태예측정보시스템)' 아래 빈 문단 — 산림청 강우반영 산사태위험도 지도(`reports/src/slide.rs`)
//! - Ⅱ장 첫머리(▍중점 유의사항 앞): `▍상황판단회의 개최` + `회의개최`(사유 · 일시 · 장소 · 회의주재 · 참석대상 문단)
//!   · `▍상황판단회의 결정사항` + `회의결정`(이 칸 뒤에 결정사항 표). 소제목은 ▍중점 유의사항 문단을 나눠 모양을 그대로 물려받는다.
//!
//! 이미 심겨 있으면 건너뛴다.
use jaenan_hwp::Doc;

fn find(d: &Doc, text: &str) -> Option<usize> {
    d.core.document().sections[0]
        .paragraphs
        .iter()
        .position(|p| p.text.trim() == text)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut d = Doc::open_path(&a[1]).expect("열기");
    let names = d.field_names();
    let mut log = vec![];
    if !names.contains("산사태그림") {
        let i =
            find(&d, "\u{f06d} (산사태예측정보시스템)").expect("(산사태예측정보시스템) 문단") + 1;
        let p = &d.core.document().sections[0].paragraphs[i];
        assert!(
            p.text.trim().is_empty() && p.controls.is_empty(),
            "그 아래가 빈 문단이 아니다: {:?}",
            p.text
        );
        d.core
            .insert_click_here_field_at(0, i, 0, "", "", "산사태그림", true)
            .expect("산사태그림");
        log.push(format!("산사태그림 ← p{i}"));
    }
    if !names.contains("회의개최") {
        let h = find(&d, "▍중점 유의사항").expect("▍중점 유의사항 문단");
        for _ in 0..5 {
            d.core
                .split_paragraph_native(0, h, 0, None)
                .expect("문단 나누기");
        }
        d.core
            .insert_text_native(0, h, 0, "▍상황판단회의 개최")
            .expect("글");
        // 개최 문단은 본문 모양으로 — 소제목(HY헤드라인M · 파랑)을 물려받지 않게 빈칸 하나에 본문 글자(휴먼명조 15pt 검정)를 주고 그 뒤에 칸
        d.core.insert_text_native(0, h + 1, 0, " ").expect("빈칸");
        let font = d.core.find_or_create_font_id_native("휴먼명조");
        d.core
            .apply_char_format_native(
                0,
                h + 1,
                0,
                1,
                &format!(
                    r##"{{"fontId":{font},"fontSize":1500,"textColor":"#000000","bold":false}}"##
                ),
            )
            .expect("글자 모양");
        d.core
            .apply_para_format_native(0, h + 1, r#"{"lineSpacing":160,"indent":0}"#)
            .expect("문단 모양");
        d.core
            .insert_click_here_field_at(0, h + 1, 1, "", "", "회의개최", true)
            .expect("회의개최");
        let t = "▍상황판단회의 결정사항";
        d.core.insert_text_native(0, h + 3, 0, t).expect("글");
        d.core
            .insert_click_here_field_at(0, h + 3, t.chars().count(), "", "", "회의결정", true)
            .expect("회의결정");
        log.push(format!("회의개최 · 회의결정 ← p{h}~p{}", h + 4));
    }
    std::fs::write(&a[2], d.export_hwp().expect("저장")).expect("쓰기");
    println!(
        "{}",
        if log.is_empty() {
            "이미 심겨 있음".into()
        } else {
            log.join("\n")
        }
    );
}
