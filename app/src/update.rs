//! 설치판(Velopack) 업데이트 — 확인 · 받기 · 적용, 그리고 업데이트 때 사용자 파일 넘겨받기. 파이썬 `appupdate.py` 와 같은 규칙.
//!
//! 맥 설치판(/Applications/….app)은 쓰는 자리가 앱 묶음 밖(~/Library/Application Support/JaenanGisang — home.rs)이라
//! 넘겨받기가 없다 — 업데이트는 목록 releases.osx.json(채널 osx)을 같은 곳에서 읽는다.
//!
//! 설치 폴더(%LOCALAPPDATA%\JaenanGisang)
//!   current\   앱(기상보고서.exe = 이 Rust 판, template\ …) — ⚠️ 업데이트 때 **통째로 새 판으로 바뀐다**
//!   _carry\    업데이트 동안 잠깐 맡겨 두는 곳 — 새 판이 뜨면 도로 가져가고 지운다
//!   .gisang\   키 파일 api_keys.txt 를 두는 자리(home::keys_dir). current 밖이라 업데이트에 끼지 않고, 덮어쓰기 설치 때는 새 폴더로 옮긴다
//!   state\     PC 대시보드 자료(DB · 수집 — dashlocal). current 밖이라 업데이트 · 덮어쓰기에 끼지 않는다.
//!              옛 자리(current\dashboard\state)의 실제 폴더는 처음 한 번 이리로 옮긴다(이름만 — dash_state_dir · move_state_out)
//!
//! 넘겨받기는 정션 · 링크 안으로 들어가지 않는다(walk) — 1GB 넘는 DB 를 업데이트 때마다 복사하고 정션을 실제 폴더로 바꾸던 것
//!
//! 덮어쓰기 설치(이미 깔린 PC 에서 Setup.exe → '덮어쓰기' 승낙)는 Velopack 이 설치 폴더를 통째로 비운다 —
//! 옛 폴더를 `JaenanGisang.<16자>` 로 이름만 바꿔 두고 새 판을 깐 뒤, 설치 훅이 끝나면 지운다. 그 훅(after_install)에서
//! 옛 폴더의 사용자 파일(같은 규칙 — to_keep)과 설치 폴더 바로 아래 둔 것을 새 판으로 **옮긴다**(같은 디스크라 이름만 바뀐다 — DB 가 커도 빠르다)
//!
//! 넘겨받는 것 = 설치파일에 **없던** 파일(설정 · 로그 · 견본 그림 … 앱이 만든 것 전부, `shipped.txt` 로 가른다) + KEEP(이 PC 판이 이긴다).
//! 파이썬 판 → Rust 판으로 바뀔 때도 같다 — 파이썬 판이 맡기고(appupdate.업데이트전), 이 판이 켜지며 되가져온다.
//! 출처는 NAS(보고서 서버 배포 거울, 기본) → 안 되면 공개 배포 저장소 GitHub 릴리즈(relsrc.rs). 시험은 환경변수 GISANG_UPDATE_SOURCE(폴더)로 바꾼다.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const RELEASE_REPO: &str = "https://github.com/Obsidiankorea/jaenan-report-release";
#[cfg_attr(not(windows), allow(dead_code))] // 업데이트 고리(윈도)만 부른다
const SHIPPED: &str = "shipped.txt";
const KEEP: [&str; 3] = ["api_keys.txt", "main_prefs.json", "emergency_prefs.json"];

fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

/// Velopack 으로 설치된 exe 인가 — 윈도 …\current\ 이고 위에 Update.exe, 맥 ….app/Contents/MacOS/ 에 UpdateMac
pub fn installed() -> bool {
    let a = app_dir();
    if cfg!(target_os = "macos") {
        return a.join("UpdateMac").is_file() && a.join("sq.version").is_file();
    }
    a.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("current"))
        && a.parent().is_some_and(|p| p.join("Update.exe").is_file())
}

/// 윈도 설치판의 설치 폴더(`%LOCALAPPDATA%\JaenanGisang` — current 의 부모). 설치판이 아니면 None
pub fn install_root() -> Option<PathBuf> {
    if !cfg!(windows) || !installed() {
        return None;
    }
    app_dir().parent().map(Path::to_path_buf)
}

fn carry_dir(app: &Path) -> PathBuf {
    app.parent().unwrap_or(app).join("_carry")
}

/// 폴더 아래 파일 전부 — 정션 · 링크는 따라가지 않는다(가리키는 곳은 current 밖 자료다)
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(ft) = e.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let p = e.path();
        if ft.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn rel(p: &Path, base: &Path) -> String {
    p.strip_prefix(base)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// 앱 폴더에서 넘겨받을 파일(상대 경로). 목록(shipped.txt)이 없으면 KEEP 만 — 모르는 것을 함부로 옮기지 않는다
#[cfg_attr(not(windows), allow(dead_code))] // 업데이트 고리(윈도)만 부른다
pub fn to_keep(app: &Path) -> Vec<String> {
    let shipped: Option<std::collections::HashSet<String>> =
        std::fs::read_to_string(app.join(SHIPPED)).ok().map(|t| {
            t.lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        });
    let mut all = vec![];
    walk(app, &mut all);
    all.iter()
        .map(|p| rel(p, app))
        .filter(|r| r != SHIPPED)
        // 대시보드 자료 · 그 복사본(state.copy-* · state.bak · state.old-* …)은 current 밖 state\ 에 있다 — 넘겨받지 않는다
        // (1GB 넘는 복사본이 업데이트마다 따라오던 것, 2026-12 행망 PC)
        .filter(|r| !r.starts_with("dashboard/state"))
        .filter(|r| {
            let name = r.rsplit('/').next().unwrap_or(r);
            KEEP.contains(&name) || shipped.as_ref().is_some_and(|s| !s.contains(r))
        })
        .collect()
}

/// (옛 판에서, 바꾸기 직전) 넘겨받을 파일을 설치 폴더 밖 _carry 에 맡긴다
#[cfg_attr(not(windows), allow(dead_code))] // 업데이트 고리(윈도)만 부른다
pub fn before_update() {
    let app = app_dir();
    // 대시보드 자료가 아직 current 안에 있으면 먼저 밖으로(복사 없이) — 1GB 넘는 DB 를 맡기지 않게
    if let Some(root) = app.parent() {
        move_state_out(&app, root);
    }
    let c = carry_dir(&app);
    let _ = std::fs::remove_dir_all(&c);
    for r in to_keep(&app) {
        let d = c.join(&r);
        if let Some(p) = d.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::copy(app.join(&r), d);
    }
}

/// (새 판에서) 맡겨 둔 파일을 도로 가져오고 _carry 를 지운다. 새 판에 같은 이름이 실려 있으면 새 판이 이긴다(KEEP 은 이 PC 판)
pub fn after_update() {
    let app = app_dir();
    let c = carry_dir(&app);
    if !c.is_dir() {
        return;
    }
    let mut all = vec![];
    walk(&c, &mut all);
    let mut ok = true;
    for src in all {
        let r = rel(&src, &c);
        let dst = app.join(&r);
        let name = r.rsplit('/').next().unwrap_or(&r);
        if dst.exists() && !KEEP.contains(&name) {
            continue;
        }
        if let Some(p) = dst.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        ok &= std::fs::copy(&src, &dst).is_ok();
    }
    if ok {
        let _ = std::fs::remove_dir_all(&c);
    }
}

/// Velopack 자기 것(설치 폴더 바로 아래) — 덮어쓰기 설치 때 옮기지 않는다
const VELO: [&str; 5] = ["current", "packages", "Update.exe", "_carry", "sq.version"];

/// 대시보드 자료를 옛 자리(`app`\dashboard\state — 실제 폴더일 때만)에서 `root`\state 로 옮긴다(이름만).
/// 새 자리가 이미 있거나 옛 자리가 정션 · 링크면 그대로. 옮겼으면 true
pub fn move_state_out(app: &Path, root: &Path) -> bool {
    let old = app.join("dashboard").join("state");
    let new = root.join("state");
    let link = std::fs::symlink_metadata(&old).is_ok_and(|m| m.file_type().is_symlink());
    if link || !old.is_dir() || new.exists() {
        return false;
    }
    std::fs::rename(&old, &new).is_ok()
}

/// 새 자리(`root`\state)가 이미 있는데 옛 자리(`app`\dashboard\state)에 실제 폴더가 또 있으면 — 옛 판 업데이트가 정션을
/// 따라 복사해 둔 것(2026-12 행망 PC). 대시보드는 새 자리를 쓰니 낡은 복사본이다. 지우지 않고 current 밖
/// `root`\state.old-<초> 로 비켜 둔다(업데이트 때마다 다시 복사되지 않게). 비켰으면 true
pub fn set_aside_stale(app: &Path, root: &Path) -> bool {
    let old = app.join("dashboard").join("state");
    let link = std::fs::symlink_metadata(&old).is_ok_and(|m| m.file_type().is_symlink());
    if link || !old.is_dir() || !root.join("state").is_dir() {
        return false;
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    std::fs::rename(&old, root.join(format!("state.old-{secs}"))).is_ok()
}

/// PC 대시보드 자료 자리 — 윈도 설치판이면 설치 폴더 바로 아래 state\(처음이면 옛 자리에서 옮긴다). 아니면 None(앱 폴더 dashboard\state).
/// 대시보드를 내린 뒤에 부른다(열린 DB 는 옮겨지지 않는다 — 못 옮기면 옛 자리를 그대로 쓴다)
/// 만든 문서 폴더를 current 밖으로(윈도 설치판만) — `root`\output. 옛 `app`\output 의 파일을 옮겨 합친다(같은 이름이 이미 있으면 옛 것은 둔다).
/// 옛 폴더가 비면 지운다. 반환: 새 폴더(설치판이 아니면 None — 부르는 쪽이 앱 폴더 output)
pub fn out_dir_outside() -> Option<PathBuf> {
    if !cfg!(windows) || !installed() {
        return None;
    }
    let app = app_dir();
    let root = app.parent()?.to_path_buf();
    move_output_out(&app, &root);
    Some(root.join("output"))
}

/// `app`\output 의 파일 → `root`\output(하위 폴더째). 옮긴 수
pub fn move_output_out(app: &Path, root: &Path) -> usize {
    let old = app.join("output");
    let new = root.join("output");
    if std::fs::symlink_metadata(&old).is_ok_and(|m| m.file_type().is_symlink()) || !old.is_dir() {
        return 0;
    }
    if !new.exists() && std::fs::rename(&old, &new).is_ok() {
        let mut n = vec![];
        walk(&new, &mut n);
        return n.len();
    }
    let mut files = vec![];
    walk(&old, &mut files);
    let mut n = 0;
    for f in files {
        let Ok(rel) = f.strip_prefix(&old) else {
            continue;
        };
        let dst = new.join(rel);
        if dst.exists() {
            continue;
        }
        if let Some(p) = dst.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if move_file(&f, &dst) {
            n += 1;
        }
    }
    let mut left = vec![];
    walk(&old, &mut left);
    if left.is_empty() {
        let _ = std::fs::remove_dir_all(&old);
    }
    n
}

pub fn dash_state_dir() -> Option<PathBuf> {
    if !cfg!(windows) || !installed() {
        return None;
    }
    let app = app_dir();
    let root = app.parent()?.to_path_buf();
    move_state_out(&app, &root);
    set_aside_stale(&app, &root);
    let new = root.join("state");
    let old = app.join("dashboard").join("state");
    // 못 옮겼거나(잠김) 옛 자리가 다른 곳을 가리키는 정션이면 그것을
    if !new.exists() && old.is_dir() {
        return Some(old);
    }
    Some(new)
}

/// 덮어쓰기 설치 훅 — 옛 설치 폴더(이름만 바뀐 것)가 있으면 사용자 자료를 새 판으로
#[cfg_attr(not(windows), allow(dead_code))]
pub fn after_install() {
    let app = app_dir();
    if let Some(old) = old_root(&app) {
        carry_install(&old, &app);
    }
}

/// Velopack 이 덮어쓰며 비켜 둔 옛 설치 폴더 — 설치 폴더 옆 `<이름>.<영숫자 16자>` 이고 안에 current\ 가 있는 것(여럿이면 가장 최근)
fn old_root(app: &Path) -> Option<PathBuf> {
    let root = app.parent()?;
    let name = root.file_name()?.to_str()?.to_owned();
    let pre = format!("{name}.");
    std::fs::read_dir(root.parent()?)
        .ok()?
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.strip_prefix(&pre).is_some_and(|r| {
                r.chars().count() == 16 && r.chars().all(|c| c.is_ascii_alphanumeric())
            }) && e.path().join("current").is_dir()
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

/// 옮기기 — 파일 하나. 이름 바꾸기가 안 되면(다른 디스크 등) 복사
fn move_file(src: &Path, dst: &Path) -> bool {
    if let Some(p) = dst.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    std::fs::rename(src, dst).is_ok() || std::fs::copy(src, dst).is_ok()
}

/// 옛 설치 폴더(old_root) → 새 판(app = 새 current). 먼저 설치 폴더 바로 아래 둔 것(Velopack 것 빼고 — 예: 행망 PC 의
/// state 정션 대상)을 새 설치 폴더로, 그다음 옛 current 의 넘겨받을 파일을 새 current 로(새 판에 같은 이름이 실려 있으면
/// 새 판이 이긴다, KEEP 은 이 PC 판). 정션은 절대 경로라 먼저 옮긴 자리를 가리켜 그 안 파일도 따라온다. 옮긴 파일 수
pub(crate) fn carry_install(old_root: &Path, app: &Path) -> usize {
    let mut n = 0;
    if let Some(root) = app.parent() {
        for e in std::fs::read_dir(old_root).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let dst = root.join(&name);
            if VELO.iter().any(|v| v.eq_ignore_ascii_case(&name)) || dst.exists() {
                continue;
            }
            if std::fs::rename(e.path(), &dst).is_ok() {
                n += 1;
            }
        }
    }
    let old_app = old_root.join("current");
    if let Some(root) = app.parent() {
        n += usize::from(move_state_out(&old_app, root)); // 옛 판의 current 안 대시보드 자료 → 새 설치 폴더 state\
    }
    for r in to_keep(&old_app) {
        let dst = app.join(&r);
        let name = r.rsplit('/').next().unwrap_or(&r);
        if dst.exists() {
            if !KEEP.contains(&name) {
                continue;
            }
            let _ = std::fs::remove_file(&dst);
        }
        if move_file(&old_app.join(&r), &dst) {
            n += 1;
        }
    }
    n
}

/// main 맨 앞 — Velopack 신호(설치 · 업데이트 · 제거)를 받고, 걸린 신호면 여기서 끝난다.
/// 업데이트 고리가 못 돌았어도(파이썬 판에서 넘어온 첫 실행 등) 켤 때 한 번 더 되가져온다
pub fn startup() {
    let v = velopack::VelopackApp::build();
    #[cfg(windows)] // 업데이트 고리는 윈도에만 있다(맥 개발 빌드도 컴파일되게)
    let v = v
        .on_after_install_fast_callback(|_| after_install())
        .on_before_update_fast_callback(|_| before_update())
        .on_after_update_fast_callback(|_| after_update());
    let mut v = v;
    v.run();
    // 맥은 쓰는 자리가 앱 묶음 밖(home.rs mac_data_dir)이라 넘겨받을 것이 없다
    if cfg!(windows) && installed() {
        after_update();
    }
}

static READY: Mutex<Option<(velopack::UpdateManager, velopack::UpdateInfo)>> = Mutex::new(None);

/// Velopack 받기를 앱의 HTTP(server::client — native-tls · system-proxy)로.
/// ⚠️ Velopack 자체 받기(ureq · rustls 자체 인증서 목록)는 행망 보안 장비가 다시 서명한 인증서를 못 믿는다 —
///    NAS 는 'invalid peer certificate: UnknownIssuer', GitHub 은 'unexpected end of file'(12-10 행망 PC). 그래서 받기만 갈아 끼운다.
/// `base` 아래 `releases.<채널>.json`(목록)과 그 안의 파일 이름 — NAS 거울 · GitHub 최신 정식 릴리즈(latest/download) 둘 다 이 꼴
#[derive(Clone)]
struct OsHttp {
    base: String,
    /// 한도(초) → 보내는 연결 — 앱 공용(시스템 프록시). 시험은 프록시 없는 것을 끼운다
    client: fn(u64) -> reqwest::Client,
}

fn vp_err(e: impl std::fmt::Display) -> velopack::Error {
    velopack::Error::Other(e.to_string())
}

impl velopack::sources::UpdateSource for OsHttp {
    fn get_release_feed(
        &self,
        channel: &str,
        _app: &velopack::bundle::Manifest,
        _staged: &str,
    ) -> Result<velopack::VelopackAssetFeed, velopack::Error> {
        let url = format!("{}/releases.{channel}.json", self.base);
        let b = tauri::async_runtime::block_on(async {
            let r = (self.client)(60).get(&url).send().await.map_err(vp_err)?;
            if !r.status().is_success() {
                return Err(vp_err(format!("HTTP {} — {url}", r.status().as_u16())));
            }
            r.bytes().await.map_err(vp_err)
        })?;
        Ok(serde_json::from_slice(&b)?)
    }

    fn download_release_entry(
        &self,
        asset: &velopack::VelopackAsset,
        local_file: &std::path::Path,
        progress: Option<std::sync::mpsc::Sender<i16>>,
    ) -> Result<(), velopack::Error> {
        use std::io::Write;
        let url = format!("{}/{}", self.base, asset.FileName);
        tauri::async_runtime::block_on(async {
            let mut r = (self.client)(3600).get(&url).send().await.map_err(vp_err)?;
            if !r.status().is_success() {
                return Err(vp_err(format!("HTTP {} — {url}", r.status().as_u16())));
            }
            let total = r.content_length().unwrap_or(asset.Size).max(1);
            let mut f = std::fs::File::create(local_file)?;
            let (mut got, mut last) = (0u64, -1i16);
            while let Some(c) = r.chunk().await.map_err(vp_err)? {
                f.write_all(&c)?;
                got += c.len() as u64;
                let pct = (got * 100 / total).min(100) as i16;
                if pct != last {
                    last = pct;
                    if let Some(p) = &progress {
                        let _ = p.send(pct);
                    }
                }
            }
            f.flush()?;
            Ok(())
        })
    }
}

/// Velopack 채널 — 정식판은 묶을 때 채널을 안 줘서 OS 기본(win · osx), 테스트판은 `<os>-test`(deploy/windows/pack.ps1 -Test).
/// 늘 채널을 밝혀 묻는다 — 테스트판이 깔린 PC 는 기억된 채널이 테스트라, 체크를 끄면 정식 채널로 돌아와야 한다
pub fn channel(test: bool) -> &'static str {
    match (cfg!(target_os = "macos"), test) {
        (false, false) => "win",
        (false, true) => "win-test",
        (true, false) => "osx",
        (true, true) => "osx-test",
    }
}

/// 설정 › 업데이트 '테스트판 미리 받기'(prefs `update_test`)
pub fn test_on() -> bool {
    crate::home::prefs()
        .get("update_test")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// 그 채널만 묻는 옵션 — `downgrade` 면 지금보다 낮은 판도 받는다
fn options(test: bool, downgrade: bool) -> Option<velopack::UpdateOptions> {
    Some(velopack::UpdateOptions {
        AllowVersionDowngrade: downgrade,
        ExplicitChannel: Some(channel(test).to_string()),
        MaximumDeltasBeforeFallback: 10,
    })
}

/// 받는 곳 하나로 — 시험 폴더(GISANG_UPDATE_SOURCE)가 있으면 그것만.
/// NAS = 보고서 서버 배포 거울 `/release/app/`(테스트판은 `/release/test/`), GitHub = 공개 배포 저장소(relsrc.rs)
fn manager(
    src: crate::relsrc::Src,
    test: bool,
    downgrade: bool,
) -> Result<velopack::UpdateManager, String> {
    use crate::relsrc::Src;
    let opts = options(test, downgrade);
    let r = match std::env::var("GISANG_UPDATE_SOURCE")
        .ok()
        .filter(|s| !s.trim().is_empty())
    {
        Some(dir) => {
            velopack::UpdateManager::new(velopack::sources::FileSource::new(dir.trim()), opts, None)
        }
        None => {
            let base = match (src, test) {
                (Src::Nas, false) => format!("{}/app", crate::relsrc::nas_base()),
                (Src::Nas, true) => format!("{}/test", crate::relsrc::nas_base()),
                // 최신 정식 릴리즈(프리릴리즈 dashboard · test 는 빠진다) — GitHub API 를 거치지 않고 파일 주소로
                (Src::Github, false) => format!("{RELEASE_REPO}/releases/latest/download"),
                (Src::Github, true) => format!("{RELEASE_REPO}/releases/download/test"),
            };
            let client = crate::server::client;
            velopack::UpdateManager::new(OsHttp { base, client }, opts, None)
        }
    };
    r.map_err(|e| e.to_string())
}

/// 판 번호 비교 열쇠 — 2026.12.121819 → [2026, 12, 121819](판은 늘 숫자 세 마디, pack.ps1)
fn ver_key(v: &str) -> Vec<u64> {
    v.split(['.', '-', '+'])
        .map(|x| x.parse().unwrap_or(0))
        .collect()
}

/// 깔린 판의 채널(win · win-test …) — 설치판이 아니면 None
pub fn installed_channel() -> Option<String> {
    velopack::locator::auto_locate_app_manifest(velopack::locator::LocationContext::FromCurrentExe)
        .ok()
        .map(|l| l.get_manifest_channel())
}

/// 테스트판에서 정식판으로 되돌리기 — 정식 최신이 지금 판보다 **낮아도** 받는다(Velopack 다운그레이드).
/// 테스트판 체크를 끄고 [지금 확인]하면 저절로(`check_and_download`), 설정의 [정식판으로 되돌리기]도 이것
fn on_test_channel() -> bool {
    installed_channel().is_some_and(|c| c.ends_with("-test"))
}

/// 정식 · 테스트 중 더 새 판(둘 다 없으면 None). 테스트 채널을 못 물어도 정식판 확인은 살린다
fn pick(
    stable: Option<(velopack::UpdateManager, velopack::UpdateInfo)>,
    test: Option<(velopack::UpdateManager, velopack::UpdateInfo)>,
) -> Option<(velopack::UpdateManager, velopack::UpdateInfo, bool)> {
    let ver = |i: &velopack::UpdateInfo| ver_key(&i.TargetFullRelease.Version);
    match (stable, test) {
        (Some(s), Some(t)) if ver(&t.1) > ver(&s.1) => Some((t.0, t.1, true)),
        (Some(s), _) => Some((s.0, s.1, false)),
        (None, Some(t)) => Some((t.0, t.1, true)),
        (None, None) => None,
    }
}

/// 지금 판(설치판이면 Velopack 판 번호)
pub fn current_version() -> Option<String> {
    installed()
        .then(|| {
            manager(crate::relsrc::Src::Nas, false, false)
                .ok()
                .map(|m| m.get_current_version_as_string())
        })
        .flatten()
}

/// → {state: none | ready | not-installed | error, ver, here, err, src}. 새 판이 있으면 받아 둔다(바뀌는 것은 다음 켤 때 · apply).
/// 고른 곳(설정 › 업데이트, 기본 NAS)을 먼저 묻고, 묻기 · 받기가 안 되면 다른 곳으로 — 행망에서 github.com 이 막힐 때가 있다
/// 정식판은 못 묻고 테스트판만 받았으면 그 까닭이 stable_err 에(거꾸로 테스트판만 못 물었으면 test_err)
pub fn check_and_download() -> serde_json::Value {
    if !installed() && std::env::var("GISANG_UPDATE_SOURCE").is_err() {
        return serde_json::json!({"state": "not-installed"});
    }
    let test = test_on();
    // 테스트판이 깔렸는데 체크가 꺼졌으면 정식 최신으로 되돌린다(더 낮은 판이어도) — H5
    let back = !test && on_test_channel();
    check_with(&crate::relsrc::order(), test, back, manager)
}

/// `check_and_download` 의 몸 — `make`(곳, 테스트 채널인가, 낮은 판도)가 그 곳을 묻는 관리자를 준다(시험은 loopback 을 끼운다)
fn check_with(
    order: &[crate::relsrc::Src],
    test: bool,
    back: bool,
    make: impl Fn(crate::relsrc::Src, bool, bool) -> Result<velopack::UpdateManager, String>,
) -> serde_json::Value {
    use serde_json::{Value, json};
    type Found = (velopack::UpdateManager, velopack::UpdateInfo);
    let ask = |src, t: bool| -> Result<Option<Found>, String> {
        let um = make(src, t, back && !t)?;
        Ok(match um.check_for_updates().map_err(|e| e.to_string())? {
            velopack::UpdateCheck::UpdateAvailable(info) => Some((um, *info)),
            _ => None,
        })
    };
    let take = |src: crate::relsrc::Src,
                (um, info): Found,
                is_test: bool|
     -> Result<Value, String> {
        um.download_updates(&info, None)
            .map_err(|e| e.to_string())?;
        let here = um.get_current_version_as_string();
        let ver = info.TargetFullRelease.Version.clone();
        *READY.lock().unwrap() = Some((um, info));
        Ok(
            json!({"state": "ready", "ver": ver, "here": here, "src": src.label(), "test": is_test, "back": back && !is_test}),
        )
    };
    let cut = |e: String, n| e.chars().take(n).collect::<String>();
    let mut errs = vec![];
    let mut stable_read = false;
    for &src in order {
        let r = (|| -> Result<Value, String> {
            let here = make(src, false, false)?.get_current_version_as_string();
            let stable = ask(src, false)?;
            stable_read = true;
            // 테스트판은 덤 — 못 물어도(아직 안 올렸거나 막힘) 정식판 결과는 쓴다
            let (t, test_err) = if test {
                match ask(src, true) {
                    Ok(t) => (t, None),
                    Err(e) => (None, Some(cut(e, 100))),
                }
            } else {
                (None, None)
            };
            let mut v = match pick(stable, t) {
                Some((um, info, is_test)) => take(src, (um, info), is_test)?,
                None => json!({"state": "none", "ver": here, "src": src.label(), "test": test}),
            };
            v["test_err"] = json!(test_err);
            Ok(v)
        })();
        match r {
            Ok(v) => return v,
            Err(e) => errs.push(format!("{}: {}", src.label(), cut(e, 140))),
        }
    }
    // 정식판 목록을 어느 곳에서도 못 읽었다(맥용 파일이 빠진 정식판은 404, 2026-12-27) — 테스트판만이라도 받는다.
    // 더 새 테스트판이 없으면 실패 그대로 — 정식판은 모르는 것이라 '최신'이라고 하지 않는다
    if test && !stable_read {
        let stable_err = errs.join(" · ");
        for &src in order {
            match ask(src, true).and_then(|t| t.map(|t| take(src, t, true)).transpose()) {
                Ok(Some(mut v)) => {
                    v["stable_err"] = json!(stable_err);
                    return v;
                }
                Ok(None) => {}
                Err(e) => errs.push(format!("{} 테스트판: {}", src.label(), cut(e, 140))),
            }
        }
    }
    json!({"state": "error", "err": errs.join(" · ")})
}

/// 받아 둔 새 판으로 바꾸고 다시 켠다(이 프로그램은 끝난다).
/// Velopack 은 곧바로 exit(0) 해서 앱 끝내기(RunEvent::Exit — 대시보드 내리기)가 돌지 않는다. 이 앱이 띄운 대시보드(gn-server)가
/// current 안 파일 · DB 를 잡고 있으면 current 를 못 바꿔 옛 판으로 되돌아간다 — 먼저 내리고, 대시보드 자료도 current 밖으로(이름만)
pub fn apply() -> bool {
    let Some((um, info)) = READY.lock().unwrap().take() else {
        return false;
    };
    crate::dashlocal::stop();
    let app = app_dir();
    if let Some(root) = app.parent() {
        move_state_out(&app, root);
    }
    um.apply_updates_and_restart(&info).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relsrc::Src;

    #[test]
    fn 덮어쓰기_설치는_옛_폴더_자료를_새_판으로_옮긴다() {
        let base = std::env::temp_dir().join(format!("jaenan_reinst_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let new_root = base.join("JaenanGisang");
        let app = new_root.join("current");
        let old = base.join("JaenanGisang.Ab3dEfGh1jKlMn0p");
        let oapp = old.join("current");
        let w = |p: PathBuf, t: &str| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        // 새 판(실린 것만)
        w(app.join("기상보고서.exe"), "new");
        w(app.join("template/a.template"), "new");
        w(app.join(SHIPPED), "기상보고서.exe\ntemplate/a.template\n");
        // 옛 판 — 실린 것 + 사용자 자료
        w(oapp.join("기상보고서.exe"), "old");
        w(oapp.join("template/a.template"), "old");
        w(oapp.join(SHIPPED), "기상보고서.exe\ntemplate/a.template\n");
        w(oapp.join("main_prefs.json"), "prefs");
        w(oapp.join("dashboard/state/gnweather.db"), "db");
        w(old.join("notes/x.txt"), "note");
        w(old.join(".gisang/api_keys.txt"), "keys");
        w(oapp.join("보고서/2026-12-11.hwpx"), "rep");
        w(old.join("Update.exe"), "velo");
        w(old.join("packages/x.nupkg"), "velo");
        // 지나가는 다른 이름 — 고르지 않는다
        std::fs::create_dir_all(base.join("JaenanGisang.short/current")).unwrap();

        assert_eq!(old_root(&app).as_deref(), Some(old.as_path()));
        assert!(carry_install(&old, &app) >= 4);
        let r = |p: PathBuf| std::fs::read_to_string(p).unwrap();
        assert_eq!(r(app.join("main_prefs.json")), "prefs");
        assert_eq!(
            r(new_root.join("state/gnweather.db")),
            "db",
            "대시보드 자료는 current 밖으로"
        );
        assert!(!app.join("dashboard/state").exists());
        assert_eq!(r(app.join("보고서/2026-12-11.hwpx")), "rep");
        assert_eq!(r(app.join("template/a.template")), "new", "실린 것은 새 판");
        assert_eq!(r(app.join("기상보고서.exe")), "new");
        assert_eq!(r(new_root.join(".gisang/api_keys.txt")), "keys", "키 파일");
        assert_eq!(
            r(new_root.join("notes/x.txt")),
            "note",
            "설치 폴더 바로 아래 둔 것"
        );
        assert!(
            !new_root.join("Update.exe").exists() && !new_root.join("packages").exists(),
            "Velopack 것은 두고"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn 대시보드_자료는_한_번만_밖으로_옮기고_링크는_넘겨받지_않는다() {
        let base = std::env::temp_dir().join(format!("jaenan_state_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let app = base.join("current");
        std::fs::create_dir_all(app.join("dashboard/state")).unwrap();
        std::fs::write(app.join("dashboard/state/gnweather.db"), "db").unwrap();
        assert!(move_state_out(&app, &base));
        assert_eq!(
            std::fs::read_to_string(base.join("state/gnweather.db")).unwrap(),
            "db"
        );
        // 다시 — 새 자리가 있으면 옮기지 않고, 옛 자리에 또 생긴 실제 폴더(낡은 복사본)는 current 밖으로 비켜 둔다
        std::fs::create_dir_all(app.join("dashboard/state")).unwrap();
        std::fs::write(app.join("dashboard/state/gnweather.db"), "stale").unwrap();
        assert!(!move_state_out(&app, &base));
        assert!(set_aside_stale(&app, &base));
        assert!(!app.join("dashboard/state").exists());
        assert_eq!(
            std::fs::read_to_string(base.join("state/gnweather.db")).unwrap(),
            "db",
            "새 자리는 그대로"
        );
        let aside: Vec<_> = std::fs::read_dir(&base)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("state.old-"))
            .collect();
        assert_eq!(aside.len(), 1, "지우지 않고 비켜 둔다");
        std::fs::create_dir_all(app.join("dashboard/state")).unwrap();
        // 링크(윈도 정션 같은 것)는 따라 들어가 넘겨받지 않는다
        #[cfg(unix)]
        {
            std::fs::remove_dir_all(app.join("dashboard/state")).unwrap();
            std::os::unix::fs::symlink(base.join("state"), app.join("dashboard/state")).unwrap();
            assert!(!move_state_out(&app, &base), "링크는 옮기지 않는다");
            assert!(
                to_keep(&app).iter().all(|r| !r.contains("gnweather")),
                "{:?}",
                to_keep(&app)
            );
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn 만든_문서는_앱_폴더_밖으로_옮기고_같은_이름은_두다() {
        let d = std::env::temp_dir().join(format!("jaenan-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (app, root) = (d.join("current"), d.clone());
        for f in ["output/회의.hwpx", "output/사진/a.png", "output/겹침.hwpx"] {
            std::fs::create_dir_all(app.join(f).parent().unwrap()).unwrap();
            std::fs::write(app.join(f), "old").unwrap();
        }
        std::fs::create_dir_all(root.join("output")).unwrap();
        std::fs::write(root.join("output/겹침.hwpx"), "new").unwrap();
        assert_eq!(super::move_output_out(&app, &root), 2);
        assert_eq!(
            std::fs::read_to_string(root.join("output/회의.hwpx")).unwrap(),
            "old"
        );
        assert!(root.join("output/사진/a.png").is_file());
        assert_eq!(
            std::fs::read_to_string(root.join("output/겹침.hwpx")).unwrap(),
            "new",
            "새 자리 것이 이긴다"
        );
        assert!(
            app.join("output/겹침.hwpx").is_file(),
            "겹친 옛 것은 지우지 않고 둔다"
        );
        // 새 자리가 없으면 폴더째 옮긴다
        let _ = std::fs::remove_dir_all(root.join("output"));
        assert_eq!(super::move_output_out(&app, &root), 1);
        assert!(!app.join("output").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn 판_번호는_숫자로_비교한다() {
        assert!(super::ver_key("2026.12.121819") > super::ver_key("2026.12.91245"));
        assert!(super::ver_key("2027.1.10900") > super::ver_key("2026.12.312359"));
        assert_eq!(
            super::channel(false),
            if cfg!(target_os = "macos") {
                "osx"
            } else {
                "win"
            }
        );
        assert!(super::channel(true).ends_with("-test"));
    }

    /// 깔린 앱 흉내 — 임시 폴더에 판 정보와 빈 갱신 프로그램만. 받은 묶음은 그 아래 packages 로 간다
    fn fake_install(name: &str, ver: &str) -> velopack::locator::VelopackLocatorConfig {
        let d = std::env::temp_dir().join(format!("jaenan_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("packages")).unwrap();
        std::fs::write(d.join("Update.exe"), "").unwrap();
        std::fs::write(
            d.join("sq.version"),
            format!(
                "<package><metadata><id>JaenanGisang</id><version>{ver}</version>\
                 <channel>{}</channel><mainExe>a.exe</mainExe></metadata></package>",
                channel(false)
            ),
        )
        .unwrap();
        velopack::locator::VelopackLocatorConfig {
            UpdateExePath: d.join("Update.exe"),
            PackagesDir: d.join("packages"),
            ManifestPath: d.join("sq.version"),
            CurrentBinaryDir: d.clone(),
            RootAppDir: d,
            IsPortable: false,
        }
    }

    /// 가짜 배포 서버(루프백) — `up`(곳, 테스트판인가, 판)에 올린 목록 · 묶음만 200, 나머지는 404. 부른 길을 차례로 적는다
    fn fake_release(up: &[(Src, bool, &str)]) -> (String, std::sync::Arc<Mutex<Vec<String>>>) {
        use sha2::Digest;
        use std::io::{Read, Write};
        let mut files = std::collections::HashMap::new();
        for (src, test, ver) in up {
            let (dir, ch) = (place(*src, *test), channel(*test));
            let body = format!("가짜 묶음 {ver}").into_bytes();
            let name = format!("JaenanGisang-{ver}-{ch}-full.nupkg");
            let list = serde_json::json!({"Assets": [{
                "PackageId": "JaenanGisang", "Version": ver, "Type": "Full", "FileName": name,
                "SHA1": "", "SHA256": format!("{:X}", sha2::Sha256::digest(&body)), "Size": body.len(),
            }]});
            files.insert(
                format!("{dir}/releases.{ch}.json"),
                list.to_string().into_bytes(),
            );
            files.insert(format!("{dir}/{name}"), body);
        }
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let hits = std::sync::Arc::new(Mutex::new(vec![]));
        let h2 = hits.clone();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let (mut got, mut buf) = (Vec::new(), [0u8; 4096]);
                while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                    match c.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => got.extend_from_slice(&buf[..n]),
                    }
                }
                let req = String::from_utf8_lossy(&got).into_owned();
                let path = req.split(' ').nth(1).unwrap_or("").to_string();
                let (st, body) = match files.get(&path) {
                    Some(b) => ("200 OK", b.as_slice()),
                    None => ("404 Not Found", b"".as_slice()),
                };
                h2.lock().unwrap().push(path);
                let _ = write!(
                    c,
                    "HTTP/1.1 {st}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = c.write_all(body);
            }
        });
        (url, hits)
    }

    /// 가짜 서버 안 그 곳 · 채널의 자리
    fn place(src: Src, test: bool) -> String {
        format!("/{}/{}", src.label(), if test { "test" } else { "app" })
    }

    /// 프록시 없는 연결 — 같이 도는 시험이 HTTP_PROXY 를 죽은 자리로 바꿔 둔다(bangjae.rs)
    fn direct(secs: u64) -> reqwest::Client {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(secs))
            .no_proxy()
            .build()
            .unwrap()
    }

    /// 깔린 판 `here` 로 NAS → GitHub 차례로 확인 → (답, 받아 둔 묶음 이름, 부른 길)
    fn check_fake(
        name: &str,
        here: &str,
        test: bool,
        up: &[(Src, bool, &str)],
    ) -> (serde_json::Value, Vec<String>, Vec<String>) {
        let loc = fake_install(name, here);
        let (url, hits) = fake_release(up);
        let r = check_with(&[Src::Nas, Src::Github], test, false, |src, t, down| {
            let base = format!("{url}{}", place(src, t));
            let http = OsHttp {
                base,
                client: direct,
            };
            velopack::UpdateManager::new(http, options(t, down), Some(loc.clone()))
                .map_err(|e| e.to_string())
        });
        let got = std::fs::read_dir(&loc.PackagesDir)
            .unwrap()
            .flatten()
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .filter(|f| f.ends_with(".nupkg"))
            .collect();
        let _ = std::fs::remove_dir_all(&loc.RootAppDir);
        let hits = hits.lock().unwrap().clone();
        (r, got, hits)
    }

    /// 2026-12-27 — GitHub 가 맥 빌드 장비를 내주지 않아 정식판에 맥용 파일이 빠졌더니(목록 404) 멀쩡한 테스트판도 못 받았다
    #[test]
    fn 정식판_목록이_아무_데도_없어도_테스트판은_받는다() {
        let (old, new) = ("2026.12.220958", "2026.12.272147");
        let (r, got, _) = check_fake("upd_test", old, true, &[(Src::Nas, true, new)]);
        assert_eq!(r["state"], "ready", "{r}");
        assert_eq!((&r["ver"], &r["here"]), (&new.into(), &old.into()));
        assert_eq!((&r["test"], &r["src"]), (&true.into(), &"NAS".into()));
        assert!(r["stable_err"].as_str().unwrap().contains("404"), "{r}");
        assert_eq!(
            got,
            [format!("JaenanGisang-{new}-{}-full.nupkg", channel(true))]
        );
        // NAS 거울이 아직 옛 테스트판이면(10분마다 받는다) GitHub 에서
        let up = [(Src::Nas, true, "2026.12.190437"), (Src::Github, true, new)];
        let (r, got, _) = check_fake("upd_late", old, true, &up);
        assert_eq!((&r["ver"], &r["src"]), (&new.into(), &"GitHub".into()));
        assert_eq!(got.len(), 1);
    }

    /// 정식판을 읽는 곳이 하나라도 있으면 거기서 둘 중 새 것 — 먼저 물은 곳의 옛 테스트판을 덥석 받지 않는다
    #[test]
    fn 정식판을_읽는_곳이_있으면_거기서_고른다() {
        let up = [
            (Src::Nas, true, "2026.12.250900"),
            (Src::Github, false, "2026.12.271914"),
            (Src::Github, true, "2026.12.250900"),
        ];
        let (r, _, hits) = check_fake("upd_pick", "2026.12.220958", true, &up);
        assert_eq!(r["ver"], "2026.12.271914", "{r}");
        assert_eq!((&r["test"], &r["src"]), (&false.into(), &"GitHub".into()));
        assert!(!hits.iter().any(|h| h.starts_with(&place(Src::Nas, true))));
    }

    /// 정식판을 못 물었으면 '최신'이라고 하지 않는다 — 더 새 테스트판이 없을 때도, 테스트판을 안 받는 PC 도
    #[test]
    fn 정식판을_모르면_최신이라고_하지_않는다() {
        let now = "2026.12.272147";
        let (r, got, _) = check_fake("upd_none", now, true, &[(Src::Nas, true, now)]);
        assert_eq!(r["state"], "error", "{r}");
        assert!(
            r["err"].as_str().unwrap().starts_with("NAS: HTTP 404"),
            "{r}"
        );
        assert!(got.is_empty());
        // 체크를 안 켰으면 테스트 채널은 묻지도 않는다
        let up = [(Src::Nas, true, now), (Src::Github, true, now)];
        let (r, got, hits) = check_fake("upd_off", "2026.12.220958", false, &up);
        assert_eq!(r["state"], "error", "{r}");
        assert_eq!(hits.len(), 2, "정식판 목록만 두 곳에: {hits:?}");
        assert!(got.is_empty() && !hits.iter().any(|h| h.contains("/test/")));
    }

    #[test]
    fn 옛_폴더가_없으면_아무것도_안_한다() {
        let base = std::env::temp_dir().join(format!("jaenan_reinst0_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("JaenanGisang/current")).unwrap();
        assert!(old_root(&base.join("JaenanGisang/current")).is_none());
        let _ = std::fs::remove_dir_all(&base);
    }
    #[test]
    fn 실린_것은_두고_만든_것과_키는_넘긴다() {
        let d = std::env::temp_dir().join(format!("jaenan_carry_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("template")).unwrap();
        std::fs::create_dir_all(d.join("logs")).unwrap();
        for f in [
            "기상보고서.exe",
            "template/a.template",
            "api_keys.txt",
            "main_prefs.json",
            "logs/x.csv",
        ] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        std::fs::write(
            d.join(SHIPPED),
            "기상보고서.exe\ntemplate/a.template\napi_keys.txt\n",
        )
        .unwrap();
        let mut k = to_keep(&d);
        k.sort();
        assert_eq!(k, ["api_keys.txt", "logs/x.csv", "main_prefs.json"]);
        // 대시보드 자료 복사본은 넘겨받지 않는다
        for f in [
            "dashboard/state.copy-0406/gnweather.db",
            "dashboard/state.bak/a",
            "dashboard/state/b",
        ] {
            std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
            std::fs::write(d.join(f), "x").unwrap();
        }
        std::fs::create_dir_all(d.join("dashboard/gn-dashboard")).unwrap();
        std::fs::write(d.join("dashboard/gn-dashboard/VERSION"), "v").unwrap();
        let k2 = to_keep(&d);
        assert!(
            k2.iter().all(|r| !r.starts_with("dashboard/state")),
            "{k2:?}"
        );
        assert!(
            k2.contains(&"dashboard/gn-dashboard/VERSION".to_string()),
            "받아 둔 대시보드 묶음은 그대로"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
