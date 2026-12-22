//! 자리와 설정 — 파이썬 판과 **같은 파일**을 같은 꼴로 읽고 쓴다(업데이트해도 설정이 산다).
//!
//! - 앱 폴더: `JAENAN_HOME` → (개발 빌드) 저장소 뿌리 → exe 옆. 파이썬 `emergency/config._base_dir` 와 같은 뜻
//! - `main_prefs.json` · `emergency_prefs.json` · `template/save_config.json` · `output/` · `logs/jobs/`
//! - 키: `~/.gisang/api_keys.txt`(또는 `GISANG_KEYS`) > 앱 폴더 `api_keys.txt` > 환경변수 — `config.py` 와 같은 차례

use serde_json::{Map, Value};
use std::path::PathBuf;

#[cfg(test)]
thread_local! {
    /// 시험 하나만의 앱 폴더 — 환경변수(JAENAN_HOME)는 같이 도는 시험이 모두 보아서(samples 시험이 엉뚱한 폴더를 읽었다) 시험은 이것을 쓴다
    static TEST_ROOT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// 이 시험 스레드에서만 앱 폴더를 바꾼다(None = 되돌림)
#[cfg(test)]
pub fn set_test_root(p: Option<PathBuf>) {
    TEST_ROOT.with(|r| *r.borrow_mut() = p);
}

pub fn root() -> PathBuf {
    #[cfg(test)]
    if let Some(p) = TEST_ROOT.with(|r| r.borrow().clone()) {
        return p;
    }
    if let Ok(h) = std::env::var("JAENAN_HOME") {
        return PathBuf::from(h);
    }
    if cfg!(debug_assertions) || cfg!(test) {
        // app → 저장소 뿌리(시험은 --release 로 돌아도 — CI)
        // canonicalize 는 윈도에서 \\?\ 를 붙여 화면 · 한글에 그대로 나간다 — 부모 하나만 올라간다
        return std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(1)
            .map(PathBuf::from)
            .unwrap_or_default();
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_default();
    mac_data_dir(&exe_dir).unwrap_or(exe_dir)
}

/// 맥 설치판(…/기상재난관리.app/Contents/MacOS/)이면 쓰는 자리는 ~/Library/Application Support/JaenanGisang.
/// 앱 묶음 안은 업데이트 때 통째로 바뀌고, 안에 쓰면 묶음 서명(ad-hoc)이 깨진다 — 실린 파일은 켤 때 거기로 옮긴다(sync_bundle)
fn mac_data_dir(exe_dir: &std::path::Path) -> Option<PathBuf> {
    if !cfg!(target_os = "macos") || !in_app_bundle(exe_dir) {
        return None;
    }
    let h = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(h)
            .join("Library")
            .join("Application Support")
            .join("JaenanGisang"),
    )
}

/// exe 가 `<이름>.app/Contents/MacOS/` 안인가
fn in_app_bundle(exe_dir: &std::path::Path) -> bool {
    exe_dir.file_name().is_some_and(|n| n == "MacOS")
        && exe_dir
            .parent()
            .and_then(|c| c.file_name())
            .is_some_and(|n| n == "Contents")
}

/// (맥 설치판) 앱 묶음에 실린 파일(shipped.txt 목록 — template · samples …)을 쓰는 자리로 옮긴다.
/// 윈도 업데이트와 같은 규칙 — 실린 것은 새 판이 이기고, 앱이 만든 것(설정 · 로그 · 사본)은 그대로.
/// 판이 바뀔 때만(쓰는 자리의 `.bundle_ver` 가 다를 때) 옮긴다
pub fn sync_bundle() {
    let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
    else {
        return;
    };
    let Some(data) = mac_data_dir(&exe_dir) else {
        return;
    };
    let _ = copy_shipped(&exe_dir, &data);
}

/// `from` 의 shipped.txt 목록을 `to` 로(실행 파일 · Velopack 부품은 빼고). 표지 `.bundle_ver` = shipped.txt 내용 + exe 크기
fn copy_shipped(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<usize> {
    let list = std::fs::read_to_string(from.join("shipped.txt"))?;
    let exe_len = std::env::current_exe()
        .and_then(std::fs::metadata)
        .map(|m| m.len())
        .unwrap_or(0);
    let stamp = format!("{exe_len}\n{list}");
    let mark = to.join(".bundle_ver");
    if std::fs::read_to_string(&mark).ok().as_deref() == Some(stamp.as_str()) {
        return Ok(0);
    }
    std::fs::create_dir_all(to)?;
    let mut n = 0;
    for rel in list.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !rel.contains('/') && !rel.contains('.') {
            continue; // 실행 파일(확장자 없는 맨 위 이름)
        }
        if rel.split('/').any(|c| c == ".." || c.is_empty()) {
            continue;
        }
        let src = from.join(rel);
        if !src.is_file() {
            continue;
        }
        let dst = to.join(rel);
        if let Some(p) = dst.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::copy(&src, &dst)?;
        n += 1;
    }
    std::fs::write(mark, stamp)?;
    Ok(n)
}

/// 만든 문서 폴더 — 윈도 설치판이면 업데이트 때 통째로 바뀌는 current 밖 `JaenanGisang\output`(처음 한 번 옛 current\output 을 옮긴다),
/// 아니면(맥 · 개발) 앱 폴더 output
pub fn out_dir() -> PathBuf {
    static OUT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    OUT.get_or_init(crate::update::out_dir_outside)
        .clone()
        .unwrap_or_else(|| root().join("output"))
}
/// 작업 기록 — 만든 문서처럼 윈도 설치판은 current 밖 `JaenanGisang\logs\jobs`(앱을 업데이트하면 current 째 지워져 기록이 사라졌다)
pub fn joblog_dir() -> PathBuf {
    let out = out_dir();
    let base = match out.parent() {
        Some(p) if out != root().join("output") => p.to_path_buf(),
        _ => root(),
    };
    base.join("logs").join("jobs")
}

fn read_json(p: PathBuf) -> Map<String, Value> {
    std::fs::read(&p)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn prefs() -> Map<String, Value> {
    let path = root().join("main_prefs.json");
    let mut p = read_json(path.clone());
    // 예비특보 포함을 한 번 켠다 — 예전 기본(끔)이 [저장]으로 파일에 박혀 예비특보가 안 나왔다(사용자 2026-12-16 '예비특보 다 표시').
    // 표시 하나를 남겨 그 뒤 사용자가 끈 것은 그대로 둔다
    const MARK: &str = "alert_pre_on_20261216";
    if !p.is_empty() && !p.contains_key(MARK) {
        for k in ["alert_pre_daily", "alert_pre_weather", MARK] {
            p.insert(k.into(), Value::Bool(true));
        }
        if let Ok(b) = serde_json::to_vec_pretty(&p) {
            let _ = std::fs::write(&path, b);
        }
    }
    p
}
pub fn emergency_prefs() -> Map<String, Value> {
    read_json(root().join("emergency_prefs.json"))
}
pub fn save_config() -> Map<String, Value> {
    read_json(root().join("template").join("save_config.json"))
}

fn key_files() -> Vec<PathBuf> {
    let mut files = vec![];
    if let Ok(p) = std::env::var("GISANG_KEYS") {
        files.push(PathBuf::from(p));
    }
    if let Some(h) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        files.push(PathBuf::from(h).join(".gisang").join("api_keys.txt"));
    }
    files.push(root().join("api_keys.txt"));
    files
}

/// 실제로 읽고 쓸 api_keys.txt — 있는 것 중 첫째(공용 → 앱 폴더), 아무것도 없으면 앱 폴더에 새로(config.api_keys_path)
pub fn key_file() -> PathBuf {
    key_files()
        .into_iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| root().join("api_keys.txt"))
}

/// 키 하나 — 파일에서 `이름=값` 줄. 없으면 환경변수
pub fn key(name: &str) -> String {
    for f in key_files() {
        if let Ok(t) = std::fs::read_to_string(&f) {
            for line in t.lines() {
                let line = line.trim();
                if line.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = line.split_once('=')
                    && k.trim() == name
                    && !v.trim().is_empty()
                {
                    return v.trim().trim_matches('"').to_string();
                }
            }
        }
    }
    std::env::var(name).unwrap_or_default()
}

/// 보고서 서버 주소 — 설정 `weather_server_url`, 없으면 바깥 주소(server_sync.기본주소)
pub fn server_url() -> String {
    prefs()
        .get("weather_server_url")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://report.gisang.day".into())
}

#[cfg(test)]
mod bundle_tests {
    use super::*;
    #[test]
    fn 앱_묶음_자리를_가른다() {
        assert!(in_app_bundle(std::path::Path::new(
            "/Applications/a.app/Contents/MacOS"
        )));
        assert!(!in_app_bundle(std::path::Path::new(
            "/Users/x/Code/gisang/target/release"
        )));
    }
    #[test]
    fn 실린_파일만_옮기고_만든_것은_둔다() {
        let d = std::env::temp_dir().join(format!("jaenan_bundle_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (a, b) = (d.join("MacOS"), d.join("data"));
        std::fs::create_dir_all(a.join("template")).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("기상보고서"), "bin").unwrap();
        std::fs::write(a.join("template/a.template"), "new").unwrap();
        std::fs::write(a.join("shipped.txt"), "기상보고서\ntemplate/a.template\n").unwrap();
        std::fs::write(b.join("main_prefs.json"), "{}").unwrap();
        assert_eq!(copy_shipped(&a, &b).unwrap(), 1);
        assert_eq!(
            std::fs::read_to_string(b.join("template/a.template")).unwrap(),
            "new"
        );
        assert!(!b.join("기상보고서").exists());
        assert!(b.join("main_prefs.json").exists());
        assert_eq!(copy_shipped(&a, &b).unwrap(), 0); // 같은 판이면 다시 안 옮긴다
        let _ = std::fs::remove_dir_all(&d);
    }
}
