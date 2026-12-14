//! 일일상황보고 원자료를 홈페이지에서 받기 — 경남소방 「소방활동상황보고」 게시판 · 행안부 「안전관리일일상황」 게시판.
//! 목록 → 그날 글 → 첨부 한글 파일. 여기는 글 읽기(주소 고르기)만 하고, 실제 받기는 부르는 쪽 연결(`get`)로 한다
//! (PC 앱은 직접 → 안 되면 보고서 서버 중계, 서버는 직접). 로그인 · 쿠키 없이 받힌다(2026-12 확인).

use std::future::Future;
use std::sync::LazyLock;

use chrono::{Datelike, NaiveDate};
use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Src {
    /// 경남소방 소방활동 일일상황보고(1쪽 상황처리현황 · 사건 · 사고)
    Fire,
    /// 행안부 국민 안전관리 일일상황(2쪽 예방활동)
    Mois,
}

impl Src {
    pub fn parse(s: &str) -> Option<Src> {
        match s {
            "fire" | "소방" => Some(Src::Fire),
            "mois" | "행안부" => Some(Src::Mois),
            _ => None,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Src::Fire => "fire",
            Src::Mois => "mois",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Src::Fire => "소방",
            Src::Mois => "행안부",
        }
    }
    fn host(self) -> &'static str {
        match self {
            Src::Fire => "https://www.gnfire.go.kr",
            Src::Mois => "https://www.mois.go.kr",
        }
    }
    /// 게시판 목록 n 쪽(1 부터)
    pub fn list_url(self, page: u32) -> String {
        match self {
            Src::Fire => format!(
                "{}/gnfire/na/ntt/selectNttList.do?mi=292&bbsId=1&currPage={page}",
                self.host()
            ),
            Src::Mois => format!(
                "{}/frt/bbs/type001/commonSelectBoardList.do?bbsId=BBSMSTR_000000000336&pageIndex={page}",
                self.host()
            ),
        }
    }
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .trim()
        .to_string()
}

/// 목록에서 읽은 일일 보고 글 — (해(행안부는 없음), 월, 일, 글 주소). 새 글부터(행안부 '_수정' 글이 원래 글보다 위에 있다)
pub fn posts(src: Src, list: &str) -> Vec<(Option<i32>, u32, u32, String)> {
    match src {
        Src::Fire => {
            // <a href="/gnfire/na/ntt/selectNttInfo.do?nttSn=107992">\n2026. 12. 12.(토) 소방활동상황보고</a>
            static A: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(r#"href="(/gnfire/na/ntt/selectNttInfo\.do\?nttSn=\d+)"\s*>\s*([^<]+)<"#)
                    .unwrap()
            });
            static T: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(r"(\d{4})\.\s*(\d{1,2})\.\s*(\d{1,2})\.\s*\(.\)\s*소방활동").unwrap()
            });
            A.captures_iter(list)
                .filter_map(|c| {
                    let t = T.captures(&c[2])?;
                    Some((
                        Some(t[1].parse().ok()?),
                        t[2].parse().ok()?,
                        t[3].parse().ok()?,
                        format!("{}{}&mi=292&bbsId=1", src.host(), &c[1]),
                    ))
                })
                .collect()
        }
        Src::Mois => {
            // nttId=131663" onClick="…">국민안전관리 일일상황보고서(12.11, 06시)
            static A: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(r#"nttId=(\d+)"[^>]*>\s*([^<]*일일상황[^<]*)<"#).unwrap()
            });
            // 괄호가 빠진 제목도 있다 — '일일상황보고서12.13, 06시)' (26.12.13)
            static T: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(r"(?:\(|보고서\s*)(\d{1,2})\.\s*(\d{1,2})\s*,\s*0?6\s*시").unwrap()
            });
            // 제목을 못 읽으면 그 줄의 등록일(2026.12.13.)로 — 지금까지 등록일은 늘 제목 날짜와 같았다
            static D: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(r"(\d{4})\.(\d{2})\.(\d{2})\.").unwrap());
            let hits: Vec<_> = A.captures_iter(list).collect();
            hits.iter()
                .enumerate()
                .filter_map(|(i, c)| {
                    let end = c.get(0)?.end();
                    let next = hits.get(i + 1).and_then(|n| n.get(0)).map_or(list.len(), |m| m.start());
                    let (y, m, d) = match T.captures(&c[2]) {
                        Some(t) => (None, t[1].parse().ok()?, t[2].parse().ok()?),
                        None => {
                            let t = D.captures(&list[end..next])?;
                            (Some(t[1].parse().ok()?), t[2].parse().ok()?, t[3].parse().ok()?)
                        }
                    };
                    Some((
                        y,
                        m,
                        d,
                        format!(
                            "{}/frt/bbs/type001/commonSelectBoardArticle.do?bbsId=BBSMSTR_000000000336&nttId={}",
                            src.host(),
                            &c[1]
                        ),
                    ))
                })
                .collect()
        }
    }
}

/// 목록에서 그날(보고일) 글 주소
pub fn post_url(src: Src, list: &str, day: NaiveDate) -> Option<String> {
    posts(src, list)
        .into_iter()
        .find(|(y, m, d, _)| {
            y.is_none_or(|y| y == day.year()) && *m == day.month() && *d == day.day()
        })
        .map(|x| x.3)
}

/// 글에서 첫 한글 첨부(hwpx 를 hwp 보다 먼저) — (받을 주소, 파일 이름)
pub fn file_url(src: Src, post: &str) -> Option<(String, String)> {
    static FIRE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"href="(/common/nttFileDownload\.do\?fileKey=\w+)"[^>]*>\s*(?:<[^>]+>\s*)*([^<&]+?\.hwpx?)(?:\s|&|<)"#)
            .unwrap()
    });
    static MOIS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"href="(/cmm/fms/FileDown\.do\?atchFileId=[^"]+)"[^>]*>\s*(?:<[^>]+>\s*)*([^<&]+?\.hwpx?)(?:\s|&|<)"#)
            .unwrap()
    });
    let re = match src {
        Src::Fire => &FIRE,
        Src::Mois => &MOIS,
    };
    let all: Vec<(String, String)> = re
        .captures_iter(post)
        .map(|c| {
            (
                format!("{}{}", src.host(), unescape(&c[1])),
                unescape(&c[2]),
            )
        })
        .collect();
    all.iter()
        .find(|(_, n)| n.to_lowercase().ends_with(".hwpx"))
        .or(all.first())
        .cloned()
}

/// 받은 파일 이름에 쓸 수 없는 글자 걷기
/// 받아 둔 · 고른 파일이 그날(보고일) 것인가 — 소방 '(12. 11.' · 행안부 '261211' 이름(PC · 서버 같이)
pub fn for_day(src: Src, path: &str, d: NaiveDate) -> bool {
    let n = std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    // 서버에 받아 둔 이름은 'fire__…' · 'mois__…'
    let n = n.split_once("__").map(|(_, b)| b.to_string()).unwrap_or(n);
    !n.is_empty()
        && match src {
            Src::Fire => {
                n.contains(&format!("({:02}. {:02}.", d.month(), d.day()))
                    || n.contains(&format!("({}. {}.", d.month(), d.day()))
            }
            Src::Mois => n.trim().starts_with(&d.format("%y%m%d").to_string()),
        }
}

pub fn safe_name(n: &str) -> String {
    n.chars()
        .map(|c| {
            if "\\/:*?\"<>|".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// 그날 원자료 받기 — 목록 1 · 2 쪽에서 글을 찾고 첨부를 받는다. `get(주소)` 는 몸통 바이트
pub async fn fetch<F, Fut>(src: Src, day: NaiveDate, get: F) -> Result<(String, Vec<u8>), String>
where
    F: Fn(String) -> Fut,
    Fut: Future<Output = Result<Vec<u8>, String>>,
{
    let (mut post, mut seen) = (None, 0);
    for page in 1..=2 {
        let list = String::from_utf8_lossy(&get(src.list_url(page)).await?).to_string();
        seen += posts(src, &list).len();
        if let Some(u) = post_url(src, &list, day) {
            post = Some(u);
            break;
        }
    }
    // 목록에서 보고 글을 하나도 못 읽었으면 '아직 없음'이 아니다 — 게시판 꼴이 바뀌었거나 막힘(차단 안내 쪽) → 다른 길(보고서 서버)로
    if post.is_none() && seen == 0 {
        return Err(format!(
            "{} 게시판 목록에서 보고 글을 하나도 읽지 못했습니다(게시판 꼴이 바뀌었거나 막힘)",
            src.name()
        ));
    }
    let post = post.ok_or_else(|| {
        format!(
            "{} 게시판에 {} 글이 아직 없습니다(보통 06시 조금 넘어 올라옵니다)",
            src.name(),
            day.format("%m.%d")
        )
    })?;
    let page = get(post).await?;
    let (url, name) = file_url(src, &String::from_utf8_lossy(&page))
        .ok_or_else(|| format!("{} 글에 한글 첨부가 없습니다", src.name()))?;
    let b = get(url).await?;
    // hwpx(zip) 'PK' · hwp(OLE) 'D0 CF 11 E0' — 아니면 오류 쪽(HTML)을 받은 것
    if !(b.starts_with(b"PK") || b.starts_with(&[0xD0, 0xCF, 0x11, 0xE0])) {
        return Err(format!("{} 첨부가 한글 파일이 아닙니다", src.name()));
    }
    Ok((safe_name(&name), b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 목록을_못_읽으면_아직_없음이_아니다() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        let run = |body: &'static str| {
            let f = fetch(Src::Fire, day, move |_u: String| async move {
                Ok(body.as_bytes().to_vec())
            });
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            match std::pin::pin!(f).poll(&mut cx) {
                std::task::Poll::Ready(r) => r.unwrap_err(),
                _ => panic!("기다리지 않는다"),
            }
        };
        assert!(
            run(FIRE_LIST).contains("아직 없습니다"),
            "목록은 읽었는데 그날 글이 없음"
        );
        let e = run("<html>접속이 차단되었습니다</html>");
        assert!(
            !e.contains("아직 없습니다") && e.contains("읽지 못했습니다"),
            "{e}"
        );
    }

    const FIRE_LIST: &str = r#"<td class="ta_l" ><a href="/gnfire/na/ntt/selectNttInfo.do?nttSn=107992">
		2026. 12. 12.(토) 소방활동상황보고</a></td>
		<td class="ta_l" ><a href="/gnfire/na/ntt/selectNttInfo.do?nttSn=107981">
		2026. 12. 11.(금) 소방활동상황보고</a></td>"#;
    const FIRE_POST: &str = r#"<li><a href="/common/nttFileDownload.do?fileKey=4ca4b7cb8a22c7340f665b16b9e8003d">소방활동 일일상황보고(12. 12. 토. 06시 기준).hwpx
		</a></li>"#;
    const MOIS_LIST: &str = r#"<a href="?nttId=131697" onClick="javascript:fn_egov_inqire_notice('131697', 'BBSMSTR_000000000336'); return false;">국민안전관리 일일상황보고서12.13, 06시)</a>
<a href="?nttId=131694" onClick="javascript:fn_egov_inqire_notice('131694', 'BBSMSTR_000000000336'); return false;">국민안전관리 일일상황보고서(12.12, 06시)</a>
<a href="?nttId=131556" onClick="javascript:fn_egov_inqire_notice('131556', 'BBSMSTR_000000000336'); return false;">국민안전관리 일일상황보고서(12.8, 06시)_수정</a>
<a href="?nttId=131555" onClick="javascript:fn_egov_inqire_notice('131555', 'BBSMSTR_000000000336'); return false;">국민안전관리 일일상황보고서(12.8, 06시)</a>
<a href="?nttId=131500">국민안전관리 일일상황보고서 6시</a></td><td>상황담당관</td><td>
	2026.12.05.</td>"#;
    const MOIS_POST: &str = r#"<a href="/cmm/fms/FileDown.do?atchFileId=FILE_00151369L-qx_lQ&amp;fileSn=1">
	<img src="/images/board/icon_file.gif" alt="첨부파일" />
	261211 국민 안전관리 일일상황(06시)_최종.pdf
</a>
<a href="/cmm/fms/FileDown.do?atchFileId=FILE_00151369L-qx_lQ&amp;fileSn=0">
	<img src="/images/board/icon_file.gif" alt="첨부파일" />
	261211 국민 안전관리 일일상황(06시)_최종.hwpx
</a>"#;

    fn d(m: u32, x: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, x).unwrap()
    }

    #[test]
    fn 소방_글과_첨부() {
        assert_eq!(
            post_url(Src::Fire, FIRE_LIST, d(12, 11)).unwrap(),
            "https://www.gnfire.go.kr/gnfire/na/ntt/selectNttInfo.do?nttSn=107981&mi=292&bbsId=1"
        );
        assert_eq!(post_url(Src::Fire, FIRE_LIST, d(12, 10)), None);
        let (u, n) = file_url(Src::Fire, FIRE_POST).unwrap();
        assert!(
            u.ends_with("fileKey=4ca4b7cb8a22c7340f665b16b9e8003d"),
            "{u}"
        );
        assert_eq!(n, "소방활동 일일상황보고(12. 12. 토. 06시 기준).hwpx");
    }

    #[test]
    fn 행안부_글은_수정본_먼저_첨부는_hwpx() {
        assert!(
            post_url(Src::Mois, MOIS_LIST, d(12, 8))
                .unwrap()
                .ends_with("nttId=131556")
        );
        assert!(
            post_url(Src::Mois, MOIS_LIST, d(12, 12))
                .unwrap()
                .ends_with("nttId=131694")
        );
        assert!(
            post_url(Src::Mois, MOIS_LIST, d(12, 13))
                .unwrap()
                .ends_with("nttId=131697"),
            "괄호 빠진 제목"
        );
        assert!(
            post_url(Src::Mois, MOIS_LIST, d(12, 5))
                .unwrap()
                .ends_with("nttId=131500"),
            "제목을 못 읽으면 등록일"
        );
        assert_eq!(post_url(Src::Mois, MOIS_LIST, d(12, 1)), None);
        let (u, n) = file_url(Src::Mois, MOIS_POST).unwrap();
        assert!(
            u.ends_with("atchFileId=FILE_00151369L-qx_lQ&fileSn=0"),
            "{u}"
        );
        assert_eq!(n, "261211 국민 안전관리 일일상황(06시)_최종.hwpx");
    }

    #[test]
    fn 받기_차례() {
        let got = std::sync::Mutex::new(vec![]);
        let get = |u: String| {
            got.lock().unwrap().push(u.clone());
            async move {
                Ok(if u.contains("selectNttList") {
                    FIRE_LIST.as_bytes().to_vec()
                } else if u.contains("selectNttInfo") {
                    FIRE_POST.as_bytes().to_vec()
                } else {
                    b"PK\x03\x04rest".to_vec()
                })
            }
        };
        let fut = fetch(Src::Fire, d(12, 12), get);
        let (n, b) = futures_lite_block(fut).unwrap();
        assert!(n.ends_with(".hwpx") && b.starts_with(b"PK"));
        assert_eq!(got.lock().unwrap().len(), 3);
        // 없는 날 — 1 · 2 쪽 보고 오류
        let r = futures_lite_block(fetch(Src::Fire, d(11, 1), |_u: String| async {
            Ok(FIRE_LIST.as_bytes().to_vec())
        }));
        assert!(r.unwrap_err().contains("아직 없습니다"));
    }

    /// 시험용 아주 작은 block_on(새 상자 없이) — 여기 future 는 기다리는 일이 없다
    fn futures_lite_block<T>(f: impl Future<Output = T>) -> T {
        use std::task::{Context, Poll, Waker};
        let mut cx = Context::from_waker(Waker::noop());
        let mut f = std::pin::pin!(f);
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
        }
    }
}
