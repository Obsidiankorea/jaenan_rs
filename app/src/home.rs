//! 자리와 설정 — 파이썬 판과 **같은 파일**을 같은 꼴로 읽고 쓴다(업데이트해도 설정이 산다).
//!
//! - 앱 폴더: `JAENAN_HOME` → (개발 빌드) 저장소 뿌리 → exe 옆. 파이썬 `emergency/config._base_dir` 와 같은 뜻
//! - `main_prefs.json` · `emergency_prefs.json` · `template/save_config.json` · `output/` · `logs/jobs/`
//! - 키 `api_keys.txt`: 설정 › API 키에서 고른 자리. 안 골랐으면 `GISANG_KEYS` > 설치 폴더 `.gisang\` > 내 폴더 `~/.gisang/` > 앱 폴더 —
//!   있는 것을 쓴다(뒤의 둘은 옛 자리 — 쓰던 PC 는 그대로). 하나도 없으면 설치 폴더 `.gisang\` 에 새로. 파일에 없으면 환경변수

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

/// 키 파일 이름
const KEYS_NAME: &str = "api_keys.txt";
/// 설정 › API 키에서 고른 키 파일 자리 — main_prefs.json 의 이 이름(비었으면 안 고름)
pub const KEYS_PREF: &str = "keys_file";

/// 키를 어디서 읽고 어디에 쓰나
#[derive(Debug, Clone, PartialEq)]
pub struct KeyPlace {
    /// 읽는 차례 — 앞 파일에 없는 이름은 다음 파일에서
    pub read: Vec<PathBuf>,
    /// 저장하는 파일(아직 없을 수 있다)
    pub write: PathBuf,
    /// 설정에서 고른 자리인가
    pub chosen: bool,
}

impl KeyPlace {
    /// 지금 실제로 읽는 파일
    pub fn now(&self) -> Option<&PathBuf> {
        self.read.iter().find(|p| p.is_file())
    }
}

/// 새 키 자리 `.gisang\` — 윈도 설치판은 설치 폴더 바로 아래(`%LOCALAPPDATA%\JaenanGisang\.gisang`, 업데이트 때 통째로 바뀌는
/// current 밖), 아니면 앱 폴더 안. 내 폴더(`~/.gisang`)는 윈도에서 찾아 들어가기 번거롭다(사용자 2026-12-27)
pub fn keys_dir() -> PathBuf {
    crate::update::install_root()
        .unwrap_or_else(root)
        .join(".gisang")
}

/// (윈도 설치판) 키 파일을 넣을 폴더를 미리 만들어 둔다 — 파일은 만들지 않는다(빈 파일이 옛 자리를 가리지 않게)
pub fn make_keys_dir() {
    if crate::update::install_root().is_some() {
        let _ = std::fs::create_dir_all(keys_dir());
    }
}

/// 고르지 않았을 때 찾는 차례 — `GISANG_KEYS` → 설치 폴더 `.gisang` → 앱 폴더 `.gisang` → 내 폴더 `~/.gisang` → 앱 폴더.
/// 뒤의 둘이 옛 자리다 — 이미 거기 두고 쓰던 PC 는 앞자리에 파일이 없으니 그대로 읽고 그대로 저장한다
fn key_order(
    env: Option<PathBuf>,
    keys_dir: &std::path::Path,
    root: &std::path::Path,
    home: Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    for p in [
        env,
        Some(keys_dir.join(KEYS_NAME)),
        Some(root.join(".gisang").join(KEYS_NAME)),
        home.map(|h| h.join(".gisang").join(KEYS_NAME)),
        Some(root.join(KEYS_NAME)),
    ]
    .into_iter()
    .flatten()
    {
        if !v.contains(&p) {
            v.push(p);
        }
    }
    v
}

/// 고른 파일이 있으면 그것 하나만. 고른 자리에 아직 없으면(처음 · 꺼진 드라이브) 읽기는 찾는 차례대로, 저장은 고른 자리에.
/// 안 골랐으면 있는 것 중 첫째, 하나도 없으면 새 자리
fn key_plan(chosen: Option<PathBuf>, order: Vec<PathBuf>, fresh: PathBuf) -> KeyPlace {
    match chosen {
        Some(p) if there(&p) => KeyPlace {
            read: vec![p.clone()],
            write: p,
            chosen: true,
        },
        Some(p) => KeyPlace {
            read: order,
            write: p,
            chosen: true,
        },
        None => KeyPlace {
            write: order.iter().find(|p| p.is_file()).cloned().unwrap_or(fresh),
            read: order,
            chosen: false,
        },
    }
}

/// 고른 파일이 지금 있나 — 꺼진 공용 폴더(네트워크 드라이브)는 없다는 답이 몇 초 걸린다. 키는 자주 읽으니, 늦게 실패하면 1분 동안 다시 묻지 않는다
fn there(p: &std::path::Path) -> bool {
    use std::time::{Duration, Instant};
    static GONE: std::sync::Mutex<Option<(PathBuf, Instant)>> = std::sync::Mutex::new(None);
    let mut gone = GONE.lock().unwrap_or_else(|e| e.into_inner());
    if gone
        .as_ref()
        .is_some_and(|(q, at)| q == p && at.elapsed() < Duration::from_secs(60))
    {
        return false;
    }
    let t0 = Instant::now();
    let ok = p.is_file();
    *gone =
        (!ok && t0.elapsed() > Duration::from_millis(800)).then(|| (p.to_owned(), Instant::now()));
    ok
}

pub fn key_place() -> KeyPlace {
    let chosen = read_json(root().join("main_prefs.json"))
        .get(KEYS_PREF)
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    let dir = keys_dir();
    let order = key_order(
        std::env::var_os("GISANG_KEYS")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from),
        &dir,
        &root(),
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from),
    );
    key_plan(chosen, order, dir.join(KEYS_NAME))
}

/// 저장할 키 파일
pub fn key_file() -> PathBuf {
    key_place().write
}

/// 지금 읽는 키 파일 — 하나도 없으면 저장할 자리(PC 대시보드에 넘긴다)
pub fn key_file_now() -> PathBuf {
    let p = key_place();
    p.now().cloned().unwrap_or(p.write)
}

/// 키 파일 글 — 메모장이 앞에 붙이는 BOM 을 떼고, UTF-8 이 아니어도(옛 메모장 ANSI 의 한글 주석) 키 줄은 읽는다
fn key_text(b: &[u8]) -> String {
    let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b);
    String::from_utf8_lossy(b).into_owned()
}

fn key_in(text: &str, name: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .find(|(k, v)| k.trim() == name && !v.trim().is_empty())
        .map(|(_, v)| v.trim().trim_matches('"').to_string())
}

/// 키 파일처럼 생겼나 — `대문자이름=값` 줄이 하나라도 있다
fn looks_like_keys(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .any(|(k, _)| {
            let k = k.trim();
            k.len() >= 3
                && k.bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        })
}

/// 사용자가 고르거나 적은 자리 → 쓸 키 파일. 폴더면 그 안의 api_keys.txt. 엉뚱한 파일은 받지 않는다([키 저장]이 덮어쓴다)
pub fn check_key_path(raw: &str) -> Result<PathBuf, String> {
    let t = raw.trim().trim_matches('"').trim(); // 탐색기 '경로로 복사'는 따옴표가 붙는다
    let mut p = PathBuf::from(t);
    if !p.is_absolute() {
        return Err("전체 경로로 적어 주세요 — 예: C:\\키\\api_keys.txt".into());
    }
    if p.is_dir() {
        p = p.join(KEYS_NAME);
    }
    match std::fs::metadata(&p) {
        Ok(m) => {
            let not = || "키 파일이 아닌 것 같습니다 — '이름=값' 줄이 없습니다".to_string();
            if !m.is_file() || m.len() > 256 * 1024 {
                return Err(not());
            }
            let b = std::fs::read(&p).map_err(|e| format!("파일을 읽지 못했습니다 — {e}"))?;
            let t = key_text(&b);
            if !t.trim().is_empty() && !looks_like_keys(&t) {
                return Err(not());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !p.parent().is_some_and(|d| d.is_dir()) {
                return Err("그런 폴더가 없습니다".into());
            }
            if p.extension().is_none() {
                return Err("그런 파일이나 폴더가 없습니다".into());
            }
        }
        Err(e) => return Err(format!("파일을 읽지 못했습니다 — {e}")),
    }
    Ok(p)
}

/// 키 하나 — 파일에서 `이름=값` 줄. 없으면 환경변수
pub fn key(name: &str) -> String {
    key_place()
        .read
        .iter()
        .filter_map(|f| std::fs::read(f).ok())
        .find_map(|b| key_in(&key_text(&b), name))
        .unwrap_or_else(|| std::env::var(name).unwrap_or_default())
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
mod key_tests {
    use super::*;

    /// 새로 깐 PC 는 설치 폴더 .gisang, 쓰던 PC 는 쓰던 자리 그대로
    #[test]
    fn 키_파일을_찾는_차례() {
        let d = std::env::temp_dir().join(format!("jaenan_keyplan_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (inst, cur, me) = (
            d.join("JaenanGisang"),
            d.join("JaenanGisang/current"),
            d.join("me"),
        );
        let dir = inst.join(".gisang");
        let fresh = dir.join(KEYS_NAME);
        let order = key_order(None, &dir, &cur, Some(me.clone()));
        assert_eq!(
            order,
            [
                fresh.clone(),
                cur.join(".gisang/api_keys.txt"),
                me.join(".gisang/api_keys.txt"),
                cur.join("api_keys.txt"),
            ]
        );
        let plan = |c: Option<&PathBuf>| key_plan(c.cloned(), order.clone(), fresh.clone());
        let put = |p: &PathBuf| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "ORG_API_KEY=1\n").unwrap();
        };
        // 하나도 없으면(새로 깐 PC) 설치 폴더 .gisang
        assert_eq!(plan(None).write, fresh);
        assert_eq!(plan(None).now(), None);
        // 앱 폴더(AppData … current)에 두고 쓰던 PC, 내 폴더에 두고 쓰던 PC — 그대로
        put(&order[3]);
        assert_eq!(plan(None).write, order[3]);
        put(&order[2]);
        assert_eq!(plan(None).write, order[2]);
        assert!(!plan(None).chosen);
        // 설치 폴더 .gisang 에 직접 넣으면 그것이 먼저
        put(&fresh);
        assert_eq!(plan(None).now(), Some(&fresh));
        // 고른 파일이 있으면 그것 하나만, 아직 없으면 읽기는 찾는 차례 · 저장은 고른 자리
        let mine = d.join("내 키/keys.txt");
        let p = plan(Some(&mine));
        assert_eq!((p.now(), &p.write, p.chosen), (Some(&fresh), &mine, true));
        put(&mine);
        assert_eq!(plan(Some(&mine)).read, std::slice::from_ref(&mine));
        // 개발 빌드 · 맥 — 설치 폴더 = 앱 폴더면 한 번만
        assert_eq!(key_order(None, &cur.join(".gisang"), &cur, None).len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn 고른_자리를_가린다() {
        let d = std::env::temp_dir().join(format!("jaenan_keychk_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let ask = |p: PathBuf| check_key_path(p.to_str().unwrap());
        assert_eq!(ask(d.clone()).unwrap(), d.join(KEYS_NAME), "폴더");
        assert_eq!(
            ask(d.join("새 키.txt")).unwrap(),
            d.join("새 키.txt"),
            "아직 없는 파일"
        );
        assert!(
            check_key_path("api_keys.txt")
                .unwrap_err()
                .contains("전체 경로")
        );
        assert!(
            ask(d.join("없는 폴더/a.txt"))
                .unwrap_err()
                .contains("그런 폴더")
        );
        assert!(ask(d.join("없는것")).unwrap_err().contains("그런 파일이나"));
        std::fs::write(d.join("빈.txt"), "").unwrap();
        assert!(ask(d.join("빈.txt")).is_ok(), "빈 파일은 새 키 파일");
        std::fs::write(d.join("큰.txt"), vec![b'A'; 300 * 1024]).unwrap();
        assert!(ask(d.join("큰.txt")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn 키_줄을_읽는다() {
        let t = key_text(b"\xef\xbb\xbfORG_API_KEY = \"a=b\"\r\n#GN_URL=x\r\nEMPTY=\r\n");
        assert_eq!(key_in(&t, "ORG_API_KEY").as_deref(), Some("a=b"));
        assert_eq!(key_in(&t, "GN_URL"), None);
        assert_eq!(key_in(&t, "EMPTY"), None);
        assert!(looks_like_keys(&t));
        assert!(!looks_like_keys("제목=보고서\nname=kim\n# ORG_API_KEY=1"));
    }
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
