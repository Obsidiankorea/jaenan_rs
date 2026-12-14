//! 라벨 누름틀 줄맞춤 시험 — `cargo run -p jaenan-hwpauto --example hwp_tidy -- <hwp·hwpx> <출력.hwp>`
//!
//! 누름틀마다 '문단 처음 ~ 값 앞' 글을 찍고, 라벨 누름틀(`(특보현황) ` 꼴)을 고쳐 출력에 hwp · pdf 로 저장한다.

use jaenan_hwpauto::{Format, Hwp, MSGBOX_AUTO_YES, tidy};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [src, out] = a.as_slice() else {
        eprintln!("쓰임: hwp_tidy <hwp·hwpx> <출력.hwp>");
        return ExitCode::from(2);
    };
    let (src, out) = (PathBuf::from(src), PathBuf::from(out));
    match run(&src, &out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("실패: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(src: &std::path::Path, out: &std::path::Path) -> jaenan_hwpauto::Result<()> {
    let hwp = Hwp::start(false)?;
    let _ = hwp.register_security_module();
    hwp.set_message_box_mode(MSGBOX_AUTO_YES)?;
    hwp.open(src)?;
    for name in hwp.field_list()? {
        hwp.move_to_field(&name, true, false)?;
        let head = hwp
            .run("MoveSelParaBegin")
            .and_then(|()| hwp.selected_text())
            .unwrap_or_else(|e| format!("<{e}>"));
        let _ = hwp.run("Cancel");
        let mark = if tidy::is_label_head(&head) {
            "라벨"
        } else {
            "    "
        };
        println!("{mark} {name:<16} {head:?}");
    }
    let done = tidy::label_fields(&hwp)?;
    println!("\n고친 라벨 누름틀: {done:?}");
    hwp.save_as(out, Some(Format::Hwp))?;
    hwp.save_as(&out.with_extension("pdf"), Some(Format::Pdf))?;
    println!("저장: {}", out.display());
    hwp.quit()
}
