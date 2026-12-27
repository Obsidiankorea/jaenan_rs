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

/// 받아서 글자로 — 실패는 None(파이썬은 예외를 잡고 'none' 으로 간다).
/// 특보 · 태풍 표는 표가 아닌 답(점검 안내 · 빈 글)도 실패로 — 자료 줄이 없다고 '특보 없음' · '태풍 없음' 이 되지 않게
pub fn get_text(f: &mut dyn Fetch, url: &str) -> Option<String> {
    let t = f.get(url).ok().map(|b| text(&b))?;
    let ok = !must_sheet(url) || is_sheet(&t) || (url.contains("/typ_lst.php") && quiet_list(&t));
    ok.then_some(t)
}

/// 줄이 없으면 '없음' 으로 읽는 표인가 — 지금 특보(wrn_now_data) · 특보자료(wrn_met_data) · 태풍목록(typ_lst) · 태풍정보(typ_data)
fn must_sheet(url: &str) -> bool {
    [
        "/wrn_now_data.php",
        "/wrn_met_data.php",
        "/typ_lst.php",
        "/typ_data.php",
    ]
    .iter()
    .any(|k| url.contains(k))
}

/// 기상청 typ01 표인가 — 특보가 하나도 없는 날에도 시작 줄 '#START7777' 은 온다(저장본 모두 확인)
pub fn is_sheet(text: &str) -> bool {
    text.contains("#START7777")
}

/// 표 시작 줄은 없지만 오류도 아닌 태풍 목록인가 — 새해 첫 태풍이 생기기 전의 답은 녹화가 없어 시작 줄이 오는지 모른다.
/// 그 답을 '못 받음' 으로 읽지 않게, 빈 글 · HTML · JSON · 오류 글만 못 받은 것으로 본다
fn quiet_list(text: &str) -> bool {
    const BAD: [&str; 7] = [
        "활용신청",
        "인증키",
        "SERVICE_KEY",
        "등록되지 않은",
        "제한",
        "오류",
        "점검",
    ];
    let t = text.trim_start_matches('\u{feff}').trim();
    !t.is_empty()
        && !t.starts_with(['<', '{'])
        && !BAD.iter().any(|w| t.contains(w))
        && !t.to_ascii_uppercase().contains("ERROR")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct One(&'static str);
    impl Fetch for One {
        fn get(&mut self, _url: &str) -> Result<Vec<u8>, String> {
            Ok(self.0.as_bytes().to_vec())
        }
    }

    /// 점검 안내 · 빈 글을 특보 표로 읽지 않는다 — 특보 없는 날의 표(머리 줄만)는 그대로
    #[test]
    fn 특보_표가_아닌_답은_못_받은_것() {
        let wrn = "https://x/api/typ01/url/wrn_now_data.php?fe=f&tm=&disp=0&help=0&authKey=";
        let met = "https://x/api/typ01/url/wrn_met_data.php?reg=0&wrn=A&authKey=";
        let typ = "https://x/api/typ01/url/typ_lst.php?YY=2026&disp=0&help=0&authKey=";
        for u in [wrn, met, typ] {
            for bad in ["", "<html>서비스 점검 중입니다</html>"] {
                assert_eq!(get_text(&mut One(bad), u), None, "{u} {bad}");
            }
            let quiet = "#START7777\n# REG_UP, REG_UP_KO, REG_ID\n#7777END\n";
            assert_eq!(get_text(&mut One(quiet), u).as_deref(), Some(quiet));
        }
        // 태풍 목록만 — 시작 줄이 없어도 오류 글이 아니면 '태풍 없음'(새해 첫 태풍 전). 특보 표는 그대로 엄격하다
        for quiet in ["#7777END\n", "# YY  SEQ  NOW  EFF TM_ST\n", "자료 없음"] {
            assert_eq!(get_text(&mut One(quiet), typ).as_deref(), Some(quiet));
            assert_eq!(get_text(&mut One(quiet), wrn), None, "{quiet}");
        }
        for bad in [
            " \r\n",
            "\u{feff}<!DOCTYPE html><title>안내</title>",
            "{\"result\":{\"status\":403,\"message\":\"일일 최대 호출 건수 제한\"}}",
            "활용신청이 필요한 API 입니다",
            "Internal Server Error",
        ] {
            assert_eq!(get_text(&mut One(bad), typ), None, "{bad}");
        }
        // 다른 자료는 지금처럼 받은 글 그대로
        assert_eq!(
            get_text(&mut One("값"), "https://x/api/typ01/url/awsh.php?tm=1").as_deref(),
            Some("값")
        );
    }
}
