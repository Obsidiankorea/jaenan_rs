//! 보고서 [로고] 칸 그림 — 파이썬 `logos.py` 의 서버 몫.
//!
//! - 기본 로고: `<뿌리>/template/logos/*.png`. 사용자가 더한 것: `LOGO_DIR`(기본 설정 폴더 `logos/`) — 같은 이름은 사용자 것이 이긴다
//! - 고른 이름: 사용자 폴더 옆 `logo.json` {name}. 없거나 파일이 없으면 기본 로고
//! - 올리기: PNG · JPG(2MB 이하) → PNG 로, 가로 2000 넘으면 줄인다. ⚠️ WEBP 는 `image` 상자의 webp 기능이 있어야 해 지금은 막는다

use crate::conf::Conf;
use std::path::{Path, PathBuf};

pub const DEFAULT: &str = "도민과 함께 경남 대도약";
pub const MAX_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Logo {
    pub name: String,
    pub path: PathBuf,
    pub user: bool,
}

fn pngs(dir: &Path, user: bool) -> Vec<Logo> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return vec![];
    };
    rd.flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            let stem = n
                .strip_suffix(".png")
                .or_else(|| n.strip_suffix(".PNG"))?
                .to_string();
            Some(Logo {
                name: stem,
                path: e.path(),
                user,
            })
        })
        .collect()
}

/// 기본 + 사용자(같은 이름은 사용자 것), 이름 순(기본 로고가 맨 앞)
pub fn list(c: &Conf) -> Vec<Logo> {
    let mut m: std::collections::BTreeMap<String, Logo> = std::collections::BTreeMap::new();
    for l in pngs(&c.root.join("template/logos"), false)
        .into_iter()
        .chain(pngs(&c.logo_dir, true))
    {
        m.insert(l.name.clone(), l);
    }
    let mut v: Vec<Logo> = m.into_values().collect();
    v.sort_by(|a, b| (a.name != DEFAULT, &a.name).cmp(&(b.name != DEFAULT, &b.name)));
    v
}

fn chosen_file(c: &Conf) -> PathBuf {
    c.logo_dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| c.config.clone())
        .join("logo.json")
}

/// 고른 로고 이름('' = 기본)
pub fn chosen(c: &Conf) -> String {
    std::fs::read(chosen_file(c))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["name"].as_str().map(String::from))
        .unwrap_or_default()
}

/// 고른 이름의 그림 경로 — 없으면 기본, 그것도 없으면 첫 번째
pub fn path(c: &Conf) -> Option<PathBuf> {
    let l = list(c);
    let name = chosen(c);
    l.iter()
        .find(|x| x.name == name)
        .or_else(|| l.iter().find(|x| x.name == DEFAULT))
        .or(l.first())
        .map(|x| x.path.clone())
}

pub fn choose(c: &Conf, name: &str) -> Result<(), String> {
    if !name.is_empty() && !list(c).iter().any(|x| x.name == name) {
        return Err("없는 로고입니다".into());
    }
    crate::store::write_json(&chosen_file(c), &serde_json::json!({"name": name}))
        .map_err(|e| e.to_string())
}

/// 경로 문자 · 제어 문자를 지운 이름(확장자 없이, 60자)
pub fn safe_name(n: &str) -> String {
    let base = n.replace('\\', "/");
    let base = base.rsplit('/').next().unwrap_or("");
    let stem = match base.rfind('.') {
        Some(i) if i > 0 => &base[..i],
        _ => base,
    };
    let s: String = stem
        .chars()
        .filter(|c| !(c.is_control() || "/\\:*?\"<>|".contains(*c)))
        .collect();
    let s: String = s
        .trim_matches(|c| c == ' ' || c == '.')
        .chars()
        .take(60)
        .collect();
    if s.is_empty() { "로고".into() } else { s }
}

/// 그림 바이트 → 사용자 폴더에 PNG 로 → 저장한 이름
pub fn add(c: &Conf, bytes: &[u8], name: &str) -> Result<String, String> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err("그림은 2MB 이하로 올려 주세요".into());
    }
    let fmt = image::guess_format(bytes)
        .map_err(|_| "그림 파일(PNG · JPG · WEBP)이 아닙니다".to_string())?;
    if !matches!(
        fmt,
        image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP
    ) {
        return Err("PNG · JPG · WEBP 만 올릴 수 있습니다".into());
    }
    let mut im = image::load_from_memory_with_format(bytes, fmt)
        .map_err(|_| "그림 파일(PNG · JPG · WEBP)이 아닙니다".to_string())?;
    if im.width() > 2000 {
        let h = ((im.height() as f64) * 2000.0 / im.width() as f64)
            .round()
            .max(1.0) as u32;
        im = im.resize_exact(2000, h, image::imageops::FilterType::Triangle);
    }
    let n = safe_name(name);
    std::fs::create_dir_all(&c.logo_dir).map_err(|e| e.to_string())?;
    im.save_with_format(c.logo_dir.join(format!("{n}.png")), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(safe_name("../a/b:c.png"), "bc");
        assert_eq!(safe_name(" . "), "로고");
        assert_eq!(safe_name("로고 하나.jpg"), "로고 하나");
    }

    #[test]
    fn add_and_choose() {
        let c = crate::store::tests::conf("logo");
        let mut png = vec![];
        image::DynamicImage::new_rgb8(4, 2)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(add(&c, &png, "새 로고.png").unwrap(), "새 로고");
        assert!(add(&c, b"not an image", "x").is_err());
        assert_eq!(list(&c).len(), 1);
        choose(&c, "새 로고").unwrap();
        assert_eq!(chosen(&c), "새 로고");
        assert!(choose(&c, "없음").is_err());
        assert!(path(&c).unwrap().ends_with("새 로고.png"));
    }

    /// JPG · WEBP 도 받아 PNG 로 둔다(image 상자 jpeg · webp 기능)
    #[test]
    fn jpg_and_webp_become_png() {
        let c = crate::store::tests::conf("logo-fmt");
        let im = image::DynamicImage::new_rgb8(6, 3);
        for (fmt, name) in [
            (image::ImageFormat::Jpeg, "가.jpg"),
            (image::ImageFormat::WebP, "나.webp"),
        ] {
            let mut b = vec![];
            im.write_to(&mut std::io::Cursor::new(&mut b), fmt).unwrap();
            let n = add(&c, &b, name).unwrap();
            let saved = std::fs::read(c.logo_dir.join(format!("{n}.png"))).unwrap();
            assert_eq!(
                image::guess_format(&saved).unwrap(),
                image::ImageFormat::Png
            );
            assert_eq!(image::load_from_memory(&saved).unwrap().width(), 6);
        }
    }
}
