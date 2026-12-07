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
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_default()
}

pub fn out_dir() -> PathBuf {
    root().join("output")
}
pub fn joblog_dir() -> PathBuf {
    root().join("logs").join("jobs")
}

fn read_json(p: PathBuf) -> Map<String, Value> {
    std::fs::read(&p)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn prefs() -> Map<String, Value> {
    read_json(root().join("main_prefs.json"))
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
