//! 한글 연결 시험 — 띄우기 → 보안 모듈 → 열기 → hwp · pdf 저장 → 끄기를 단계마다 재며 돈다.
//! `examples/hwp_probe.rs` 와 앱 설정의 [한글 연결 시험] 단추가 같이 쓴다.

use crate::{Format, Hwp, MSGBOX_AUTO_YES};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// 한 단계의 결과
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub name: &'static str,
    pub ok: bool,
    /// 성공이면 덧붙임(판 · 쪽 수 · 저장 경로), 실패면 오류 문구
    pub msg: String,
    pub ms: u128,
}

fn timed<T>(
    steps: &mut Vec<Step>,
    name: &'static str,
    f: impl FnOnce() -> crate::Result<T>,
    show: impl FnOnce(&T) -> String,
) -> Option<T> {
    let t = Instant::now();
    let r = f();
    let ms = t.elapsed().as_millis();
    let (ok, msg, v) = match r {
        Ok(v) => (true, show(&v), Some(v)),
        Err(e) => (false, e.to_string(), None),
    };
    steps.push(Step { name, ok, msg, ms });
    v
}

/// `src`(hwp · hwpx — 확장자가 다르면 hwpx 로 보고 `out_dir` 에 복사해 연다)를 열어
/// `out_dir/<이름>.hwp` · `.pdf` 로 저장한다. 실패한 단계가 있어도 끄기까지는 해 본다.
pub fn probe(
    src: &Path,
    out_dir: &Path,
    visible: bool,
    on_start: impl FnOnce(&[u32]),
) -> Vec<Step> {
    let mut steps = Vec::new();
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "probe".into());

    timed(
        &mut steps,
        "설치 확인",
        || {
            if crate::installed() {
                Ok(())
            } else {
                Err(crate::Error::NotInstalled)
            }
        },
        |_| "HWPFrame.HwpObject 등록됨".into(),
    );

    let input = timed(
        &mut steps,
        "견본 준비",
        || prepare(src, out_dir, &stem),
        |p| p.display().to_string(),
    );

    let Some(hwp) = timed(
        &mut steps,
        "한글 띄우기",
        || Hwp::start(visible),
        |_| String::new(),
    ) else {
        return steps;
    };
    on_start(hwp.pids());
    timed(&mut steps, "한글 판", || hwp.version(), String::clone);
    timed(
        &mut steps,
        "보안 모듈 등록",
        || hwp.register_security_module(),
        |_| crate::SECURITY_MODULE.into(),
    );
    timed(
        &mut steps,
        "메시지 상자 자동 응답",
        || hwp.set_message_box_mode(MSGBOX_AUTO_YES),
        |_| String::new(),
    );
    let opened = input
        .is_some_and(|p| timed(&mut steps, "열기", || hwp.open(&p), |_| String::new()).is_some());
    if opened {
        timed(
            &mut steps,
            "쪽 수",
            || hwp.page_count(),
            |n| format!("{n}쪽"),
        );
        for (name, fmt, ext) in [
            ("hwp 저장", Format::Hwp, "hwp"),
            ("pdf 저장", Format::Pdf, "pdf"),
        ] {
            let out = out_dir.join(format!("{stem}.{ext}"));
            timed(
                &mut steps,
                name,
                || {
                    let _ = std::fs::remove_file(&out);
                    hwp.save_as(&out, Some(fmt))?;
                    file_size(&out)
                },
                |n| format!("{} ({n} B)", out.display()),
            );
        }
    }
    timed(&mut steps, "끄기", || hwp.quit(), |_| String::new());
    steps
}

/// 다시 조판 — rhwp 가 만든 `src`(hwp · hwpx)를 한글로 열어 쪽을 다시 짜고 `dst` 에 hwp 로 저장한다.
/// 성공은 마지막 [`Step`] 들 중 "hwp 저장" 이 ok 인지로 본다([`saved`]).
pub fn relayout(src: &Path, dst: &Path, on_start: impl FnOnce(&[u32])) -> Vec<Step> {
    let mut steps = Vec::new();
    let Some(hwp) = timed(
        &mut steps,
        "한글 띄우기",
        || Hwp::start(false),
        |_| String::new(),
    ) else {
        return steps;
    };
    on_start(hwp.pids());
    timed(
        &mut steps,
        "보안 모듈 등록",
        || hwp.register_security_module(),
        |_| String::new(),
    );
    timed(
        &mut steps,
        "메시지 상자 자동 응답",
        || hwp.set_message_box_mode(MSGBOX_AUTO_YES),
        |_| String::new(),
    );
    if timed(&mut steps, "열기", || hwp.open(src), |_| String::new()).is_some() {
        // 공문서 줄맞춤(tidy.rs) — 실패해도 저장은 한다
        timed(
            &mut steps,
            "줄맞춤",
            || crate::tidy::label_fields(&hwp),
            |v| {
                v.iter()
                    .map(|n| n.split("{{").next().unwrap_or(n))
                    .collect::<Vec<_>>()
                    .join(" · ")
            },
        );
        timed(
            &mut steps,
            "쪽 수",
            || hwp.page_count(),
            |n| format!("{n}쪽"),
        );
        timed(
            &mut steps,
            "hwp 저장",
            || {
                let _ = std::fs::remove_file(dst);
                hwp.save_as(dst, Some(Format::Hwp))?;
                file_size(dst)
            },
            |n| format!("{n} B"),
        );
    }
    timed(&mut steps, "끄기", || hwp.quit(), |_| String::new());
    steps
}

/// [`relayout`] 이 저장까지 했나
pub fn saved(steps: &[Step]) -> bool {
    steps.iter().any(|s| s.name == "hwp 저장" && s.ok)
}

/// 열 파일 — hwp · hwpx 는 그대로, 그 밖(.template 등 속이 hwpx)은 out_dir 에 .hwpx 로 복사
fn prepare(src: &Path, out_dir: &Path, stem: &str) -> crate::Result<PathBuf> {
    let io = |what: &str, e: std::io::Error| crate::Error::Com {
        what: what.into(),
        msg: e.to_string(),
    };
    std::fs::create_dir_all(out_dir).map_err(|e| io("출력 폴더", e))?;
    if !src.is_file() {
        return Err(crate::Error::Com {
            what: "견본".into(),
            msg: format!("{} 이 없습니다", src.display()),
        });
    }
    match Format::from_path(src) {
        Some(Format::Hwp | Format::Hwpx) => Ok(src.to_path_buf()),
        _ => {
            let dst = out_dir.join(format!("{stem}_in.hwpx"));
            std::fs::copy(src, &dst).map_err(|e| io("견본 복사", e))?;
            Ok(dst)
        }
    }
}

fn file_size(p: &Path) -> crate::Result<u64> {
    std::fs::metadata(p)
        .map(|m| m.len())
        .map_err(|e| crate::Error::Com {
            what: "저장한 파일".into(),
            msg: format!("{} — {e}", p.display()),
        })
}

/// 사람이 읽는 표 — 예제 · 로그용
pub fn render(steps: &[Step]) -> String {
    steps
        .iter()
        .map(|s| {
            format!(
                "{} {:<14} {:>6} ms  {}",
                if s.ok { "✔" } else { "✘" },
                s.name,
                s.ms,
                s.msg
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_copies_template_as_hwpx() {
        let dir = std::env::temp_dir().join(format!("hwpauto_prep_{}", std::process::id()));
        let src = dir.join("a.template");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&src, b"PK").unwrap();
        let p = prepare(&src, &dir.join("out"), "a").unwrap();
        assert_eq!(p.extension().unwrap(), "hwpx");
        assert!(p.is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn render_marks_ok_and_fail() {
        let s = render(&[
            Step {
                name: "열기",
                ok: true,
                msg: String::new(),
                ms: 5,
            },
            Step {
                name: "끄기",
                ok: false,
                msg: "x".into(),
                ms: 1,
            },
        ]);
        assert!(s.starts_with("✔ 열기"));
        assert!(s.contains("✘ 끄기"));
    }

    /// 실제 한글로 서식(hwpx)을 다시 조판해 hwp 로 — 손으로만: `cargo test -p jaenan-hwpauto -- --ignored`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_relayout_template_to_hwp() {
        let dir = std::env::temp_dir().join(format!("hwpauto_relayout_{}", std::process::id()));
        let tpl = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../template/서버/풍수해/02_상황판단회의.template");
        let src = prepare(&tpl, &dir, "t").expect("견본");
        let dst = dir.join("t.hwp");
        let mut seen = vec![];
        let steps = relayout(&src, &dst, |p| seen = p.to_vec());
        assert!(saved(&steps), "{}", render(&steps));
        assert!(!seen.is_empty(), "띄운 Hwp.exe PID 를 알아야 한다");
        assert!(dst.metadata().expect("저장한 파일").len() > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
