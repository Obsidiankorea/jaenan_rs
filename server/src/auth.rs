//! 토큰 인증 · 키 가리기 — 파이썬 `server/app.py` `_허락` · `가리기` 그대로.
//!
//! - `Authorization: Bearer <토큰>` 또는 `?token=<토큰>`. 토큰이 없으면(파일 없음) `/health` 말고는 모두 막는다.
//! - 견주기는 시간이 일정하게(길이가 달라도 끝까지) — 시간 차로 토큰을 맞히지 못하게.
//! - 토큰은 로그에 찍지 않는다.

use axum::http::HeaderMap;

/// 길이와 상관없이 끝까지 견준다
pub fn same(a: &[u8], b: &[u8]) -> bool {
    let n = a.len().max(b.len());
    let mut diff = (a.len() ^ b.len()) as u8 | u8::from(a.len() != b.len());
    for i in 0..n {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0
}

/// 헤더 또는 `?token=` 이 서버 토큰과 같은가
pub fn allowed(token: &str, headers: &HeaderMap, query_token: Option<&str>) -> bool {
    if token.is_empty() {
        return false;
    }
    let h = headers
        .get("authorization")
        .map(|v| v.as_bytes())
        .unwrap_or(b"");
    let want = format!("Bearer {token}");
    let a = same(h, want.as_bytes());
    let b = same(query_token.unwrap_or("").as_bytes(), token.as_bytes());
    a | b
}

fn is_key_char(c: char) -> bool {
    !(c == '&' || c.is_whitespace() || c == '\'' || c == '"')
}

/// 로그 · 응답 글에서 키를 가린다 — `authKey=` · `serviceKey=` · `token=`(`%3D` 도), 텔레그램 `/bot…` 자리 · 봇 토큰 모양, 그리고 아는 값들
pub fn mask(s: &str, secrets: &[String]) -> String {
    let mut out = mask_params(s);
    out = mask_bot_path(&out);
    out = mask_bot_token(&out);
    for k in secrets.iter().filter(|k| k.len() >= 8) {
        out = out.replace(k.as_str(), "***");
    }
    out
}

fn mask_params(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    'outer: while i < s.len() {
        for name in ["authkey", "servicekey", "token"] {
            if lower[i..].starts_with(name) && s.is_char_boundary(i + name.len()) {
                let after = i + name.len();
                let sep = if s[after..].starts_with('=') {
                    1
                } else if lower[after..].starts_with("%3d") {
                    3
                } else {
                    0
                };
                if sep > 0 {
                    let vstart = after + sep;
                    let vlen: usize = s[vstart..]
                        .chars()
                        .take_while(|c| is_key_char(*c))
                        .map(char::len_utf8)
                        .sum();
                    if vlen > 0 {
                        out.push_str(&s[i..vstart]);
                        out.push_str("***");
                        i = vstart + vlen;
                        continue 'outer;
                    }
                }
            }
        }
        let c = s[i..].chars().next().unwrap_or(' ');
        out.push(c);
        i += c.len_utf8();
    }
    out
}

fn mask_bot_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find("/bot") {
        out.push_str(&rest[..p]);
        let tail = &rest[p + 4..];
        let n: usize = tail
            .chars()
            .take_while(|c| !(*c == '/' || c.is_whitespace() || *c == '\'' || *c == '"'))
            .map(char::len_utf8)
            .sum();
        out.push_str("/bot***");
        rest = &tail[n..];
    }
    out.push_str(rest);
    out
}

/// `\d{6,12}:[A-Za-z0-9_-]{30,}` 꼴(텔레그램 봇 토큰)
fn mask_bot_token(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut last = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_digit()) {
            let d = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
            if (6..=12).contains(&d) && b.get(i + d) == Some(&b':') {
                let t = b[i + d + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_alphanumeric() || **c == b'_' || **c == b'-')
                    .count();
                if t >= 30 {
                    out.push_str(&s[last..i]);
                    out.push_str("***");
                    i += d + 1 + t;
                    last = i;
                    continue;
                }
            }
            i += d;
            continue;
        }
        i += 1;
    }
    out.push_str(&s[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares() {
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd"));
        assert!(!same(b"abc", b"abcd"));
        assert!(!same(b"", b"a"));
        assert!(same(b"", b""));
    }

    #[test]
    fn header_or_query() {
        let mut h = HeaderMap::new();
        assert!(!allowed("", &h, Some("")));
        assert!(!allowed("tok", &h, None));
        assert!(allowed("tok", &h, Some("tok")));
        h.insert("authorization", "Bearer tok".parse().unwrap());
        assert!(allowed("tok", &h, None));
        h.insert("authorization", "Bearer tok2".parse().unwrap());
        assert!(!allowed("tok", &h, Some("x")));
    }

    #[test]
    fn masks_keys() {
        let s = mask(
            "GET https://apihub-pub.kma.go.kr/x?tm=1&authKey=ABCDEF&b=2 token%3Dzz serviceKey=q",
            &[],
        );
        assert_eq!(
            s,
            "GET https://apihub-pub.kma.go.kr/x?tm=1&authKey=***&b=2 token%3D*** serviceKey=***"
        );
        assert_eq!(
            mask("https://api.telegram.org/bot123:abc/sendMessage", &[]),
            "https://api.telegram.org/bot***/sendMessage"
        );
        let tok = format!("x 123456789:{} y", "A".repeat(35));
        assert_eq!(mask(&tok, &[]), "x *** y");
        assert_eq!(
            mask("열쇠 supersecret1 끝", &["supersecret1".into()]),
            "열쇠 *** 끝"
        );
        assert_eq!(mask("한글 그대로 authKey=", &[]), "한글 그대로 authKey=");
    }
}
