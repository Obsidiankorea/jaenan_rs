//! 배포 거울(NAS) — 공개 배포 저장소(GitHub jaenan-report-release)의 릴리즈 파일을 이 서버에 받아 두고 `/release/…` 로 내준다.
//!
//! 행망 PC 는 github.com 이 막힐 때가 있다 — PC 앱 업데이트(Velopack)와 [런처 열기] 대시보드 묶음을 이 서버(NAS)에서 먼저 받는다.
//! - `/release/app/`       최신 정식 릴리즈 파일 전부(releases.win.json · *-full.nupkg · Setup.exe · Portable.zip …) — Velopack HttpSource 가 읽는 꼴
//! - `/release/dashboard/` 프리릴리즈 `dashboard` 파일 전부(gn-dashboard-<os>.zip · gn-dashboard-version.txt)
//! - `/release/test/`      프리릴리즈 `test`(테스트판 — 채널 win-test · osx-test, 설정 › 업데이트 '테스트판 미리 받기')
//! - `/release/status.json` 마지막 거울질 결과
//!
//! 10분마다 GitHub API(로그인 없이, 시간당 60번 한도 안)로 보고, 크기가 다른 것만 받는다. 목록 파일(releases.win.json ·
//! gn-dashboard-version.txt)은 **맨 끝에** 바꿔서, 받는 도중의 PC 가 반쪽짜리를 보지 않게 한다.
//! 내용은 이미 공개 저장소에 있는 것이라 열쇠 없이 내준다. 끄기: `RELEASE_MIRROR=0`.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};

const API: &str =
    "https://api.github.com/repos/Obsidiankorea/jaenan-report-release/releases?per_page=15";
const DASH_API: &str =
    "https://api.github.com/repos/Obsidiankorea/jaenan-report-release/releases/tags/dashboard";
const TEST_API: &str =
    "https://api.github.com/repos/Obsidiankorea/jaenan-report-release/releases/tags/test";
/// 테스트판 채널(윈도) 목록 파일 — deploy/windows/pack.ps1 -Test · app/src/update.rs
pub const TEST_LIST: &str = "releases.win-test.json";
const EVERY: Duration = Duration::from_secs(600);

pub fn dir(config: &Path) -> PathBuf {
    config.join("release")
}

/// `/release/` 아래 경로로 쓸 수 있는가 — 영숫자 · `._-` 와 `/` 만, 빈 칸 · 점으로 시작하는 칸 없이
pub fn safe_rel(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 200
        && p.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c))
        && p.split('/').all(|s| !s.is_empty() && !s.starts_with('.'))
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent("jaenan-release-mirror")
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(900))
        .build()?)
}

/// 릴리즈 하나의 파일들 — 이름 → (받을 주소, 크기)
fn assets(r: &Value) -> HashMap<String, (String, u64)> {
    r["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let n = a["name"].as_str()?;
            safe_rel(n).then(|| {
                (
                    n.to_string(),
                    (
                        a["browser_download_url"]
                            .as_str()
                            .unwrap_or_default()
                            .to_string(),
                        a["size"].as_u64().unwrap_or(0),
                    ),
                )
            })
        })
        .collect()
}

async fn fetch_to(c: &reqwest::Client, url: &str, to: &Path) -> Result<()> {
    let tmp = to.with_extension("part");
    let mut r = c.get(url).send().await?.error_for_status()?;
    let mut f = tokio::fs::File::create(&tmp).await?;
    use tokio::io::AsyncWriteExt;
    while let Some(b) = r.chunk().await? {
        f.write_all(&b).await?;
    }
    f.flush().await?;
    drop(f);
    tokio::fs::rename(&tmp, to).await?;
    Ok(())
}

/// 릴리즈 하나를 폴더에 맞춘다 — `last` 는 맨 끝에 바꾸는 목록 파일. 돌려주는 것 = 새로 받은 파일 수
async fn sync(c: &reqwest::Client, rel: &Value, to: &Path, last: &str) -> Result<usize> {
    let want = assets(rel);
    if !want.contains_key(last) {
        return Err(anyhow!("{last} 가 없는 릴리즈"));
    }
    tokio::fs::create_dir_all(to).await?;
    let mut got = 0;
    // 목록 파일(releases.<채널>.json · RELEASES)은 판이 바뀌어도 크기가 같을 수 있다 — 크기로 거르지 않고 맨 끝에 늘 새로
    let is_list = |n: &str| {
        n == last || n == "RELEASES" || (n.starts_with("releases.") && n.ends_with(".json"))
    };
    let mut names: Vec<&String> = want.keys().filter(|n| !is_list(n)).collect();
    names.sort();
    for n in names {
        let (url, size) = &want[n];
        let p = to.join(n);
        let have = tokio::fs::metadata(&p).await.map(|m| m.len()).ok();
        if have != Some(*size) {
            fetch_to(c, url, &p).await.with_context(|| n.clone())?;
            got += 1;
        }
    }
    // 목록 파일은 늘 새로(작다) — 내용이 바뀌었을 수 있다. 맥(releases.osx.json)은 윈도 다음에 따로 올라온다
    let mut lists: Vec<&String> = want.keys().filter(|n| is_list(n) && *n != last).collect();
    lists.sort();
    lists.push(
        want.get_key_value(last)
            .map(|(k, _)| k)
            .expect("위에서 확인"),
    );
    for n in lists {
        fetch_to(c, &want[n].0, &to.join(n))
            .await
            .with_context(|| n.clone())?;
    }
    // 이 릴리즈에 없는 옛 파일은 지운다(받다 만 .part 도)
    let mut rd = tokio::fs::read_dir(to).await?;
    while let Some(e) = rd.next_entry().await? {
        let n = e.file_name().to_string_lossy().to_string();
        if !want.contains_key(&n) && e.file_type().await.is_ok_and(|t| t.is_file()) {
            let _ = tokio::fs::remove_file(e.path()).await;
        }
    }
    Ok(got)
}

/// 한 번 — 최신 정식 릴리즈(app) · dashboard 프리릴리즈
pub async fn mirror_once(c: &reqwest::Client, root: &Path) -> Result<Value> {
    let get = |u: &'static str| async move {
        let b = c
            .get(u)
            .header("accept", "application/vnd.github+json")
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        anyhow::Ok(serde_json::from_slice::<Value>(&b)?)
    };
    let rels: Vec<Value> = serde_json::from_value(get(API).await?)?;
    let app = rels
        .iter()
        .filter(|r| {
            !r["prerelease"].as_bool().unwrap_or(true) && !r["draft"].as_bool().unwrap_or(true)
        })
        .find(|r| assets(r).contains_key("releases.win.json"))
        .ok_or_else(|| anyhow!("releases.win.json 이 든 정식 릴리즈가 없다"))?;
    let n_app = sync(c, app, &root.join("app"), "releases.win.json").await?;
    // ⚠️ 목록은 만든 날 차례라 오래된 고정 릴리즈 dashboard 가 앞 15개에 안 든다 — 태그로 따로 묻는다(12-10)
    let n_dash = match get(DASH_API).await {
        Ok(d) => sync(c, &d, &root.join("dashboard"), "gn-dashboard-version.txt").await?,
        Err(e) => {
            tracing::warn!("[release] dashboard 릴리즈를 못 물었다: {e:#}");
            0
        }
    };
    // 테스트판 — 없을 수도 있다(404 면 거울도 비운다: 내린 테스트판을 계속 내주지 않게)
    let (n_test, test_ver) = match get(TEST_API).await {
        Ok(t) => (
            sync(c, &t, &root.join("test"), TEST_LIST).await?,
            t["name"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(80)
                .collect::<String>(),
        ),
        Err(e) => {
            if e.downcast_ref::<reqwest::Error>()
                .and_then(|x| x.status())
                .is_some_and(|s| s.as_u16() == 404)
            {
                let _ = tokio::fs::remove_dir_all(root.join("test")).await;
            } else {
                tracing::warn!("[release] test 릴리즈를 못 물었다: {e:#}");
            }
            (0, String::new())
        }
    };
    let dash_ver = tokio::fs::read_to_string(root.join("dashboard/gn-dashboard-version.txt"))
        .await
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    Ok(json!({
        "ok": true,
        "app": app["tag_name"],
        "dashboard": dash_ver,
        "test": test_ver,
        "new_files": n_app + n_dash + n_test,
    }))
}

/// 10분마다 — 결과는 status.json(실패해도 있던 파일은 그대로 내준다)
pub async fn run(config: PathBuf) {
    if std::env::var("RELEASE_MIRROR").is_ok_and(|v| v.trim() == "0") {
        return;
    }
    let root = dir(&config);
    let c = match client() {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("[release] 시작 못 함: {e}");
            return;
        }
    };
    loop {
        let at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
        let mut st = match mirror_once(&c, &root).await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("[release] 거울질 실패: {e:#}");
                json!({"ok": false, "err": format!("{e:#}").chars().take(300).collect::<String>()})
            }
        };
        st["at"] = json!(at);
        if tokio::fs::create_dir_all(&root).await.is_ok() {
            let _ = tokio::fs::write(
                root.join("status.json"),
                serde_json::to_vec_pretty(&st).unwrap_or_default(),
            )
            .await;
        }
        tokio::time::sleep(EVERY).await;
    }
}

pub fn ctype(p: &str) -> &'static str {
    if p.ends_with(".json") {
        "application/json"
    } else if p.ends_with(".txt") || p.ends_with("RELEASES") {
        "text/plain; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 경로는_거울_안에서만() {
        assert!(safe_rel("app/releases.win.json"));
        assert!(safe_rel("dashboard/gn-dashboard-windows-x64.zip"));
        assert!(!safe_rel("../config/api_keys.txt"));
        assert!(!safe_rel("app/../../x"));
        assert!(!safe_rel("app//x"));
        assert!(!safe_rel(".hidden"));
        assert!(!safe_rel("app/a b"));
        assert!(!safe_rel(""));
    }

    #[test]
    fn 릴리즈_파일_목록() {
        let r = json!({"assets": [
            {"name": "releases.win.json", "browser_download_url": "https://x/r", "size": 10},
            {"name": "../evil", "browser_download_url": "https://x/e", "size": 1},
        ]});
        let a = assets(&r);
        assert_eq!(a.len(), 1);
        assert_eq!(a["releases.win.json"], ("https://x/r".to_string(), 10));
    }
}
