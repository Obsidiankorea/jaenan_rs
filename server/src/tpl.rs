//! 웹 보고서 창 [서식 변경] — 핀번호(설정 폴더 `tpl_pin.txt`, 없으면 1234)나 관리자 로그인으로. PC 앱(`app/src/tpl.rs`)과 같은 '내 서식' 규칙을 서버에서.
//!
//! - 서버는 한글을 열 수 없으니 [서식 내려받기] → PC 한글에서 고쳐 → [고친 서식 올리기] 로 바꾼다.
//! - 올린 서식은 설정 폴더 `내 서식/<이름>.hwp(x)`(`jaenan_reports::set_my_dir`, main.rs) — 이 서버로 만드는 모든 보고서가 그것을 쓴다.
//! - [원래 서식으로] 는 지우지 않고 `내 서식/지난 서식/<이름>_<시각>.<확장자>` 로 옮긴다. 새로 올릴 때도 앞 것을 거기로.
//! - 올리기는 조각으로(gisang.day 중계가 본문을 1MB 까지만 넘긴다) — 다 모이면 한글 파일로 열리는지 · 원래 칸이 빠졌는지 본다.
use base64::Engine;
use jaenan_reports::{my_dir, my_template, template_of};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

/// 올릴 수 있는 서식 크기 한도
const MAX: usize = 20 * 1024 * 1024;

fn shipped(root: &Path, key: &str) -> Option<(&'static str, PathBuf)> {
    let rel = template_of(key)?;
    let p = root.join(rel);
    p.is_file().then_some((rel, p))
}

fn mtime(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).and_then(|m| m.modified()).ok()?;
    Some(
        chrono::DateTime::<chrono::Local>::from(m)
            .format("%Y-%m-%d %H:%M")
            .to_string(),
    )
}

/// 고친 서식에서 빠진 원래 칸(누름틀) — 못 열면 Err(까닭)
fn missing(orig: &Path, mine: &[u8]) -> Result<Vec<String>, String> {
    let b =
        jaenan_hwp::Doc::open(mine).map_err(|e| format!("한글 서식으로 열리지 않습니다 — {e}"))?;
    let have = b.field_names();
    Ok(jaenan_hwp::Doc::open_path(orig)
        .map(|a| {
            a.field_names()
                .into_iter()
                .filter(|n| !have.contains(n))
                .collect()
        })
        .unwrap_or_default())
}

/// 화면 [서식 변경] 목록 — PC 와 같은 꼴(판 '서버'). 서식이 없는 보고서는 빈 목록
pub fn list(root: &Path, key: &str) -> Value {
    let Some((rel, orig)) = shipped(root, key) else {
        return json!([]);
    };
    let my = my_template(root, rel);
    let custom = my.is_file();
    let mut item = json!({
        "판": "서버", "now": true, "path": key, "custom": custom,
        "name": my.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default(),
    });
    if custom {
        item["mtime"] = json!(mtime(&my));
        match std::fs::read(&my)
            .map_err(|e| e.to_string())
            .and_then(|b| missing(&orig, &b))
        {
            Ok(m) => item["missing"] = json!(m),
            Err(e) => item["broken"] = json!(format!("올린 서식을 읽지 못함 — {e}")),
        }
    }
    json!([item])
}

/// [서식 내려받기] — 지금 쓰는 서식(올린 것이 있으면 그것). 이름은 한글이 확장자로 여는 .hwp · .hwpx
pub fn get(root: &Path, key: &str) -> Result<Value, String> {
    let (rel, orig) = shipped(root, key).ok_or("이 보고서는 서식이 없습니다")?;
    let my = my_template(root, rel);
    let p = if my.is_file() { my.clone() } else { orig };
    let b = std::fs::read(&p).map_err(|e| format!("서식을 못 읽음 — {e}"))?;
    Ok(json!({
        "name": my.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default(),
        "custom": p == my,
        "b64": base64::engine::general_purpose::STANDARD.encode(b),
    }))
}

/// 지금 쓰는 사본을 `지난 서식` 으로(없으면 None)
fn retire(root: &Path, rel: &str) -> Result<Option<PathBuf>, String> {
    let my = my_template(root, rel);
    if !my.is_file() {
        return Ok(None);
    }
    let old = my_dir(root).join("지난 서식");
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
    std::fs::rename(&my, &dst).map_err(|e| format!("앞 서식을 옮기지 못함 — {e}"))?;
    Ok(Some(dst))
}

/// [원래 서식으로]
pub fn reset(root: &Path, key: &str) -> Result<Value, String> {
    let (rel, _) = shipped(root, key).ok_or("이 보고서는 서식이 없습니다")?;
    Ok(json!({"ok": true, "moved": retire(root, rel)?.is_some()}))
}

/// 고친 서식 저장 — 한글로 열리는지 보고, 앞 사본은 지난 서식으로. 확장자는 속을 보고(PK = hwpx)
pub fn save(root: &Path, key: &str, bytes: &[u8]) -> Result<Value, String> {
    let (rel, orig) = shipped(root, key).ok_or("이 보고서는 서식이 없습니다")?;
    let miss = missing(&orig, bytes)?;
    retire(root, rel)?;
    let stem = Path::new(rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("서식");
    let ext = if bytes.starts_with(b"PK") {
        "hwpx"
    } else {
        "hwp"
    };
    let dir = my_dir(root);
    std::fs::create_dir_all(&dir).map_err(|e| format!("내 서식 폴더를 못 만듦 — {e}"))?;
    let dst = dir.join(format!("{stem}.{ext}"));
    let tmp = dst.with_extension("part");
    std::fs::write(&tmp, bytes)
        .and_then(|_| std::fs::rename(&tmp, &dst))
        .map_err(|e| format!("서식을 못 씀 — {e}"))?;
    Ok(json!({"ok": true, "done": true, "missing": miss}))
}

/// 올리는 중인 조각 — 카드 키별 (전체 조각 수, 조각들, 시작 시각). 10분 지난 것은 버린다
/// (전체 조각 수, 조각들, 시작 시각)
type Upload = (usize, Vec<Option<Vec<u8>>>, Instant);
static PARTS: LazyLock<Mutex<HashMap<String, Upload>>> = LazyLock::new(Mutex::default);

/// [고친 서식 올리기] 조각 하나 — i 번째(0부터) / n 개, base64. 다 모이면 저장한다
pub fn put(root: &Path, key: &str, i: usize, n: usize, b64: &str) -> Result<Value, String> {
    if n == 0 || i >= n || n > 64 {
        return Err("조각 번호가 이상합니다".into());
    }
    let part = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| "조각이 base64 가 아닙니다".to_string())?;
    let whole = {
        let mut g = PARTS.lock().unwrap_or_else(|e| e.into_inner());
        g.retain(|_, v| v.2.elapsed().as_secs() < 600);
        if i == 0 || g.get(key).is_none_or(|v| v.0 != n) {
            g.insert(key.to_string(), (n, vec![None; n], Instant::now()));
        }
        let e = g.get_mut(key).expect("위에서 넣음");
        e.1[i] = Some(part);
        let size: usize = e.1.iter().flatten().map(Vec::len).sum();
        if size > MAX {
            g.remove(key);
            return Err(format!("서식이 너무 큽니다({}MB 까지)", MAX >> 20));
        }
        if e.1.iter().any(Option::is_none) {
            return Ok(json!({"ok": true, "done": false}));
        }
        g.remove(key)
            .map(|v| v.1.into_iter().flatten().flatten().collect::<Vec<u8>>())
            .unwrap_or_default()
    };
    save(root, key, &whole)
}

/// 서식 변경 핀번호 파일(설정 폴더) — 한 줄에 숫자. 없거나 비면 처음 핀번호 1234
pub const PIN_FILE: &str = "tpl_pin.txt";
const FIRST_PIN: &str = "1234";
/// 이만큼 틀리면 LOCK 동안 잠근다(이 서버를 쓰는 모두 함께 — 네 자리라 마구 넣어 보기를 막는다)
const TRIES: u32 = 5;
const LOCK: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// (연달아 틀린 수, 잠긴 때)
type Fails = (u32, Option<Instant>);
static FAILS: LazyLock<Mutex<Fails>> = LazyLock::new(Mutex::default);

pub fn pin_of(config: &Path) -> String {
    std::fs::read_to_string(config.join(PIN_FILE))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| FIRST_PIN.to_string())
}

/// 핀번호 확인 — 틀리면 까닭(남은 횟수 · 잠김)
pub fn check_pin(config: &Path, pin: &str) -> Result<(), String> {
    check_with(
        &mut FAILS.lock().unwrap(),
        &pin_of(config),
        pin,
        Instant::now(),
    )
}

fn check_with(f: &mut Fails, want: &str, pin: &str, now: Instant) -> Result<(), String> {
    if let Some(t) = f.1 {
        if now < t + LOCK {
            let m = (t + LOCK - now).as_secs().div_ceil(60);
            return Err(format!(
                "핀번호를 {TRIES}번 틀려 잠겼습니다 — {m}분 뒤 다시"
            ));
        }
        *f = (0, None);
    }
    if pin.trim() == want {
        *f = (0, None);
        return Ok(());
    }
    f.0 += 1;
    if f.0 >= TRIES {
        f.1 = Some(now);
        return Err(format!("핀번호를 {TRIES}번 틀려 5분 동안 잠갔습니다"));
    }
    Err(format!("핀번호가 틀립니다({}번 남음)", TRIES - f.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 핀번호_처음은_1234_파일로_바꾸고_다섯번_틀리면_잠근다() {
        let d = std::env::temp_dir().join(format!("jaenan_srv_pin_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(pin_of(&d), "1234");
        std::fs::write(d.join(PIN_FILE), " 7788\n").unwrap();
        assert_eq!(pin_of(&d), "7788");
        let _ = std::fs::remove_dir_all(&d);

        let (mut f, t0) = (Fails::default(), Instant::now());
        assert!(check_with(&mut f, "1234", "1234", t0).is_ok());
        for i in 1..TRIES {
            let e = check_with(&mut f, "1234", "0000", t0).unwrap_err();
            assert!(e.contains(&format!("{}번 남음", TRIES - i)), "{e}");
        }
        assert!(
            check_with(&mut f, "1234", "0000", t0)
                .unwrap_err()
                .contains("잠갔")
        );
        // 잠긴 동안은 맞아도 안 된다
        assert!(
            check_with(&mut f, "1234", "1234", t0 + LOCK / 2)
                .unwrap_err()
                .contains("잠겼")
        );
        // 풀리면 다시
        assert!(check_with(&mut f, "1234", "1234", t0 + LOCK).is_ok());
        assert_eq!(f, (0, None));
    }

    #[test]
    fn 내려받고_올리고_되돌린다() {
        let d = std::env::temp_dir().join(format!("jaenan_srv_tpl_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        // 내 서식 자리는 프로그램에 하나뿐이고 한 번만 정해진다 — 같이 도는 시험이 도중에 App::new 로 정하면
        // 방금 올린 것을 못 찾는다. 먼저 정해 두면 누가 정했든 이 시험 동안 바뀌지 않는다
        jaenan_reports::set_my_dir(d.join(jaenan_reports::MY_TPL_DIR));
        let rel = template_of("weather").unwrap();
        let src = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(rel);
        std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
        std::fs::copy(&src, d.join(rel)).unwrap();

        assert_eq!(list(&d, "weather")[0]["custom"], false);
        assert_eq!(list(&d, "kakao"), json!([]));
        let g = get(&d, "weather").unwrap();
        let b = base64::engine::general_purpose::STANDARD
            .decode(g["b64"].as_str().unwrap())
            .unwrap();
        // 한글 파일이 아니면 받지 않는다
        assert!(save(&d, "weather", b"not hwp").is_err());
        // 두 조각으로 올린다
        let h = b.len() / 2;
        let enc = |x: &[u8]| base64::engine::general_purpose::STANDARD.encode(x);
        assert_eq!(
            put(&d, "weather", 0, 2, &enc(&b[..h])).unwrap()["done"],
            false
        );
        let r = put(&d, "weather", 1, 2, &enc(&b[h..])).unwrap();
        assert_eq!(
            (r["done"].clone(), r["missing"].clone()),
            (json!(true), json!([]))
        );
        let l = list(&d, "weather");
        assert_eq!(l[0]["custom"], true);
        assert_eq!(jaenan_reports::tpl(&d, rel), my_template(&d, rel)); // 보고서가 올린 것을 연다
        assert_eq!(reset(&d, "weather").unwrap()["moved"], true);
        assert_eq!(jaenan_reports::tpl(&d, rel), d.join(rel));
        assert!(my_dir(&d).join("지난 서식").read_dir().unwrap().count() == 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
