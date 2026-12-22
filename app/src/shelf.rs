//! [저장폴더로 이동] — 만든 기상상황보고 · 일일상황보고를 공통 폴더의 그 달 자리로, 공통 이름으로 옮긴다(사용자 2026-12-22).
//!
//! - 기상상황보고 `(공통♣)일일 기상상황\2026년\12월\재난안전 일일 기상 상황(12.22.화. 17시기준).hwpx`
//! - 일일상황보고 `(공통★)일일상황보고\2026 일일상황보고\12월\재난안전 일일상황보고(12.21.월.07시 기준).hwpx`
//!
//! 날짜는 만든 파일 이름의 기준 일시에서. 공통 폴더(뿌리)는 바탕화면이 기본이고 화면에서 바꾸면 `main_prefs.json` 에 남는다.
//! 연 · 월 폴더는 만들지만 **뿌리는 만들지 않는다** — 자리가 틀리면 엉뚱한 곳에 쌓이지 않고 고르게 한다.

use crate::{home, panels};
use chrono::{Datelike, NaiveDate};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Weather,
    Daily,
}

impl Kind {
    fn pref(self) -> &'static str {
        match self {
            Kind::Weather => "shelf_weather",
            Kind::Daily => "shelf_daily",
        }
    }
    fn folder(self) -> &'static str {
        match self {
            Kind::Weather => "(공통♣)일일 기상상황",
            Kind::Daily => "(공통★)일일상황보고",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        match s {
            "weather" => Some(Kind::Weather),
            "daily" => Some(Kind::Daily),
            _ => None,
        }
    }
    fn key(self) -> &'static str {
        match self {
            Kind::Weather => "weather",
            Kind::Daily => "daily",
        }
    }
}

/// 만든 파일 이름 → (종류, 뿌리 아래 폴더, 새 이름). 옮길 수 있는 보고서가 아니면 None
fn target(name: &str) -> Option<(Kind, PathBuf, String)> {
    let (stem, ext) = name.rsplit_once('.')?;
    let ext = ext.to_lowercase();
    if ext != "hwp" && ext != "hwpx" {
        return None;
    }
    let (head, tm) = stem.split_once('_')?;
    let kind = match head {
        "기상상황보고" => Kind::Weather,
        "일일상황보고" => Kind::Daily,
        _ => return None,
    };
    let tm = tm
        .get(..10)
        .filter(|t| t.bytes().all(|b| b.is_ascii_digit()))?;
    let d = NaiveDate::parse_from_str(&tm[..8], "%Y%m%d").ok()?;
    let (y, m, day) = (d.year(), d.month(), d.day());
    let wd =
        ["월", "화", "수", "목", "금", "토", "일"][d.weekday().num_days_from_monday() as usize];
    Some(match kind {
        Kind::Weather => (
            kind,
            PathBuf::from(format!("{y}년")).join(format!("{m}월")),
            format!(
                "재난안전 일일 기상 상황({m}.{day}.{wd}. {}시기준).{ext}",
                &tm[8..10]
            ),
        ),
        // 자료는 06시지만 보고는 늘 07시
        Kind::Daily => (
            kind,
            PathBuf::from(format!("{y} 일일상황보고")).join(format!("{m}월")),
            format!("재난안전 일일상황보고({m}.{day}.{wd}.07시 기준).{ext}"),
        ),
    })
}

/// 공통 폴더 — 고른 것, 없으면 바탕화면(원드라이브로 옮긴 바탕화면도)에 있는 것
fn root_of(kind: Kind) -> PathBuf {
    if let Some(p) = home::prefs()
        .get(kind.pref())
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        return PathBuf::from(p);
    }
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let user = var("USERPROFILE")
        .or_else(|| var("HOME"))
        .unwrap_or_default();
    let mut desks = vec![user.join("Desktop"), user.join("바탕 화면")];
    desks.extend(
        var("OneDrive")
            .into_iter()
            .flat_map(|o| [o.join("Desktop"), o.join("바탕 화면")]),
    );
    let all: Vec<PathBuf> = desks.iter().map(|d| d.join(kind.folder())).collect();
    all.iter().find(|p| p.is_dir()).unwrap_or(&all[0]).clone()
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// 옮길 곳 미리 보기
pub fn info(src: &Path) -> Value {
    let Some((kind, sub, name)) = target(&name_of(src)) else {
        return json!({"ok": false, "err": "기상상황보고 · 일일상황보고 한글 파일만 옮깁니다"});
    };
    if !src.is_file() {
        return json!({"ok": false, "err": "파일이 없습니다 — 이미 옮겼거나 지워졌습니다"});
    }
    let root = root_of(kind);
    let dir = root.join(sub);
    json!({"ok": true, "kind": kind.key(), "root": root, "root_ok": root.is_dir(), "dir": dir,
           "exists": dir.join(&name).exists(), "name": name})
}

/// 공통 폴더 바꾸기(고른 폴더를 기억)
pub fn set_root(kind: &str, dir: &str) -> Value {
    let Some(k) = Kind::parse(kind).filter(|_| Path::new(dir).is_dir()) else {
        return json!({"ok": false, "err": "폴더를 고르지 않았습니다"});
    };
    match panels::save(Map::from_iter([(k.pref().to_string(), json!(dir))])) {
        Ok(_) => json!({"ok": true}),
        Err(e) => json!({"ok": false, "err": e}),
    }
}

/// 옮기기 — `how`: "over"(같은 이름을 덮어씀) · "new"((2) 를 붙임) · 그 밖(같은 이름이 있으면 멈춤)
pub fn put(src: &Path, how: &str) -> Value {
    let Some((kind, _, _)) = target(&name_of(src)) else {
        return info(src);
    };
    match put_in(src, &root_of(kind), how) {
        Ok(p) => json!({"ok": true, "path": p, "name": name_of(&p), "dir": p.parent()}),
        Err(e) => json!({"ok": false, "err": e}),
    }
}

fn put_in(src: &Path, root: &Path, how: &str) -> Result<PathBuf, String> {
    let (_, sub, name) = target(&name_of(src)).ok_or("옮길 수 없는 파일입니다")?;
    if !root.is_dir() {
        return Err(format!("공통 폴더가 없습니다 — {}", root.display()));
    }
    let dir = root.join(sub);
    std::fs::create_dir_all(&dir).map_err(|e| format!("폴더를 못 만들었습니다 — {e}"))?;
    let mut dst = dir.join(&name);
    if dst.exists() {
        match how {
            "over" => {}
            "new" => {
                let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, "hwpx"));
                dst = (2..)
                    .map(|k| dir.join(format!("{stem}({k}).{ext}")))
                    .find(|p| !p.exists())
                    .unwrap_or(dst);
            }
            _ => return Err("같은 이름의 파일이 이미 있습니다".into()),
        }
    }
    move_whole(src, &dst)?;
    Ok(dst)
}

/// 통째로 옮기거나 그대로 두거나 — 다른 드라이브면 베낀 뒤 원본을 지운다(원본을 못 지우면 베낀 것을 걷는다: 두 벌이 되지 않게)
fn move_whole(src: &Path, dst: &Path) -> Result<(), String> {
    const OPEN: &str = "옮기지 못했습니다 — 한글에서 열려 있으면 저장하고 닫은 뒤 다시 누르세요";
    let Err(e) = std::fs::rename(src, dst) else {
        return Ok(());
    };
    if e.kind() != std::io::ErrorKind::CrossesDevices {
        return Err(format!("{OPEN} ({e})"));
    }
    let tmp = dst.with_extension("옮기는중");
    let clean = |m: String| {
        let _ = std::fs::remove_file(&tmp);
        m
    };
    let n = std::fs::copy(src, &tmp).map_err(|e| clean(format!("베끼지 못했습니다 — {e}")))?;
    if std::fs::metadata(src).map(|m| m.len()).ok() != Some(n) {
        return Err(clean(
            "베끼는 사이 파일이 바뀌었습니다 — 다시 누르세요".into(),
        ));
    }
    // 덮어쓸 파일이 열려 있을 수 있다 — 자리를 바꾼 뒤에 원본을 지운다. 그 뒤 원본을 못 지우면 알린다(내용은 두 곳 다 온전)
    std::fs::rename(&tmp, dst).map_err(|e| clean(format!("{OPEN} ({e})")))?;
    std::fs::remove_file(src).map_err(|e| {
        format!("공통 폴더에는 넣었지만 원래 파일을 지우지 못했습니다 — 한글에서 닫은 뒤 원래 파일을 지우세요 ({e})")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_report_date() {
        let t = |n: &str| target(n).map(|(k, d, n)| (k, d.to_string_lossy().replace('\\', "/"), n));
        assert_eq!(
            t("기상상황보고_202612221700.hwpx"),
            Some((
                Kind::Weather,
                "2026년/12월".into(),
                "재난안전 일일 기상 상황(12.22.화. 17시기준).hwpx".into()
            ))
        );
        assert_eq!(
            t("일일상황보고_202612210600(3).hwp"),
            Some((
                Kind::Daily,
                "2026 일일상황보고/12월".into(),
                "재난안전 일일상황보고(12.21.월.07시 기준).hwp".into()
            ))
        );
        // 해 · 달이 바뀌면 폴더도
        assert_eq!(
            t("기상상황보고_202701010700.hwpx"),
            Some((
                Kind::Weather,
                "2027년/1월".into(),
                "재난안전 일일 기상 상황(1.1.금. 07시기준).hwpx".into()
            ))
        );
        for n in [
            "카톡보고_202612220500.txt",
            "기상상황보고_2026.hwpx",
            "기상상황보고_202613401700.hwpx",
            "상황판단회의_202612221700.hwpx",
        ] {
            assert_eq!(t(n), None, "{n}");
        }
    }

    #[test]
    fn moves_into_month_folder() {
        let d = std::env::temp_dir().join(format!("shelf{}", std::process::id()));
        let root = d.join("공통");
        let out = d.join("output");
        std::fs::create_dir_all(&out).unwrap();
        let mk = |n: &str, t: &str| {
            let p = out.join(n);
            std::fs::write(&p, t).unwrap();
            p
        };
        let a = mk("기상상황보고_202612221700.hwpx", "하나");
        assert!(
            put_in(&a, &root, "")
                .unwrap_err()
                .contains("공통 폴더가 없습니다")
        );
        assert!(a.is_file() && !root.exists(), "뿌리는 만들지 않는다");
        std::fs::create_dir_all(&root).unwrap();
        let p = put_in(&a, &root, "").unwrap();
        assert!(!a.exists());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "하나");
        // 같은 이름이 있으면 멈추고, 고르면 덮어쓰거나 (2)
        let b = mk("기상상황보고_202612221700(2).hwpx", "둘");
        assert!(put_in(&b, &root, "").is_err() && b.is_file());
        let q = put_in(&b, &root, "new").unwrap();
        assert!(name_of(&q).ends_with("17시기준)(2).hwpx"), "{q:?}");
        let c = mk("기상상황보고_202612221700.hwpx", "셋");
        assert_eq!(put_in(&c, &root, "over").unwrap(), p);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "셋");
        let _ = std::fs::remove_dir_all(&d);
    }
}
