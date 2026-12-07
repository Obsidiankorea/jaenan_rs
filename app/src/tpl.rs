//! [서식 변경] — 보고서 서식을 직접 고친다.
//!
//! - 누르면 실린 서식(`template/서버/…`)을 앱 폴더 `내 서식\<이름>.hwp(x)` 로 베껴 기본 앱(윈도 = 한글)으로 연다.
//!   고쳐 저장하면 다음 만들기부터 그 사본을 쓴다(`jaenan_reports::tpl`).
//! - 사본은 설치 묶음에 없는 파일이라 업데이트 때 넘겨받는다(`update.rs` — shipped.txt). 대신 새 판이 서식을 고쳐도
//!   사본이 이긴다 — 화면에 '내 서식' 표시 · [원래 서식으로]로 되돌린다(지우지 않고 `내 서식\지난 서식\` 으로 옮김).
//! - 사본에서 원래 칸(누름틀)이 빠졌으면 이름을 알려 준다 — 그 칸 자료는 안 들어간다.
use crate::home;
use jaenan_reports::{MY_TPL_DIR, my_template, template_of};
use serde_json::{Value, json};
use std::path::PathBuf;

fn shipped(key: &str) -> Option<(&'static str, PathBuf)> {
    let rel = template_of(key)?;
    let p = home::root().join(rel);
    p.is_file().then_some((rel, p))
}

/// 화면 [서식 변경] 목록 — 서식이 없는 보고서는 빈 목록(단추를 숨긴다)
pub fn list(key: &str) -> Value {
    let Some((rel, orig)) = shipped(key) else {
        return json!([]);
    };
    let root = home::root();
    let my = my_template(&root, rel);
    let custom = my.is_file();
    let mut item = json!({
        "판": "이 PC", "now": true, "path": key, "custom": custom,
        "name": my.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default(),
        "file": if custom { my.to_string_lossy().to_string() } else { orig.to_string_lossy().to_string() },
    });
    if custom {
        if let Ok(m) = std::fs::metadata(&my).and_then(|m| m.modified()) {
            item["mtime"] = json!(
                chrono::DateTime::<chrono::Local>::from(m)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            );
        }
        // 원래 칸이 빠졌나 — 열지 못하면 그것도 알린다
        match (
            jaenan_hwp::Doc::open_path(&orig),
            jaenan_hwp::Doc::open_path(&my),
        ) {
            (Ok(a), Ok(b)) => {
                let have = b.field_names();
                let missing: Vec<String> = a
                    .field_names()
                    .into_iter()
                    .filter(|n| !have.contains(n))
                    .collect();
                item["missing"] = json!(missing);
            }
            (_, Err(e)) => item["broken"] = json!(format!("고친 서식을 읽지 못함 — {e}")),
            _ => {}
        }
    }
    json!([item])
}

/// 사본이 없으면 만들고 경로를 준다
pub fn ensure(key: &str) -> Result<(PathBuf, bool), String> {
    let (rel, orig) = shipped(key).ok_or("이 보고서는 서식이 없습니다")?;
    let my = my_template(&home::root(), rel);
    if my.is_file() {
        return Ok((my, false));
    }
    std::fs::create_dir_all(my.parent().unwrap())
        .map_err(|e| format!("내 서식 폴더를 못 만듦 — {e}"))?;
    std::fs::copy(&orig, &my).map_err(|e| format!("서식을 못 베낌 — {e}"))?;
    Ok((my, true))
}

/// [원래 서식으로] — 사본을 `내 서식\지난 서식\<이름>_<시각>.<확장자>` 로 옮긴다
pub fn reset(key: &str) -> Result<Option<PathBuf>, String> {
    let (rel, _) = shipped(key).ok_or("이 보고서는 서식이 없습니다")?;
    let my = my_template(&home::root(), rel);
    if !my.is_file() {
        return Ok(None);
    }
    let old = home::root().join(MY_TPL_DIR).join("지난 서식");
    std::fs::create_dir_all(&old).map_err(|e| e.to_string())?;
    let stem = my
        .file_stem()
        .map(|x| x.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = my
        .extension()
        .map(|x| x.to_string_lossy().to_string())
        .unwrap_or_default();
    let dst = old.join(format!(
        "{stem}_{}.{ext}",
        chrono::Local::now().format("%Y%m%d_%H%M%S")
    ));
    std::fs::rename(&my, &dst)
        .map_err(|e| format!("옮기지 못함(한글에서 열려 있으면 닫고 다시) — {e}"))?;
    Ok(Some(dst))
}

pub fn dir() -> PathBuf {
    home::root().join(MY_TPL_DIR)
}

#[cfg(test)]
mod tests {
    #[test]
    fn copy_list_reset() {
        let d = std::env::temp_dir().join(format!("jaenan_tpl_{}", std::process::id()));
        let rel = jaenan_reports::template_of("meeting").unwrap();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(1)
            .unwrap()
            .join(rel);
        std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
        std::fs::copy(&src, d.join(rel)).unwrap();
        unsafe { std::env::set_var("JAENAN_HOME", &d) };
        assert_eq!(super::list("meeting")[0]["custom"], false);
        let (my, made) = super::ensure("meeting").unwrap();
        assert!(made && my.starts_with(d.join("내 서식")));
        assert_eq!(jaenan_reports::tpl(&d, rel), my); // 보고서가 사본을 연다
        let l = super::list("meeting");
        assert_eq!(l[0]["custom"], true);
        assert_eq!(l[0]["missing"], serde_json::json!([]));
        assert!(super::reset("meeting").unwrap().is_some());
        assert_eq!(jaenan_reports::tpl(&d, rel), d.join(rel));
        assert_eq!(super::list("kakao"), serde_json::json!([]));
        unsafe { std::env::remove_var("JAENAN_HOME") };
        let _ = std::fs::remove_dir_all(&d);
    }
}
