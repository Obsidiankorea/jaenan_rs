//! 서버 설정 — 모두 환경변수(파이썬 판과 같은 이름). 파일 자리를 이 저장소 모양에 묶지 않는다(새 저장소로 들어낼 때 그대로).
//!
//! | 환경변수 | 뜻 | 기본 |
//! |---|---|---|
//! | `BIND` | 듣는 자리 | `0.0.0.0:8765` |
//! | `APP_VERSION` | 판(커밋) | `dev` |
//! | `JAENAN_ROOT` | 서식(`template/`) · 자료가 있는 뿌리 | 지금 폴더 |
//! | `OUTPUT_DIR` | 만든 파일 | `<뿌리>/output` |
//! | `CONFIG_DIR` | 설정 폴더(`emergency_prefs.json` …) | `/config` 가 있으면 그것, 없으면 뿌리 |
//! | `EMERGENCY_PREFS_PATH` · `LAUNCHER_PREFS_PATH` · `BOT_PREFS_PATH` · `REQUESTS_FILE` · `LOGO_DIR` | 파일 하나씩 바꾸기 | 설정 폴더 안 |
//! | `SERVER_TOKEN` · `SERVER_TOKEN_FILE` | 서버 토큰 | `/config/server_token.txt` |
//! | `GN_STATIC` | 감시 화면 파일 폴더 | `<뿌리>/server/static` |
//! | `GN_WEBUI` | PC 화면 파일 폴더(`/ui/…`) | `<뿌리>/webui/static` |
//! | `CACHE_SEC` · `REPORT_WORKERS` · `KMA_CONCURRENCY` | 캐시 초 · 동시 보고서 · 기상청 동시 호출 | 120 · 3 · 3 |
//! | `GN_MONITOR_URL` | 감시가 읽는 지도 서버 | `http://host.docker.internal:8002` |
//! | `GN_REPORT_TIMEOUT` | 보고서 하나의 시간 예산(분, `900s` 처럼 초도) — 넘으면 멈추고 단계 이름과 함께 실패 | 15분 |

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Conf {
    pub bind: String,
    pub version: String,
    pub root: PathBuf,
    pub output: PathBuf,
    pub config: PathBuf,
    pub emergency_prefs: PathBuf,
    pub launcher_prefs: PathBuf,
    pub bot_prefs: PathBuf,
    pub meta: PathBuf,
    pub requests: PathBuf,
    pub logo_dir: PathBuf,
    pub token_file: PathBuf,
    pub static_dir: PathBuf,
    pub webui_dir: PathBuf,
    pub cache_sec: u64,
    pub workers: usize,
    pub kma_slots: usize,
    pub monitor_url: String,
    /// 보고서 하나의 시간 예산(`GN_REPORT_TIMEOUT`) — 차례 기다림은 빼고 만들기부터 잰다
    pub report_timeout: std::time::Duration,
}

fn env(k: &str) -> Option<String> {
    std::env::var(k)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// `GN_REPORT_TIMEOUT` — '15' = 15분, '900s' = 900초, '15m' = 15분. 잘못 · 0 이면 기본 15분
pub fn timeout_of(v: Option<&str>) -> std::time::Duration {
    let v = v.unwrap_or("").trim().to_ascii_lowercase();
    let secs = if let Some(s) = v.strip_suffix('s') {
        s.trim().parse::<u64>().ok()
    } else {
        v.trim_end_matches('m')
            .trim()
            .parse::<u64>()
            .ok()
            .map(|m| m * 60)
    };
    std::time::Duration::from_secs(secs.filter(|s| *s > 0).unwrap_or(15 * 60))
}

fn num(k: &str, d: usize) -> usize {
    env(k)
        .and_then(|v| v.parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or(d)
}

impl Conf {
    pub fn from_env() -> Self {
        let root = env("JAENAN_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let config = env("CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| {
            if Path::new("/config").is_dir() {
                PathBuf::from("/config")
            } else {
                root.clone()
            }
        });
        Self::with(root, config)
    }

    /// 뿌리 · 설정 폴더를 정해 나머지는 환경변수(없으면 그 안) — 시험은 임시 폴더로
    pub fn with(root: PathBuf, config: PathBuf) -> Self {
        let at = |k: &str, d: PathBuf| env(k).map(PathBuf::from).unwrap_or(d);
        let emergency_prefs = at("EMERGENCY_PREFS_PATH", config.join("emergency_prefs.json"));
        let cdir = emergency_prefs
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| config.clone());
        Conf {
            bind: env("BIND").unwrap_or_else(|| "0.0.0.0:8765".into()),
            version: env("APP_VERSION").unwrap_or_else(|| "dev".into()),
            output: at("OUTPUT_DIR", root.join("output")),
            launcher_prefs: at("LAUNCHER_PREFS_PATH", cdir.join("launcher_prefs.json")),
            bot_prefs: at("BOT_PREFS_PATH", cdir.join("bot_prefs.json")),
            meta: cdir.join("settings_meta.json"),
            requests: at("REQUESTS_FILE", config.join("requests.json")),
            logo_dir: at("LOGO_DIR", cdir.join("logos")),
            token_file: at(
                "SERVER_TOKEN_FILE",
                PathBuf::from("/config/server_token.txt"),
            ),
            static_dir: at("GN_STATIC", root.join("server/static")),
            webui_dir: at("GN_WEBUI", root.join("webui/static")),
            cache_sec: num("CACHE_SEC", 120) as u64,
            workers: num("REPORT_WORKERS", 3),
            kma_slots: num("KMA_CONCURRENCY", 3),
            monitor_url: env("GN_MONITOR_URL")
                .unwrap_or_else(|| "http://host.docker.internal:8002".into()),
            report_timeout: timeout_of(env("GN_REPORT_TIMEOUT").as_deref()),
            emergency_prefs,
            root,
            config,
        }
    }

    /// 서버 토큰 — `SERVER_TOKEN` 먼저, 없으면 파일(매번 읽는다 — 배포가 파일을 바꾸면 바로 따른다). 없으면 '' = 모두 막힘
    pub fn token(&self) -> String {
        env("SERVER_TOKEN").unwrap_or_else(|| {
            std::fs::read_to_string(&self.token_file)
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn report_timeout() {
        assert_eq!(timeout_of(None), Duration::from_secs(900));
        assert_eq!(timeout_of(Some("20")), Duration::from_secs(1200));
        assert_eq!(timeout_of(Some("20m")), Duration::from_secs(1200));
        assert_eq!(timeout_of(Some(" 90s ")), Duration::from_secs(90));
        assert_eq!(timeout_of(Some("0")), Duration::from_secs(900));
        assert_eq!(timeout_of(Some("x")), Duration::from_secs(900));
    }
}
