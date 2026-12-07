//! API 키 — 파이썬 `config.load_api_keys` 와 같은 `이름=값` 줄 파일. 값은 로그 · 응답에 내지 않는다.
//!
//! 찾는 차례(처음 있는 파일 하나): `GISANG_KEYS` → `~/.gisang/api_keys.txt` → `<뿌리>/api_keys.txt`(도커는 `/app/api_keys.txt` 를 읽기 전용으로 붙인다).
//! 파일에 없으면 같은 이름 환경변수.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Default)]
pub struct Keys(HashMap<String, String>);

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut names: Vec<&String> = self.0.keys().collect();
        names.sort();
        write!(f, "Keys({names:?})") // 값은 찍지 않는다
    }
}

/// `이름=값` 줄 — `#` 줄 · 빈 줄은 건너뛰고, 메모장이 붙인 BOM 도 지운다
pub fn parse(text: &str) -> HashMap<String, String> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                return None;
            }
            let (k, v) = l.split_once('=')?;
            Some((k.trim().to_string(), v.trim().to_string()))
        })
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

fn candidates(root: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    if let Ok(p) = std::env::var("GISANG_KEYS")
        && !p.trim().is_empty()
    {
        v.push(PathBuf::from(p.trim()));
    }
    if let Ok(h) = std::env::var("HOME") {
        v.push(Path::new(&h).join(".gisang").join("api_keys.txt"));
    }
    v.push(root.join("api_keys.txt"));
    v
}

impl Keys {
    pub fn load(root: &Path) -> Self {
        let map = candidates(root)
            .iter()
            .find_map(|p| std::fs::read_to_string(p).ok())
            .map(|t| parse(&t))
            .unwrap_or_default();
        Keys(map)
    }

    #[cfg(test)]
    pub fn from_pairs(p: &[(&str, &str)]) -> Self {
        Keys(
            p.iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
        )
    }

    /// 키 하나 — 파일, 없으면 환경변수, 없으면 ''
    pub fn get(&self, name: &str) -> String {
        self.0
            .get(name)
            .cloned()
            .filter(|v| !v.is_empty())
            .or_else(|| std::env::var(name).ok().map(|v| v.trim().to_string()))
            .unwrap_or_default()
    }

    /// 가릴 값들(8글자 이상) — 로그 · 응답에서 `***` 로
    pub fn secrets(&self) -> Vec<String> {
        [
            "ORG_API_KEY",
            "GN_API_KEY",
            "HRFCO_KEY",
            "DATA_GO_KR_KEY",
            "VWORLD_KEY",
            "ANTHROPIC_API_KEY",
        ]
        .iter()
        .map(|k| self.get(k))
        .filter(|v| v.len() >= 8)
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines() {
        let m = parse("\u{feff}ORG_API_KEY = abc\n# 주석\n\nGN_URL=http://x:8002\n잘못된줄\n");
        assert_eq!(m["ORG_API_KEY"], "abc");
        assert_eq!(m["GN_URL"], "http://x:8002");
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn debug_hides_values() {
        let k = Keys::from_pairs(&[("ORG_API_KEY", "secret-value-123")]);
        assert!(!format!("{k:?}").contains("secret"));
    }
}
