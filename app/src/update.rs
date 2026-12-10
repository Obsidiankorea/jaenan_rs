//! 설치판(Velopack) 업데이트 — 확인 · 받기 · 적용, 그리고 업데이트 때 사용자 파일 넘겨받기. 파이썬 `appupdate.py` 와 같은 규칙.
//!
//! 맥 설치판(/Applications/….app)은 쓰는 자리가 앱 묶음 밖(~/Library/Application Support/JaenanGisang — home.rs)이라
//! 넘겨받기가 없다 — 업데이트는 목록 releases.osx.json(채널 osx)을 같은 곳에서 읽는다.
//!
//! 설치 폴더(%LOCALAPPDATA%\JaenanGisang)
//!   current\   앱(기상보고서.exe = 이 Rust 판, template\ …) — ⚠️ 업데이트 때 **통째로 새 판으로 바뀐다**
//!   _carry\    업데이트 동안 잠깐 맡겨 두는 곳 — 새 판이 뜨면 도로 가져가고 지운다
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

fn carry_dir(app: &Path) -> PathBuf {
    app.parent().unwrap_or(app).join("_carry")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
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

/// main 맨 앞 — Velopack 신호(설치 · 업데이트 · 제거)를 받고, 걸린 신호면 여기서 끝난다.
/// 업데이트 고리가 못 돌았어도(파이썬 판에서 넘어온 첫 실행 등) 켤 때 한 번 더 되가져온다
pub fn startup() {
    let v = velopack::VelopackApp::build();
    #[cfg(windows)] // 업데이트 고리는 윈도에만 있다(맥 개발 빌드도 컴파일되게)
    let v = v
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
            let r = crate::server::client(60)
                .get(&url)
                .send()
                .await
                .map_err(vp_err)?;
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
            let mut r = crate::server::client(3600)
                .get(&url)
                .send()
                .await
                .map_err(vp_err)?;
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

/// 받는 곳 하나로 — 시험 폴더(GISANG_UPDATE_SOURCE)가 있으면 그것만.
/// NAS = 보고서 서버 배포 거울 `/release/app/`(Velopack HttpSource 꼴), GitHub = 공개 배포 저장소(relsrc.rs)
fn manager(src: crate::relsrc::Src) -> Result<velopack::UpdateManager, String> {
    use crate::relsrc::Src;
    let r = match std::env::var("GISANG_UPDATE_SOURCE")
        .ok()
        .filter(|s| !s.trim().is_empty())
    {
        Some(dir) => {
            velopack::UpdateManager::new(velopack::sources::FileSource::new(dir.trim()), None, None)
        }
        None => match src {
            Src::Nas => velopack::UpdateManager::new(
                OsHttp {
                    base: format!("{}/app", crate::relsrc::nas_base()),
                },
                None,
                None,
            ),
            // 최신 정식 릴리즈(프리릴리즈 dashboard 는 빠진다) — GitHub API 를 거치지 않고 파일 주소로
            Src::Github => velopack::UpdateManager::new(
                OsHttp {
                    base: format!("{RELEASE_REPO}/releases/latest/download"),
                },
                None,
                None,
            ),
        },
    };
    r.map_err(|e| e.to_string())
}

/// 지금 판(설치판이면 Velopack 판 번호)
pub fn current_version() -> Option<String> {
    installed()
        .then(|| {
            manager(crate::relsrc::Src::Nas)
                .ok()
                .map(|m| m.get_current_version_as_string())
        })
        .flatten()
}

/// → {state: none | ready | not-installed | error, ver, here, err, src}. 새 판이 있으면 받아 둔다(바뀌는 것은 다음 켤 때 · apply).
/// 고른 곳(설정 › 업데이트, 기본 NAS)을 먼저 묻고, 묻기 · 받기가 안 되면 다른 곳으로 — 행망에서 github.com 이 막힐 때가 있다
pub fn check_and_download() -> serde_json::Value {
    use serde_json::json;
    if !installed() && std::env::var("GISANG_UPDATE_SOURCE").is_err() {
        return json!({"state": "not-installed"});
    }
    let mut errs = vec![];
    for src in crate::relsrc::order() {
        let r = (|| -> Result<serde_json::Value, String> {
            let um = manager(src)?;
            let here = um.get_current_version_as_string();
            match um.check_for_updates().map_err(|e| e.to_string())? {
                velopack::UpdateCheck::UpdateAvailable(info) => {
                    um.download_updates(&info, None)
                        .map_err(|e| e.to_string())?;
                    let ver = info.TargetFullRelease.Version.clone();
                    *READY.lock().unwrap() = Some((um, *info));
                    Ok(json!({"state": "ready", "ver": ver, "here": here, "src": src.label()}))
                }
                _ => Ok(json!({"state": "none", "ver": here, "src": src.label()})),
            }
        })();
        match r {
            Ok(v) => return v,
            Err(e) => errs.push(format!(
                "{}: {}",
                src.label(),
                e.chars().take(140).collect::<String>()
            )),
        }
    }
    json!({"state": "error", "err": errs.join(" · ")})
}

/// 받아 둔 새 판으로 바꾸고 다시 켠다(이 프로그램은 끝난다)
pub fn apply() -> bool {
    let Some((um, info)) = READY.lock().unwrap().take() else {
        return false;
    };
    um.apply_updates_and_restart(&info).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let _ = std::fs::remove_dir_all(&d);
    }
}
