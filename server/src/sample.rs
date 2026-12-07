//! `sample=YYYYMMDDHHMM` — 그 시각을 저장본으로 재현(파이썬 `emergency/sample_cache.재생(받기=False)`).
//!
//! 저장본: `<뿌리>/template/samples/<긴급|자연재난>/<시각>/index.json` {해시: {url, file, …}} + `<해시>.gz`.
//! 열쇠(url)는 `호스트 + 길 + '?' + 이름순 인자(authKey 빼고, 파이썬 urlencode 꼴)`. 해시는 보지 않고 색인의 url 로 찾는다.
//! 기상청 · 날씨누리 주소만 — 저장본에 없으면 평소대로 받는다(저장하지는 않는다).

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const HOSTS: [&str; 4] = [
    "apihub-pub.kma.go.kr",
    "apihub.kma.go.kr",
    "www.weather.go.kr",
    "weather.go.kr",
];

#[derive(Debug, Default)]
pub struct Replay {
    files: HashMap<String, PathBuf>,
    pub hits: usize,
    pub misses: usize,
}

/// 파이썬 `urllib.parse.quote_plus`(safe='') — 영숫자와 `_.-~` 만 그대로, 빈칸은 '+'
fn quote_plus(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b' ' => "+".to_string(),
            b if b.is_ascii_alphanumeric() || b"_.-~".contains(&b) => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

/// 주소 → 저장 열쇠
pub fn key(url: &str) -> Option<String> {
    let u = reqwest::Url::parse(url).ok()?;
    let mut q: Vec<(String, String)> = u
        .query_pairs()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("authkey"))
        .map(|(a, b)| (a.into_owned(), b.into_owned()))
        .collect();
    q.sort();
    let qs = q
        .iter()
        .map(|(k, v)| format!("{}={}", quote_plus(k), quote_plus(v)))
        .collect::<Vec<_>>()
        .join("&");
    Some(format!("{}{}?{qs}", u.host_str()?, u.path()))
}

impl Replay {
    /// 그 시각 저장본(긴급 → 자연재난 차례로 모두 합친다). 하나도 없으면 None
    pub fn open(root: &Path, tm: &str) -> Option<Self> {
        let mut files = HashMap::new();
        for kind in ["긴급", "자연재난"] {
            let d = root.join("template/samples").join(kind).join(tm);
            let Ok(b) = std::fs::read(d.join("index.json")) else {
                continue;
            };
            let Ok(idx) = serde_json::from_slice::<serde_json::Value>(&b) else {
                continue;
            };
            for rec in idx.as_object().into_iter().flat_map(|o| o.values()) {
                if let (Some(u), Some(f)) = (rec["url"].as_str(), rec["file"].as_str())
                    && !f.contains(['/', '\\'])
                {
                    files.entry(u.to_string()).or_insert_with(|| d.join(f));
                }
            }
        }
        (!files.is_empty()).then_some(Replay {
            files,
            hits: 0,
            misses: 0,
        })
    }

    /// 저장본에 있으면 Some(본문)
    pub fn get(&mut self, url: &str) -> Option<Vec<u8>> {
        let host = reqwest::Url::parse(url).ok()?.host_str()?.to_string();
        if !HOSTS.contains(&host.as_str()) {
            return None;
        }
        let r = key(url).and_then(|k| self.files.get(&k)).and_then(|p| {
            let gz = std::fs::read(p).ok()?;
            let mut out = vec![];
            flate2::read::GzDecoder::new(&gz[..])
                .read_to_end(&mut out)
                .ok()?;
            Some(out)
        });
        if r.is_some() {
            self.hits += 1
        } else {
            self.misses += 1
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_like_python() {
        assert_eq!(
            key("https://apihub-pub.kma.go.kr/api/typ01/url/awsh.php?var=RN&tm=202608161800&help=0&authKey=").unwrap(),
            "apihub-pub.kma.go.kr/api/typ01/url/awsh.php?help=0&tm=202608161800&var=RN"
        );
        assert_eq!(
            key("https://x.kr/a?b=가 나,*&a=").unwrap(),
            "x.kr/a?a=&b=%EA%B0%80+%EB%82%98%2C%2A"
        );
    }

    #[test]
    fn replays_saved_samples() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let Some(mut r) = Replay::open(&root, "202608170050") else {
            return;
        }; // 저장본이 없는 사본(새 저장소)에서는 건너뛴다
        let b = r.get("https://apihub-pub.kma.go.kr/api/typ01/url/awsh.php?tm=202608161800&var=RN&help=0&authKey=").unwrap();
        assert!(b.len() > 1000);
        assert!(r.get("https://example.com/x").is_none());
    }
}
