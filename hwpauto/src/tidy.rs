//! 한글로 다시 조판할 때 고치는 것 — 공문서 줄맞춤 규칙.
//!
//! **라벨 누름틀**: 문단이 `(라벨) ` 로 시작하고(앞에 `○` `●` `□` `-` 같은 머리 · 빈칸이 있어도) 바로 뒤가
//! 누름틀 값이면 — 예 `○ (특보현황) 강풍주의보(거제), …`
//! - 둘째 줄부터 값 시작에 맞춘다(한글 '여기까지 내어쓰기' — 캐럿을 값 처음에 두고 `ParagraphShapeIndentAtCaret`).
//!   서식의 내어쓰기가 틀려(예: 141mm) 둘째 줄이 오른쪽 끝으로 밀리는 것을 바로잡는다.
//! - 값은 보통 굵기로(라벨만 굵게). 서식에서 라벨의 굵은 글자 모양이 값까지 이어진 것을 푼다.

use crate::{Hwp, Value};

/// 문단 처음 ~ 누름틀 앞 글이 라벨 머리인가 — `(기상전망) ` · `○ (특보현황)` · `● (오늘) `
pub fn is_label_head(head: &str) -> bool {
    let s = head
        // 머리 기호는 서식 글꼴의 사용자 정의 영역 글자일 때가 많다(예: U+F06D — 화면엔 ○)
        .trim_start_matches(|c: char| {
            c.is_whitespace() || "○●◦□■▪•·-※".contains(c) || ('\u{E000}'..='\u{F8FF}').contains(&c)
        })
        .trim_end();
    let Some(inner) = s.strip_prefix('(').and_then(|r| r.strip_suffix(')')) else {
        return false;
    };
    let n = inner.chars().count();
    (1..=12).contains(&n) && !inner.contains(['(', ')', '\n', '\r'])
}

/// 라벨 누름틀을 찾아 고친다 — 고친 누름틀 이름들(로그용). 한 누름틀에서 실패해도 다음으로 간다.
pub fn label_fields(hwp: &Hwp) -> crate::Result<Vec<String>> {
    let mut done = vec![];
    for name in hwp.field_list()? {
        let Ok(head) = head_before(hwp, &name) else {
            continue;
        };
        if !is_label_head(&head) {
            continue;
        }
        let ok = hwp
            .move_to_field(&name, true, false)
            .and_then(|()| hwp.run("ParagraphShapeIndentAtCaret"))
            .and_then(|()| hwp.move_to_field(&name, true, true))
            .and_then(|()| hwp.action("CharShape", "HCharShape", &[("Bold", Value::Int(0))]));
        let _ = hwp.run("Cancel");
        if ok.is_ok() {
            done.push(name);
        }
    }
    Ok(done)
}

/// 문단 처음부터 누름틀 값 앞까지의 글
fn head_before(hwp: &Hwp, name: &str) -> crate::Result<String> {
    hwp.move_to_field(name, true, false)?;
    let r = hwp
        .run("MoveSelParaBegin")
        .and_then(|()| hwp.selected_text());
    let _ = hwp.run("Cancel");
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_heads() {
        for ok in [
            "(특보현황) ",
            "  (기상전망)",
            "○ (특보현황) ",
            "● (오늘~내일) ",
            "- (참고)",
            " \u{f06d} (특보현황) ",
        ] {
            assert!(is_label_head(ok), "{ok:?}");
        }
        for no in [
            "",
            "특보현황 ",
            "(특보현황) 강풍",
            "가나 (특보현황)",
            "(아주아주아주아주긴라벨이름입니다)",
            "((겹))",
        ] {
            assert!(!is_label_head(no), "{no:?}");
        }
    }
}
