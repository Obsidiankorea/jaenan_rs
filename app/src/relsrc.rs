//! 배포 받는 곳 — NAS(보고서 서버의 배포 거울 `/release/`, 기본) · GitHub(공개 배포 저장소).
//!
//! 행망에서는 github.com 이 막힐 때가 있다 — 그래서 앱 업데이트(update.rs)와 [런처 열기] 대시보드 묶음(dashlocal.rs)은
//! 고른 곳을 먼저 부르고, 안 되면 다른 곳으로 넘어간다. 고르기는 설정 › 업데이트(prefs `update_source`: "nas" | "github").
//! NAS 주소 = 기상 서버 주소(home::server_url, 기본 https://report.gisang.day) + `/release` — 서버가 GitHub 을 10분마다 거울질한다.
use crate::home;

pub const GITHUB_REPO: &str = "https://github.com/Obsidiankorea/jaenan-report-release";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Src {
    Nas,
    Github,
}

impl Src {
    pub fn label(self) -> &'static str {
        match self {
            Src::Nas => "NAS",
            Src::Github => "GitHub",
        }
    }
    /// 대시보드 묶음 폴더(gn-dashboard-<os>.zip · gn-dashboard-version.txt 가 있는 곳)
    pub fn dash_base(self) -> String {
        match self {
            Src::Nas => format!("{}/dashboard", nas_base()),
            Src::Github => format!("{GITHUB_REPO}/releases/download/dashboard"),
        }
    }
}

/// 보고서 서버의 배포 거울
pub fn nas_base() -> String {
    format!("{}/release", home::server_url())
}

/// 설정 값 — "github" 이면 GitHub 먼저, 아니면(기본) NAS 먼저
pub fn pref() -> &'static str {
    match home::prefs().get("update_source").and_then(|v| v.as_str()) {
        Some("github") => "github",
        _ => "nas",
    }
}

/// 부를 차례 — 고른 곳 먼저, 안 되면 다른 곳
pub fn order() -> [Src; 2] {
    if pref() == "github" {
        [Src::Github, Src::Nas]
    } else {
        [Src::Nas, Src::Github]
    }
}
