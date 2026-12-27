//! [런처 열기] — 경남 기상 대시보드(gn-server, 저장소 gngsmap_rs)를 **이 PC 에서** 띄운다(윈도 · 맥).
//!
//! - 프로그램: 처음 누를 때 NAS(보고서 서버 배포 거울, 기본) 또는 공개 배포 저장소의 고정 릴리즈 `dashboard` 에서 이 운영체제 묶음을 받아
//!   앱 폴더 `dashboard/gn-dashboard/` 에 풀어 둔다. 누를 때마다 `gn-dashboard-version.txt` 와 견주어 새 판이면 다시 받는다
//!   (못 물어보면 있는 것으로 띄운다).
//! - 자료 받는 곳(대시보드 판 '자료를 어디서 받을까요'):
//!   - `kma` 자체 API — 이 PC 가 기상청 API허브에서 직접 수집(키 = 이 PC 공용 키 파일, `GN_KEYS_FILE` 로 넘김 — 앱은 값을 읽어 넘기지 않는다).
//!     DB · 수집 자료는 윈도 설치판이면 설치 폴더 바로 아래 `state\`(current 밖 — 업데이트에 끼지 않는다, update::dash_state_dir),
//!     그 밖(개발 · 맥)은 `dashboard/state/`.
//!   - `server` gisang.day — 수집 없이 서버가 받아 둔 것을 서버 읽기 열쇠(`GN_SERVER_KEY`)로 받아 보여 준다(gn-server `GN_ORIGIN`, 보기만).
//!   - **당분간 서버 경유**(`source::VIA_SERVER`, 2026-12-26 기상청 API 호출 한도 초과) 동안은 무엇을 골랐든 `server` 로만 띄운다([`open`]).
//!     하나만 다르다 — 나스가 정말 멈춘 것을 지킴이(panels2.rs `watch`)가 확인하면 `kma` 로 띄우며 `GN_SELF_OK=1` 을 준다
//!     (대시보드 프로그램의 같은 막기 gngsmap_rs `server/src/via.rs` 가 이것을 보고 비켜 준다).
//! - 늘 127.0.0.1 에만 연다(이 PC 에서만). 앱을 닫으면 이 앱이 띄운 대시보드도 내린다(`stop`). 앱이 죽거나 강제로 꺼져 남은 것은
//!   다음에 앱을 켤 때(panels2.rs `sweep_left`) · 다시 띄울 때 내린다([`clear_port`] — 이 앱 자리의 프로그램만).
//! - 자체 API 로 못 띄우면 서버에서 받는 것으로 되돌려 띄우고, 서버로 되돌리지 못하면 자체 API 는 남기지 않고 내린다([`after_fail`]).
//! - 기록: `dashboard/dashboard.log`(대시보드가 낸 글 — 키 값은 대시보드가 찍지 않는다).

use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
    time::Duration,
};

use serde_json::{Value, json};

use crate::home;
use jaenan_core::source::VIA_SERVER;

// 받는 곳은 relsrc.rs — NAS(보고서 서버 배포 거울, 기본) 먼저, 안 되면 GitHub 고정 릴리즈 `dashboard`
pub const PORT: u16 = 8012;

struct Run {
    child: Child,
    mode: String,
    /// 스방도 모으나(행망 PC 에서 띄웠을 때)
    bj: bool,
}
static RUN: Mutex<Option<Run>> = Mutex::new(None);
static BUSY: Mutex<String> = Mutex::new(String::new());
/// 마지막으로 띄우지 못한 까닭 — 제대로 뜨면 지운다(대시보드 판이 한 줄로 보인다)
static WHY: Mutex<String> = Mutex::new(String::new());

/// 이 PC 묶음 이름 — 없으면 아직 안 되는 운영체제
fn asset() -> Option<&'static str> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Some("windows-x64")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("macos-arm64")
    } else {
        None
    }
}
fn dir() -> PathBuf {
    home::root().join("dashboard")
}
fn prog_dir() -> PathBuf {
    dir().join("gn-dashboard")
}
fn exe() -> PathBuf {
    prog_dir().join(if cfg!(windows) {
        "gn-server.exe"
    } else {
        "gn-server"
    })
}
fn local_version() -> Option<String> {
    std::fs::read_to_string(prog_dir().join("VERSION"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
pub fn url(path: &str) -> String {
    format!("http://127.0.0.1:{PORT}{path}")
}
pub fn busy(s: &str) {
    *BUSY.lock().unwrap() = s.into();
}

pub fn why(s: &str) {
    *WHY.lock().unwrap() = s.into();
}

/// 묶음 받기 · 풀기 — 새 판이 없으면 그대로. 못 물어봐도 있는 것이 있으면 그것으로
async fn ensure() -> Result<(), String> {
    let name = asset().ok_or("이 운영체제용 대시보드는 아직 없습니다(윈도 64비트 · 맥만)")?;
    let have = local_version().filter(|_| exe().is_file());
    busy("새 판 확인 중…");
    // 고른 곳(기본 NAS) 먼저 판 번호를 묻고, 못 물으면 다른 곳 — 행망에서 github.com 이 막힐 때가 있다
    let mut latest = None;
    let mut order = crate::relsrc::order().to_vec();
    for (i, src) in order.clone().into_iter().enumerate() {
        if let Ok(r) = crate::server::client(15)
            .get(format!("{}/gn-dashboard-version.txt", src.dash_base()))
            .send()
            .await
            && r.status().is_success()
            && let Some(t) = r
                .text()
                .await
                .ok()
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
        {
            latest = Some(t);
            order.rotate_left(i); // 답한 곳부터 받는다
            break;
        }
    }
    match (&have, &latest) {
        (Some(h), Some(l)) if h == l => return Ok(()),
        (Some(_), None) => return Ok(()), // 못 물어봄 — 있는 것으로
        (None, None) => {
            return Err(
                "대시보드 묶음을 받을 수 없습니다 — NAS(기상 서버 주소) · github.com 둘 다 닿지 않습니다".into(),
            );
        }
        _ => {}
    }
    busy("대시보드 내려받는 중…");
    let mut errs = vec![];
    let mut got = None;
    for src in order {
        let r = match crate::server::client(600)
            .get(format!("{}/gn-dashboard-{name}.zip", src.dash_base()))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                errs.push(format!("{} HTTP {}", src.label(), r.status().as_u16()));
                continue;
            }
            Err(e) => {
                errs.push(format!("{} {e}", src.label()));
                continue;
            }
        };
        match r.bytes().await {
            Ok(b) => {
                got = Some(b);
                break;
            }
            Err(e) => errs.push(format!("{} 받다 끊김 {e}", src.label())),
        }
    }
    let b = match got {
        Some(b) => b,
        // 새 판이 있는 줄은 알지만 못 받았다 — 있는 것으로(받는 곳을 바꾸는 일이 이것 때문에 막히지 않게)
        None if have.is_some() => return Ok(()),
        None => return Err(format!("내려받지 못했습니다 — {}", errs.join(" · "))),
    };
    busy("푸는 중…");
    stop(); // 돌던 옛 판을 내리고 바꿔 끼운다
    let d = dir();
    tauri::async_runtime::spawn_blocking(move || unpack(&b, &d))
        .await
        .map_err(|e| e.to_string())?
}

/// zip → dashboard/gn-dashboard(옛 것은 지우고). 묶음 밖으로 나가는 이름은 건너뛴다(enclosed_name)
fn unpack(b: &[u8], d: &Path) -> Result<(), String> {
    let tmp = d.join("gn-dashboard.new");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b))
        .map_err(|e| format!("묶음이 깨졌습니다 — {e}"))?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = f.enclosed_name() else {
            continue;
        };
        // 묶음 안 첫 폴더(gn-dashboard/)는 떼고 tmp 에
        let rel: PathBuf = rel.components().skip(1).collect();
        if rel.as_os_str().is_empty() {
            continue;
        }
        let p = tmp.join(&rel);
        if f.is_dir() {
            std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&p).map_err(|e| e.to_string())?;
        std::io::copy(&mut f, &mut out).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if let Some(m) = f.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(m & 0o755));
        }
    }
    let dst = d.join("gn-dashboard");
    let _ = std::fs::remove_dir_all(&dst);
    std::fs::rename(&tmp, &dst).map_err(|e| format!("바꿔 끼우지 못했습니다 — {e}"))?;
    Ok(())
}

/// 받아 둔 대시보드 묶음이 있나(한 번이라도 [런처 열기]를 했나) — 앱을 켤 때 자동으로 띄울지
pub fn has_bundle() -> bool {
    local_version().is_some() && exe().is_file()
}

/// 이 앱이 띄운 대시보드가 돌고 있으면 그 받는 곳(kma · server)
pub fn running_mode() -> Option<String> {
    alive()
}

/// 돌고 있나(끝났으면 치운다)
fn alive() -> Option<String> {
    let mut g = RUN.lock().unwrap();
    let r = g.as_mut()?;
    match r.child.try_wait() {
        Ok(None) => Some(r.mode.clone()),
        _ => {
            *g = None;
            None
        }
    }
}

pub fn stop() {
    if let Some(mut r) = RUN.lock().unwrap().take() {
        let _ = r.child.kill();
        let _ = r.child.wait();
    }
}

/// 띄우기 — mode "kma"(자체 API) · "server"(gisang.day). 떠서 답하면 브라우저로 지도를 연다.
/// `nas_dead` = 나스가 멈춘 것을 확인했다 — 당분간 서버 경유 동안에도 자체 API 로 띄울 수 있다.
/// Err 여도 지도는 떠 있을 수 있다 — 자체 API 로 못 띄워 서버에서 받는 것으로 되돌린 때(글 끝에 그렇게 적는다)
pub async fn open(mode: &str, server: &str, nas_dead: bool) -> Result<(), String> {
    let r = open_or_back(mode_for(mode, VIA_SERVER, nas_dead), server, nas_dead).await;
    why(r.as_ref().err().map_or("", |e| e));
    r
}
async fn open_or_back(mode: &str, server: &str, nas_dead: bool) -> Result<(), String> {
    let Err(e) = start(mode, server, nas_dead).await else {
        return Ok(());
    };
    match after_fail(mode, alive().as_deref()) {
        Next::Leave => Err(e),
        Next::Stop => {
            stop();
            Err(e)
        }
        Next::Server => match start("server", server, false).await {
            Ok(()) => Err(format!(
                "{e} — 지도는 서버에서 받는 것으로 되돌려 띄웠습니다"
            )),
            Err(_) => Err(e),
        },
    }
}

/// 띄우지 못한 뒤에 할 일
#[derive(Debug, PartialEq)]
enum Next {
    Leave,
    Stop,
    Server,
}

/// `want` 로 띄우다 실패했고 지금 `now` 가 떠 있다. 자체 API 로 못 띄워 지도가 꺼졌으면 서버에서 받는 것으로,
/// 서버로 되돌리다 실패했는데 자체 API 가 그대로면 내린다 — 나스가 살아 있는 동안 이 PC 가 기상청을 부르지 않게
fn after_fail(want: &str, now: Option<&str>) -> Next {
    match (want, now) {
        ("kma", None) => Next::Server,
        ("server", Some("kma")) => Next::Stop,
        _ => Next::Leave,
    }
}

async fn start(mode: &str, server: &str, nas_dead: bool) -> Result<(), String> {
    if alive().as_deref() == Some(mode) && answers().await {
        return Ok(());
    }
    if alive().is_none() {
        clear_left().await?;
    }
    // 떠 있는 지도를 내리기 전에 — 열쇠 · 자료 폴더 · 묶음부터 본다. 여기서 안 되면 떠 있던 것은 그대로다
    let (mut c, bj_on) = command(mode, server, nas_dead).await?;
    ensure().await?;
    stop();
    let d = dir();
    let log = std::fs::File::create(d.join("dashboard.log")).map_err(|e| e.to_string())?;
    let log2 = log.try_clone().map_err(|e| e.to_string())?;
    c.stdin(Stdio::null()).stdout(log).stderr(log2);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // 검은 창 없이
    }
    busy("띄우는 중…");
    let child = c
        .spawn()
        .map_err(|e| format!("대시보드를 띄우지 못했습니다 — {e}"))?;
    *RUN.lock().unwrap() = Some(Run {
        child,
        mode: mode.into(),
        bj: bj_on,
    });
    for _ in 0..60 {
        if answers().await {
            return Ok(());
        }
        if alive().is_none() {
            return Err(format!(
                "대시보드가 바로 꺼졌습니다 — 기록: {}",
                d.join("dashboard.log").display()
            ));
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Err("대시보드가 30초 안에 답하지 않습니다 — 잠시 뒤 다시 누르세요".into())
}

/// 띄울 명령(환경변수까지) · 스방도 모으나 — 열쇠가 없거나 자료 폴더를 못 만들면 까닭. 아직 아무것도 띄우거나 내리지 않는다
async fn command(mode: &str, server: &str, nas_dead: bool) -> Result<(Command, bool), String> {
    let mut c = Command::new(exe());
    let state = state_dir();
    std::fs::create_dir_all(&state).map_err(|e| e.to_string())?;
    c.current_dir(prog_dir())
        .env("GN_BIND", format!("127.0.0.1:{PORT}"))
        .env("GN_STATIC", prog_dir().join("static"))
        .env("GN_LAW_WATCH", prog_dir().join("law_watch.json"))
        .env("NO_COLOR", "1")
        .env("RUST_LOG", "info");
    // 행망 PC(스방 서버에 닿음)면 스방도 이 PC 대시보드가 모은다 — 어느 받는 곳이든(gisang.day 모드에서는 스방 경로만 이 PC 자료로)
    let bj = tauri::async_runtime::spawn_blocking(|| {
        crate::bangjae::reachable().then(crate::bangjae::credentials)
    })
    .await
    .ok()
    .flatten();
    let bj_on = bj.is_some();
    if let Some(cred) = bj {
        c.env("GN_BANGJAE", "1")
            .env("GN_BANGJAE_URL", crate::bangjae::base())
            .env("GN_STATE", &state);
        if let Some((id, pw)) = cred {
            c.env("GN_BANGJAE_ID", id).env("GN_BANGJAE_PW", pw); // 계정 없이도 부른다(내부망은 로그인 없이 오는 자리가 있다)
        }
    }
    match mode {
        "server" => {
            let key = crate::kma::dash_key(server);
            if key.is_empty() {
                return Err(
                    "서버 읽기 열쇠(GN_SERVER_KEY)가 없습니다 — 설정 › API 키에 넣으세요".into(),
                );
            }
            c.env("GN_ORIGIN", server.trim().trim_end_matches('/'))
                .env("GN_ORIGIN_KEY", key);
            // 자가 점검 보고(gn-server pccheck) — 있으면 넘긴다(없으면 대시보드가 같은 키 파일을 한 번 더 찾아보고, 없으면 보내지 않는다)
            let rk = home::key("GN_PC_REPORT_KEY");
            if !rk.is_empty() {
                c.env("GN_PC_REPORT_KEY", rk);
            }
        }
        _ => {
            if home::key("ORG_API_KEY").is_empty() {
                return Err(
                    "기상청 API허브 키(ORG_API_KEY)가 없습니다 — 설정 › API 키에 넣으세요".into(),
                );
            }
            // 대시보드 프로그램은 이 파일에서만 키를 읽는다 — 못 열면 떠도 아무것도 모으지 못한다
            let kf = home::key_file_now();
            std::fs::File::open(&kf)
                .map_err(|e| format!("키 파일을 열지 못했습니다({}) — {e}", kf.display()))?;
            let kma = crate::kma::kma_base().await; // 기관 계정 · 일반 계정 — 키에 맞는 주소
            if nas_dead {
                c.env("GN_SELF_OK", "1"); // 나스가 멈춘 것을 확인했다 — 대시보드(via.rs)가 막지 않는다
            }
            c.env("GN_STATE", &state)
                .env("GN_KEYS_FILE", kf)
                .env("GN_UPSTREAM", "http://127.0.0.1:9")
                .env("GN_NO_PYTHON", "1")
                .env("GN_WRITE", "1")
                .env("GN_COLLECT_ALL", "1")
                .env("GN_COLLECT_LIVE", "1")
                .env("GN_COLLECT_KMA_BASE", kma)
                .env("GN_COLLECT_NURI_BASE", "https://www.weather.go.kr")
                .env("GN_KMA_PASS", "1")
                .env("GN_KMA_PASS_LIVE", "1")
                .env("GN_KMA_PASS_URL", kma);
            // 키가 있는 것만 더 켠다(없으면 그 레이어는 비어 있다)
            if !home::key("HRFCO_KEY").is_empty() {
                c.env("GN_RIVER", "1")
                    .env("GN_RIVER_LIVE", "1")
                    .env("GN_RIVER_URL", "https://api.hrfco.go.kr")
                    .env("GN_RIVER_CUTOVER", "1");
            }
            if !home::key("DATA_GO_KR_KEY").is_empty() {
                c.env("GN_TIDE", "1").env("GN_TIDE_LIVE", "1").env(
                    "GN_TIDE_URL",
                    "https://apis.data.go.kr/1192136/surveyTideLevel/GetSurveyTideLevelApiService",
                );
            }
            if !home::key("VWORLD_KEY").is_empty() {
                c.env("GN_VWORLD_TILE_LIVE", "1")
                    .env("GN_VWORLD_TILE_URL", "https://api.vworld.kr/req/wmts/1.0.0");
            }
        }
    }
    Ok((c, bj_on))
}

/// 실제로 띄울 받는 곳 — 당분간 서버 경유 동안 자체 API 는 PC 마다 하루 만 번 넘게 부른다. 나스가 멈췄을 때만
fn mode_for(mode: &str, via: bool, nas_dead: bool) -> &str {
    if via && !nas_dead { "server" } else { mode }
}

/// 이 PC 대시보드 자료(DB · 받아 둔 격자) 폴더
pub fn state_dir() -> PathBuf {
    crate::update::dash_state_dir().unwrap_or_else(|| dir().join("state"))
}

/// 폴더 안 파일 크기 합 — 링크 안으로는 들어가지 않는다
fn size_of(d: &Path) -> u64 {
    std::fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => size_of(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

/// 자료 폴더 위치 · 크기(대시보드 판 '이 PC 자료')
pub fn store() -> Value {
    store_of(&state_dir())
}
fn store_of(d: &Path) -> Value {
    let db: u64 = ["", "-wal", "-shm"]
        .iter()
        .filter_map(|x| std::fs::metadata(d.join(format!("gnweather.db{x}"))).ok())
        .map(|m| m.len())
        .sum();
    json!({"dir": d.to_string_lossy(), "db": d.join("gnweather.db").to_string_lossy(),
           "exists": d.is_dir(), "db_bytes": db, "total_bytes": size_of(d)})
}

/// 수집 자료 비우기 — 대시보드를 내리고 대시보드 프로그램의 `clear-collected` 를 한 번 부른다(수집 표만 비운다 — 설정 ·
/// 게시물 같은 것은 남는다). 다시 띄우는 것은 부르는 쪽
pub async fn clear() -> Result<(), String> {
    let r = clear_inner().await;
    idle();
    r
}
async fn clear_inner() -> Result<(), String> {
    let st = state_dir();
    if !st.is_dir() {
        return Err("아직 모은 자료가 없습니다".into());
    }
    ensure().await?; // 비우기를 아는 새 판으로
    stop();
    busy("자료 비우는 중…");
    let d = dir();
    let errp = d.join("clear.log");
    let log = std::fs::File::create(&errp).map_err(|e| e.to_string())?;
    let mut c = Command::new(exe());
    c.arg("clear-collected")
        .arg(&st)
        .current_dir(prog_dir())
        // 이 명령을 모르는 옛 판은 서버로 떠 버린다 — 그때도 이 PC 에서만 열리게 하고 아래에서 알아채 내린다
        .env("GN_BIND", format!("127.0.0.1:{PORT}"))
        .env("GN_STATIC", prog_dir().join("static"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // 검은 창 없이
    }
    let mut child = c.spawn().map_err(|e| format!("비우지 못했습니다 — {e}"))?;
    // DB 가 크면(1GB 넘음) 파일을 줄이는 데 몇 분 걸린다 — 10분까지
    for _ in 0..1200 {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(Some(_)) => {
                let why = std::fs::read_to_string(&errp).unwrap_or_default();
                let why: String = why.trim().chars().take(200).collect();
                return Err(format!("비우지 못했습니다 — {why}"));
            }
            Ok(None) => {}
            Err(e) => return Err(format!("비우지 못했습니다 — {e}")),
        }
        if answers().await {
            let _ = child.kill();
            let _ = child.wait();
            return Err("받아 둔 대시보드가 옛 판이라 비우기를 모릅니다 — [런처 열기]로 새 판을 받은 뒤 다시 누르세요".into());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let _ = child.kill();
    let _ = child.wait();
    Err("10분 안에 끝나지 않아 멈췄습니다".into())
}

/// 이 PC 안(127.0.0.1)만 묻는다 — 시스템 프록시(행망)를 거치면 프록시의 오류 답을 지도의 답으로 읽는다
async fn ask(u: &str, timeout_s: u64) -> Option<reqwest::Response> {
    let c = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(timeout_s))
        .build();
    c.ok()?.get(u).send().await.ok()
}

/// 그 포트에서 HTTP 가 답하나(어떤 답이든)
async fn answers() -> bool {
    ask(&url("/healthz"), 3).await.is_some()
}

/// 그 자리(포트)를 누가 쓰고 있나
fn taken(port: u16) -> bool {
    let at = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    std::net::TcpStream::connect_timeout(&at, Duration::from_secs(1)).is_ok()
}

/// 이 앱 자리의 지도 프로그램(경로가 `exe` 와 똑같은 것) 가운데 지금 이 앱이 쥐지 않은 것 — 앱이 갑자기 꺼지며 남은 것이다.
/// 다른 자리에 깐 앱 · 이름만 같은 프로그램은 세지 않는다
fn orphans(exe: &Path) -> Vec<u32> {
    #[cfg(windows)]
    let out = {
        use std::os::windows::process::CommandExt;
        // 경로 견주기까지 저쪽에서 하고 번호만 받는다(한글 경로가 글자 바꾸기에 깨지지 않게)
        Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg("Get-Process -Name gn-server -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $env:GN_DASH_EXE } | ForEach-Object { $_.Id }")
            .env("GN_DASH_EXE", exe)
            .creation_flags(0x0800_0000)
            .output()
    };
    #[cfg(not(windows))]
    let out = Command::new("ps")
        .args(["-axww", "-o", "pid=,args="])
        // 한글이 든 경로가 '?' 로 나오지 않게
        .env(
            "LC_ALL",
            if cfg!(target_os = "macos") {
                "en_US.UTF-8"
            } else {
                "C.UTF-8"
            },
        )
        .output();
    let text = out
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    // 목록을 받은 **뒤에** 본다 — 그 사이 이 앱이 새로 띄운 것을 남은 것으로 잡지 않게
    let mine = RUN.lock().unwrap().as_ref().map(|r| r.child.id());
    text.lines()
        .filter_map(|l| pid_of(l, exe))
        .filter(|p| Some(*p) != mine)
        .collect()
}

/// 윈도 — 번호만 온다. 맥 — '번호 명령줄': 인자 없이 뜬 것만(자료 비우기 `clear-collected` 는 하던 일을 마치게 둔다)
fn pid_of(line: &str, exe: &Path) -> Option<u32> {
    let l = line.trim();
    if cfg!(windows) {
        return l.parse().ok();
    }
    let (pid, cmd) = l.split_once(' ')?;
    (cmd.trim() == exe.to_string_lossy())
        .then(|| pid.parse().ok())
        .flatten()
}

fn kill(pid: u32) {
    let p = pid.to_string();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/F", "/PID", &p])
            .creation_flags(0x0800_0000)
            .output();
    }
    #[cfg(not(windows))]
    let _ = Command::new("kill").args(["-9", &p]).output();
}

/// 우리가 띄운 것이 없는데 그 자리가 차 있으면 — 앱이 갑자기 꺼질 때 남은 지도 프로그램이다. 그 위에 띄우면 새것은 자리가 없어
/// 죽고, 남은 것의 답을 '됐다'로 보게 된다(자체 수집으로 남았으면 나스가 돌아와도 계속 기상청을 부른다). 이 앱 자리의 것이면
/// 내리고 true, 자리가 비어 있으면 false, 다른 프로그램이거나 안 내려지면 까닭
fn clear_port(port: u16, exe: &Path) -> Result<bool, String> {
    if !taken(port) {
        return Ok(false);
    }
    let ids = orphans(exe);
    ids.iter().for_each(|p| kill(*p));
    if !ids.is_empty() {
        // 내린 뒤 자리가 비기까지 잠깐
        for _ in 0..20 {
            if !taken(port) {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    Err(format!(
        "이 PC 의 {port} 자리를 다른 프로그램이 쓰고 있습니다 — 앱이 갑자기 꺼지며 남은 지도 프로그램({})이면 작업 관리자(맥은 활성 상태 보기)에서 끝낸 뒤 다시 누르세요",
        exe.file_name().unwrap_or_default().to_string_lossy()
    ))
}
/// [`clear_port`] — 지도 자리(8012)
pub async fn clear_left() -> Result<bool, String> {
    if alive().is_some() {
        return Ok(false); // 그 사이 이 앱이 새로 띄웠다 — 남은 것이 아니다
    }
    let exe = exe();
    tauri::async_runtime::spawn_blocking(move || clear_port(PORT, &exe))
        .await
        .map_err(|e| e.to_string())?
}

/// 앱이 갑자기 꺼지며 남은 **자체 수집** 지도 프로그램이 있나. '서버에서 받기'로 남은 것은 기상청을 부르지 않으니 아니다
pub async fn left_self() -> bool {
    alive().is_none() && taken(PORT) && !relays(&url("/api/pc/selfcheck")).await
}

/// '서버에서 받기'로 떠 있나 — 자가 점검 경로는 그 모드에만 있다(대시보드 origin.rs). 확실하지 않으면 아니라고 본다
async fn relays(selfcheck: &str) -> bool {
    ask(selfcheck, 30)
        .await
        .is_some_and(|r| r.status().is_success())
}

/// 판에 보일 상태
pub fn state() -> Value {
    let mode = alive();
    let b = BUSY.lock().unwrap().clone();
    json!({
        "on": mode.is_some(),
        "mode": mode,
        "busy": b,
        "why": WHY.lock().unwrap().clone(),
        "url": url("/map.html"),
        "version": local_version(),
        "os": asset(),
        "bangjae": RUN.lock().unwrap().as_ref().is_some_and(|r| r.bj),
    })
}

/// 진행 글 지우기(끝났을 때)
pub fn idle() {
    busy("");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 서버_경유_동안_자체_api_는_나스가_멈췄을_때만() {
        assert_eq!(mode_for("kma", true, false), "server");
        assert_eq!(mode_for("kma", true, true), "kma");
        assert_eq!(mode_for("server", true, true), "server");
        assert_eq!(mode_for("kma", false, false), "kma");
    }

    /// 자리를 다른 프로그램이 쥐고 있으면 건드리지 않고 까닭을 — 비어 있으면 그냥 띄운다
    #[test]
    fn 남의_프로그램이_있으면_알린다() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let e = clear_port(port, Path::new("/없는/자리/gn-server")).unwrap_err();
        assert!(e.contains("남은") && e.contains("gn-server"), "{e}");
        drop(l);
        // 같이 도는 시험이 막 띄우는 프로그램이 닫은 자리를 잠깐 물고 있을 수 있다
        let free = (0..20).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            clear_port(port, Path::new("/없는/자리/gn-server")) == Ok(false)
        });
        assert!(free);
    }

    /// 남은 지도 프로그램은 자리(경로)가 똑같은 것만 찾아 내린다 — 이름만 같은 것 · 자료 비우기는 그대로
    #[test]
    #[cfg(target_os = "linux")]
    fn 남은_것은_이_앱_자리의_것만_내린다() {
        let d = std::env::temp_dir().join(format!("dash-left-{}", std::process::id()));
        let run = |dir: &str, args: &[&str]| {
            let p = d.join(dir).join("gn-server");
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            if !p.exists() {
                // 들어올 글을 기다리며 떠 있는 것. cat 은 안 된다 — 우분투 26.04 의 cat 은 이름으로 할 일을 골라 gn-server 로 부르면 바로 꺼진다
                std::os::unix::fs::symlink("/bin/sh", &p).unwrap();
            }
            let c = Command::new(&p)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            (p, c)
        };
        let (ours, mut a) = run("이 앱", &[]);
        let (_, mut b) = run("다른 앱", &[]);
        let (_, mut c) = run("이 앱", &["-"]); // 인자가 있는 것
        assert_eq!(orphans(&ours), vec![a.id()]);
        orphans(&ours).into_iter().for_each(kill);
        assert!(!a.wait().unwrap().success());
        assert!(orphans(&ours).is_empty());
        for x in [&mut b, &mut c] {
            assert!(x.try_wait().unwrap().is_none(), "남의 것은 그대로");
            x.kill().unwrap();
            x.wait().unwrap();
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// 위와 같은 것을 윈도에서 — 이 시험 프로그램을 gn-server.exe 로 베껴 [`남은_프로그램_흉내`] 를 돌린다
    #[test]
    #[cfg(windows)]
    fn 남은_것은_이_앱_자리의_것만_내린다_윈도() {
        // 임시 폴더는 짧은 이름(RUNNER~1)일 수 있어 저장소 target 아래에
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("target")
            .join(format!("dash-left-{}", std::process::id()));
        let run = |dir: &str| {
            let p = d.join(dir).join("gn-server.exe");
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::copy(std::env::current_exe().unwrap(), &p).unwrap();
            let c = Command::new(&p)
                .args([
                    "--exact",
                    "dashlocal::tests::남은_프로그램_흉내",
                    "--ignored",
                ])
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            (p, c)
        };
        let (ours, mut a) = run("이 앱");
        let (_, mut b) = run("다른 앱");
        // 막 뜬 프로그램은 경로가 잠깐 비어 있다
        let mut got = vec![];
        for _ in 0..20 {
            got = orphans(&ours);
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        assert_eq!(got, vec![a.id()]);
        got.into_iter().for_each(kill);
        assert!(!a.wait().unwrap().success());
        assert!(orphans(&ours).is_empty());
        assert!(b.try_wait().unwrap().is_none(), "남의 것은 그대로");
        b.kill().unwrap();
        b.wait().unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    #[ignore = "남은 지도 프로그램 흉내 — 위 시험이 따로 띄운다"]
    fn 남은_프로그램_흉내() {
        std::thread::sleep(Duration::from_secs(120));
    }

    /// 자체 수집으로 남은 것만 가린다 — '서버에서 받기'는 자가 점검에 답하고, 자체 수집은 그 경로를 모른다(404)
    #[test]
    fn 자체_수집으로_남은_것인지_가린다() {
        let ask = |status: &'static str| {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let u = format!("http://{}/api/pc/selfcheck", l.local_addr().unwrap());
            let t = std::thread::spawn(move || {
                use std::io::{Read, Write};
                let (mut s, _) = l.accept().unwrap();
                let _ = s.read(&mut [0u8; 2048]);
                let _ = write!(
                    s,
                    "HTTP/1.1 {status}\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{{}}"
                );
            });
            let r = tauri::async_runtime::block_on(relays(&u));
            t.join().unwrap();
            r
        };
        assert!(ask("200 OK"));
        assert!(!ask("404 Not Found"));
        assert!(!ask("503 Service Unavailable"));
    }

    /// 자체 API 로 못 띄워 꺼졌으면 서버에서 받는 것으로. 서버로 되돌리지 못하면 자체 API 를 남기지 않는다
    #[test]
    fn 못_띄웠을_때_할_일() {
        assert_eq!(after_fail("kma", None), Next::Server);
        assert_eq!(after_fail("server", Some("kma")), Next::Stop);
        // 내리기 전에 실패해 서버 지도가 그대로 떠 있다 · 늦게 뜨는 중이다 · 서버도 못 띄웠다
        for (want, now) in [
            ("kma", Some("server")),
            ("kma", Some("kma")),
            ("server", Some("server")),
            ("server", None),
        ] {
            assert_eq!(after_fail(want, now), Next::Leave, "{want} {now:?}");
        }
    }

    #[test]
    fn 자료_위치와_크기() {
        let d = std::env::temp_dir().join(format!("dash-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(store_of(&d)["exists"], json!(false));
        std::fs::create_dir_all(d.join("cache")).unwrap();
        std::fs::write(d.join("gnweather.db"), [0u8; 10]).unwrap();
        std::fs::write(d.join("gnweather.db-wal"), [0u8; 5]).unwrap();
        std::fs::write(d.join("cache").join("a"), [0u8; 7]).unwrap();
        let v = store_of(&d);
        assert_eq!(
            (&v["db_bytes"], &v["total_bytes"]),
            (&json!(15), &json!(22))
        );
        std::fs::remove_dir_all(&d).unwrap();
    }
}
