//! 기상청 주소 · 원문 읽기 공용

use crate::Fetch;

pub const HOST: &str = "https://apihub-pub.kma.go.kr";

/// 원문 바이트 → 글자. 기상청 typ01 은 EUC-KR, typ02 · 매분자료는 UTF-8 — 바이트가 UTF-8 로 읽히면 그대로
pub fn text(b: &[u8]) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::EUC_KR.decode(b).0.into_owned(),
    }
}

/// 받아서 글자로 — 실패는 None(파이썬은 예외를 잡고 'none' 으로 간다)
pub fn get_text(f: &mut dyn Fetch, url: &str) -> Option<String> {
    f.get(url).ok().map(|b| text(&b))
}
