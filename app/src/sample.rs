//! 실제 사례 샘플 — 지난 한파 · 대설 · 호우 때 기상청 등에서 받은 응답을 녹화해 둔 것(`samples/<작업>_<시각>.json.gz`,
//! tools/record_job.py 와 같은 꼴)을 재생해 그때 보고서를 만든다. 인터넷 없이 · 바로.
//!
//! - 목록: `samples/index.json` — [{file, job, tm, label}] (job = 기능 키, 긴급보고서는 emergency)
//! - 재생 중에는 이 스레드의 기상청 받기(`kma::JobFetch`)가 녹화만 보고, 시계(`now`)는 녹화 때 시각이다.
//! - 녹화에 없는 주소는 '못 받음' 으로 — 보고서는 그 칸만 비운다(평소 기상청이 안 될 때와 같다).
//! - 설치파일을 작게 — 녹화 파일(.json.gz)은 설치 묶음에 넣지 않고 처음 누를 때 공개 저장소 릴리즈 `samples`
//!   (prerelease — Velopack 업데이트 목록에 안 잡힌다)에서 받아 `samples/` 에 둔다([`ensure`]). index.json 만 실린다.
//!   새 샘플을 더하면: `gh release upload samples <파일> --repo Obsidiankorea/jaenan-report-release --clobber`

use crate::home;
use base64::Engine;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;

struct Rec {
    http: HashMap<String, Vec<Value>>,
    now: chrono::NaiveDateTime,
    missed: Vec<String>,
}

thread_local! {
    static ON: RefCell<Option<Rec>> = const { RefCell::new(None) };
}

pub fn dir() -> PathBuf {
    home::root().join("samples")
}

const CLOUD: &str =
    "https://github.com/Obsidiankorea/jaenan-report-release/releases/download/samples/";

/// 녹화 파일이 없으면 클라우드에서 받는다 → 받았으면 Some(크기 KB)
pub async fn ensure(file: &str) -> Result<Option<usize>, String> {
    if file.contains(['/', '\\']) || file.contains("..") {
        return Err("샘플 이름이 잘못됨".into());
    }
    let p = dir().join(file);
    if p.is_file() {
        return Ok(None);
    }
    let r = crate::server::client(120)
        .get(format!("{CLOUD}{file}"))
        .send()
        .await
        .map_err(|e| format!("샘플을 받지 못함 — {e}"))?;
    if !r.status().is_success() {
        return Err(format!("샘플을 받지 못함 — HTTP {}", r.status().as_u16()));
    }
    let b = r
        .bytes()
        .await
        .map_err(|e| format!("샘플을 받지 못함 — {e}"))?;
    if !b.starts_with(&[0x1f, 0x8b]) {
        return Err("샘플을 받지 못함 — gz 파일이 아님".into());
    }
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("part");
    std::fs::write(&tmp, &b).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
    Ok(Some(b.len() / 1024))
}

/// 기능 키 하나의 샘플 목록(받아 두지 않은 것도 — 누를 때 받는다)
pub fn list(key: &str) -> Vec<Value> {
    let Ok(b) = std::fs::read(dir().join("index.json")) else {
        return vec![];
    };
    let all: Vec<Value> = serde_json::from_slice(&b).unwrap_or_default();
    all.into_iter()
        .filter(|x| x["job"].as_str() == Some(key) && x["file"].as_str().is_some())
        .collect()
}

/// 지금 시각 — 재생 중이면 녹화 때
pub fn now() -> chrono::NaiveDateTime {
    ON.with(|o| o.borrow().as_ref().map(|r| r.now))
        .unwrap_or_else(|| chrono::Local::now().naive_local())
}

pub fn active() -> bool {
    ON.with(|o| o.borrow().is_some())
}

/// 재생 중이면 녹화에서 — Some(결과), 아니면 None(평소대로 받기)
pub fn get(url: &str) -> Option<Result<Vec<u8>, String>> {
    ON.with(|o| {
        let mut g = o.borrow_mut();
        let r = g.as_mut()?;
        let Some(q) = r.http.get_mut(url) else {
            r.missed.push(url.to_string());
            return Some(Err("샘플 녹화에 없는 자료".into()));
        };
        let x = if q.len() > 1 {
            q.remove(0)
        } else {
            q[0].clone()
        };
        if x["status"].as_i64() != Some(200) {
            return Some(Err(format!("HTTP {}", x["status"])));
        }
        Some(
            base64::engine::general_purpose::STANDARD
                .decode(x["body"].as_str().unwrap_or(""))
                .map_err(|e| e.to_string()),
        )
    })
}

/// 샘플 파일 하나를 켜고 f(녹화 기준 시각 "YYYYMMDDHHMM") — 끝나면 끈다. → (f 결과, 녹화에 없던 주소 수)
pub fn run<T>(file: &str, f: impl FnOnce(&str) -> T) -> Result<(T, usize), String> {
    if file.contains(['/', '\\']) || file.contains("..") {
        return Err("샘플 이름이 잘못됨".into());
    }
    let mut s = String::new();
    flate2::read::GzDecoder::new(
        std::fs::File::open(dir().join(file)).map_err(|e| format!("샘플이 없습니다 — {e}"))?,
    )
    .read_to_string(&mut s)
    .map_err(|e| format!("샘플을 못 읽음 — {e}"))?;
    let rec: Value = serde_json::from_str(&s).map_err(|e| format!("샘플을 못 읽음 — {e}"))?;
    let now = chrono::NaiveDateTime::parse_from_str(
        rec["now"].as_str().unwrap_or(""),
        "%Y-%m-%dT%H:%M:%S",
    )
    .map_err(|_| "샘플 시각이 없음".to_string())?;
    let tm = rec["tm"].as_str().unwrap_or("").to_string();
    let http = rec["http"]
        .as_object()
        .map(|m| {
            m.iter()
                .map(|(k, v)| (k.clone(), v.as_array().cloned().unwrap_or_default()))
                .collect()
        })
        .unwrap_or_default();
    ON.with(|o| {
        *o.borrow_mut() = Some(Rec {
            http,
            now,
            missed: vec![],
        })
    });
    let out = f(&tm);
    let missed = ON.with(|o| o.borrow_mut().take().map(|r| r.missed.len()).unwrap_or(0));
    Ok((out, missed))
}

#[cfg(test)]
mod t {
    /// 클라우드에서 받기 — cargo test -p jaenan-app cloud_get -- --ignored
    #[test]
    #[ignore]
    fn cloud_get() {
        tauri::async_runtime::block_on(cloud_get_());
    }
    async fn cloud_get_() {
        let d = std::env::temp_dir().join("jaenan_sample_t");
        let _ = std::fs::remove_dir_all(&d);
        unsafe { std::env::set_var("JAENAN_HOME", &d) };
        let f = "snow_202602241500.json.gz";
        assert!(super::ensure(f).await.unwrap().is_some());
        assert!(super::ensure(f).await.unwrap().is_none()); // 두 번째는 받지 않는다
        let (tm, _) = super::run(f, |t| t.to_string()).unwrap();
        assert_eq!(tm, "202602241500");
    }
}
