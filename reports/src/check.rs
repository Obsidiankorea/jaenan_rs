//! 내보내기 전 점검 — 만든 한글 문서에 사람이 채우거나 확인할 칸이 남았나 센다. 막지 않는다(알리기만).
//!
//! 자료를 못 받은 칸('… 받지 못함' · '조회 실패' · '미확인')과 채우다 남은 자리표('{오늘}' · '(표_…)')를 글만 보고 찾는다.
//! 서식에 처음부터 있던 문단은 뺀다. 담당자가 늘 쓰는 칸('(작성)')도 세지 않는다 — 자료가 다 온 날에는 0 이어야
//! 숫자가 뜰 때 본다(호우 대처 보고가 만들 때마다 '확인할 칸 4' 였다, 2026-12-27).

use crate::{template_of, tpl};
use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

/// 사람이 볼 칸에 적어 두는 말 — 보고서들이 이 낱말 가운데 하나를 꼭 넣는다
const WORDS: [&str; 3] = ["받지 못", "조회 실패", "미확인"];
/// 문안에 남은 빈 이름. 일일상황보고는 세지 않는다 — 소방 · 행안부 원문이 상호 · 이름을 이렇게 가려서 준다
const BLANK_NAME: &str = "○○";

/// 채우다 남은 자리표 — 서식에 있던 그대로 남아도 센다
static SLOT: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\{[^{}\s]{1,20}\}|\(표_[^()]*\)").unwrap());

/// 확인할 칸의 글(문단마다 하나) — `job` 은 작업 이름([`template_of`]). 문서를 못 읽으면 빈 목록(세기가 실패해도 보고서는 나간다)
pub fn leftovers(root: &Path, job: &str, out: &Path) -> Vec<String> {
    std::panic::catch_unwind(|| {
        let lines = |p: &Path| jaenan_hwp::Doc::open_path(p).map(|d| d.all_lines());
        let tpl: HashSet<String> = template_of(job)
            .and_then(|rel| lines(&tpl(root, rel)).ok())
            .into_iter()
            .flatten()
            .map(|l| l.trim().to_string())
            .collect();
        lines(out)
            .unwrap_or_default()
            .into_iter()
            .map(|l| l.trim().to_string())
            .filter(|l| {
                SLOT.is_match(l)
                    || (!tpl.contains(l)
                        && (WORDS.iter().any(|w| l.contains(w))
                            || (job != "daily" && l.contains(BLANK_NAME))))
            })
            .collect()
    })
    .unwrap_or_default()
}

/// 만든 파일들 가운데 한글 문서와 글(카톡보고 txt) — 확인할 칸의 글을 모두
pub fn leftovers_in<P: AsRef<Path>>(root: &Path, job: &str, files: &[P]) -> Vec<String> {
    let ext = |f: &Path| f.extension().and_then(|x| x.to_str()).map(String::from);
    files
        .iter()
        .map(|f| f.as_ref())
        .flat_map(|f| match ext(f).as_deref() {
            Some("hwp" | "hwpx") => leftovers(root, job, f),
            Some("txt") => std::fs::read_to_string(f)
                .unwrap_or_default()
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| WORDS.iter().any(|w| l.contains(w)))
                .collect(),
            _ => vec![],
        })
        .collect()
}

/// 로그 한 줄 — '[점검] 확인할 칸 2 — 「특보 조회 실패 — …」 · 「미확인」'. 없으면 None
pub fn line(left: &[String]) -> Option<String> {
    let short = |s: &String| {
        // 머리 기호(한글 전용 글자)는 로그에서 네모로 깨진다
        let t: String = s
            .replace(
                |c: char| matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..),
                "",
            )
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        match t.char_indices().nth(40) {
            Some((i, _)) => format!("「{}…」", &t[..i]),
            None => format!("「{t}」"),
        }
    };
    (!left.is_empty()).then(|| {
        format!(
            "[점검] 확인할 칸 {} — {}",
            left.len(),
            left.iter().map(short).collect::<Vec<_>>().join(" · ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use jaenan_hwp::Doc;

    const JOBS: [&str; 14] = [
        "weather",
        "daily",
        "report",
        "nature",
        "meeting",
        "outlook",
        "typhoon",
        "typhoon_meeting",
        "rainfc",
        "winter",
        "winter5",
        "cold",
        "respond",
        "snow",
    ];

    fn root() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    /// 서식을 열어 고친 문서
    fn made(job: &str, f: impl FnOnce(&mut Doc)) -> std::path::PathBuf {
        let mut d = Doc::open_path(root().join(template_of(job).unwrap())).unwrap();
        f(&mut d);
        let out =
            std::env::temp_dir().join(format!("jaenan_check_{job}_{}.hwpx", std::process::id()));
        std::fs::write(&out, d.export_hwpx().unwrap()).unwrap();
        out
    }

    /// 서식에 원래 있는 말은 세지 않는다 — 자리표가 있는 것은 긴급상황보고 서식뿐
    #[test]
    fn 서식에_있던_글은_빼고_센다() {
        for job in JOBS {
            let v = leftovers(&root(), job, &root().join(template_of(job).unwrap()));
            assert_eq!(v.is_empty(), job != "report", "{job}: {v:?}");
        }
    }

    #[test]
    fn 못_받은_칸만_센다() {
        let out = made("winter", |d| {
            let mut n = d.field_names().into_iter();
            let (a, b) = (n.next().unwrap(), n.next().unwrap());
            assert!(
                d.fill(&a, "단기예보 기온을 받지 못함 — 직접 확인").unwrap() > 0
                    && d.fill(&b, "(도) (작성)").unwrap() > 0
            );
        });
        let v = leftovers_in(&root(), "winter", &[&out]);
        let _ = std::fs::remove_file(&out);
        assert!(
            !v.is_empty() && v.iter().all(|l| l.contains("받지 못함")),
            "{v:?}"
        );
        let l = line(&v[..1]).unwrap();
        assert!(l.starts_with("[점검] 확인할 칸 1 — 「"), "{l}");
        assert!(line(&[]).is_none());
    }

    /// 일일상황보고의 '○○' 는 원문이 가린 상호 · 이름이다
    #[test]
    fn 가린_이름은_일일상황보고에서_세지_않는다() {
        let put = |d: &mut Doc| {
            let n = d.field_names().into_iter().next().unwrap();
            d.fill(&n, "『○○○○(철강제조)』 화재").unwrap();
        };
        let out = made("daily", put);
        assert!(leftovers(&root(), "daily", &out).is_empty());
        let _ = std::fs::remove_file(&out);
        let out = made("meeting", put);
        assert!(!leftovers(&root(), "meeting", &out).is_empty());
        let _ = std::fs::remove_file(&out);
    }

    /// 카톡보고는 글 파일이다 — 줄마다 본다
    #[test]
    fn 카톡_글도_센다() {
        let out = std::env::temp_dir().join(format!("jaenan_check_{}.txt", std::process::id()));
        std::fs::write(
            &out,
            "\u{feff}▶ 특보상황\r\n - (특보 조회 실패 — 날씨누리에서 확인)\r\n▶ 시군별 아침기온(°C) : 창원 3.0\r\n",
        )
        .unwrap();
        let v = leftovers_in(&root(), "kakao", &[&out]);
        let _ = std::fs::remove_file(&out);
        assert_eq!(v, vec!["- (특보 조회 실패 — 날씨누리에서 확인)"]);
    }

    /// 읽지 못하는 파일 · 한글 문서가 아닌 것 — 조용히 0
    #[test]
    fn 못_읽어도_멈추지_않는다() {
        let out =
            std::env::temp_dir().join(format!("jaenan_check_bad_{}.hwpx", std::process::id()));
        std::fs::write(&out, b"not a document").unwrap();
        assert!(leftovers_in(&root(), "winter", &[&out]).is_empty());
        let _ = std::fs::remove_file(&out);
        assert!(leftovers_in(&root(), "rain", &["강수.png"]).is_empty());
    }
}
