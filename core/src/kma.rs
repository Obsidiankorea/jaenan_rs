//! 기상청 주소 · 원문 읽기 공용

use crate::Fetch;
use std::sync::{Mutex, PoisonError};

/// 보고서 코드가 주소를 만들 때 쓰는 것(기관 계정 주소). 직접 부를 때는 [`by_account`] 가 키의 계정에 맞는 주소로 바꿔 보낸다
pub const HOST: &str = "https://apihub-pub.kma.go.kr";
/// API허브의 두 주소 — 기관 계정 · 일반 계정. 키는 제 계정의 주소에서만 통한다(다른 쪽은 HTTP 401 `유효한 인증키가 아닙니다.`)
pub const BASES: [&str; 2] = [HOST, "https://apihub.kma.go.kr"];

/// 이 프로그램이 도는 동안 통한 것 — (키, [`BASES`] 차례)
static KNOWN: Mutex<Option<(String, usize)>> = Mutex::new(None);

fn known(key: &str) -> Option<usize> {
    let k = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    k.as_ref().filter(|(k, _)| k == key).map(|(_, i)| *i)
}

/// 이 키를 부를 주소 — 아직 모르면 기관 계정 주소
pub fn base_for(key: &str) -> &'static str {
    BASES[known(key).unwrap_or(0)]
}

/// 이 답이 '이 주소의 키가 아니다' 인가 — 한도 초과(403) · 활용신청 전은 키를 알아본 것이다
pub fn not_mine(status: u16, body: &[u8]) -> bool {
    status == 401 || (body.len() < 2048 && text(body).contains("유효한 인증키가 아"))
}

/// 기상청 직접 부르기 — API허브 주소면 키의 계정에 맞는 쪽으로. 한쪽이 '유효한 인증키가 아니다'라고 하면 다른 쪽에 한 번 더 묻고 통한 쪽을 기억한다.
/// `send(주소)` = 그 주소로 부르고 (상태, 몸) — 못 닿으면 Err(그때는 다른 쪽에 묻지 않는다: 키 탓이 아니다)
pub async fn by_account<F, Fut>(url: &str, key: &str, send: F) -> Result<Vec<u8>, String>
where
    F: Fn(String) -> Fut,
    Fut: Future<Output = Result<(u16, Vec<u8>), String>>,
{
    let done = |(st, b): (u16, Vec<u8>)| {
        if st >= 400 {
            Err(format!("HTTP {st}"))
        } else {
            Ok(b)
        }
    };
    let Some(rest) = BASES
        .iter()
        .find_map(|b| url.strip_prefix(b).filter(|r| r.starts_with('/')))
    else {
        return done(send(url.to_string()).await?);
    };
    let first = known(key).unwrap_or(0);
    let a = send(format!("{}{rest}", BASES[first])).await?;
    if !not_mine(a.0, &a.1) {
        return done(a);
    }
    match send(format!("{}{rest}", BASES[1 - first])).await {
        Ok(b) if !not_mine(b.0, &b.1) => {
            *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) =
                Some((key.to_string(), 1 - first));
            done(b)
        }
        _ => Err("기상청이 이 키를 받지 않음(HTTP 401) — 설정 › API 키를 확인하세요".into()),
    }
}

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

    /// 바로 끝나는 future 만 — 작은 실행기
    fn run<F: Future>(f: F) -> F::Output {
        let mut f = std::pin::pin!(f);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        loop {
            if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
        }
    }

    /// 기관 키 · 일반 키 어느 것이든 통하는 주소를 찾아 기억하고, 못 닿은 것 · 한도 초과로는 옮겨 가지 않는다
    #[test]
    fn 키의_계정에_맞는_주소로() {
        const BAD: &str = r#"{"result":{"status":401,"message":"유효한 인증키가 아닙니다."}}"#;
        let seen = std::cell::RefCell::new(Vec::new());
        // 답하는 쪽: agency-* 키는 기관 주소만, general-* 키는 일반 주소만
        let ask = |key: &'static str, over: bool, dead: bool| {
            let seen = &seen;
            move |u: String| {
                let general = u.starts_with("https://apihub.kma.go.kr/");
                seen.borrow_mut().push(general);
                std::future::ready(if dead {
                    Err("기상청에 닿지 않음".to_string())
                } else if key.starts_with("general") != general {
                    Ok((401, BAD.as_bytes().to_vec()))
                } else if over {
                    Ok((403, b"over".to_vec()))
                } else {
                    Ok((200, u.into_bytes()))
                })
            }
        };
        let u = format!("{HOST}/api/typ01/url/awsh.php?tm=1&authKey=K");
        let go = |key, over, dead| {
            seen.borrow_mut().clear();
            let r = run(by_account(&u, key, ask(key, over, dead)));
            (r, seen.borrow().clone())
        };
        // 기관 키 — 한 번에
        let (r, s) = go("agency-1", false, false);
        assert_eq!((r.unwrap(), s), (u.clone().into_bytes(), vec![false]));
        // 일반 키 — 처음만 두 번, 길 · 질의는 그대로
        let (r, s) = go("general-1", false, false);
        let want = u.replace("apihub-pub", "apihub").into_bytes();
        assert_eq!((r.unwrap(), s), (want, vec![false, true]));
        assert_eq!(base_for("general-1"), BASES[1]);
        assert_eq!(go("general-1", false, false).1, [true]);
        // 한도 초과 · 못 닿음은 키 탓이 아니다 — 다른 쪽에 묻지 않는다
        let (r, s) = go("general-1", true, false);
        assert_eq!((r.unwrap_err(), s), ("HTTP 403".into(), vec![true]));
        let (r, s) = go("general-1", false, true);
        assert!(r.unwrap_err().contains("닿지 않음") && s == [true]);
        // 처음 보는 일반 키인데 한도를 넘겼다 — 그래도 그 주소의 키인 것은 안다
        let (r, _) = go("general-2", true, false);
        assert_eq!(r.unwrap_err(), "HTTP 403");
        assert_eq!(base_for("general-2"), BASES[1]);
        // 키를 바꾸면 처음부터
        assert_eq!(base_for("agency-1"), HOST);
        // 둘 다 거부 — 키가 틀렸다. HTTP 200 에 401 을 담아 오는 답도 거부로 읽는다
        let e = run(by_account(&u, "x", |_| {
            std::future::ready(Ok((200, BAD.as_bytes().to_vec())))
        }));
        assert!(e.unwrap_err().contains("이 키를 받지 않음"));
        // API허브가 아닌 주소는 그대로 한 번
        let r = run(by_account("https://www.weather.go.kr/x", "k", |u| {
            std::future::ready(Ok((401, u.into_bytes())))
        }));
        assert_eq!(r.unwrap_err(), "HTTP 401");
    }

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
