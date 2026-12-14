//! 한글 연결 시험 — `cargo run -p jaenan-hwpauto --example hwp_probe -- <hwpx 경로> [--visible] [--out 폴더]`
//!
//! 띄우기 → 보안 모듈 → 열기 → hwp · pdf 저장 → 끄기. 단계마다 성공 · 실패, 오류 문구, 걸린 시간을 찍는다.
//! 경로를 안 주면 `template/서버/풍수해/02_상황판단회의.template`(속은 hwpx).

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut src = None;
    let mut out = std::env::temp_dir().join("hwp_probe");
    let mut visible = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--visible" => visible = true,
            "--out" => match args.next() {
                Some(d) => out = PathBuf::from(d),
                None => {
                    eprintln!("--out 뒤에 폴더를 주세요");
                    return ExitCode::from(2);
                }
            },
            _ => src = Some(PathBuf::from(a)),
        }
    }
    let src = src.unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../template/서버/풍수해/02_상황판단회의.template")
    });
    println!("견본: {}\n출력: {}\n", src.display(), out.display());
    let steps = jaenan_hwpauto::probe::probe(&src, &out, visible, |_| {});
    println!("{}", jaenan_hwpauto::probe::render(&steps));
    let total: u128 = steps.iter().map(|s| s.ms).sum();
    let ok = steps.iter().all(|s| s.ok);
    println!(
        "\n{} — 모두 {total} ms",
        if ok { "성공" } else { "실패 있음" }
    );
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
