//! [위키] — LLM 위키 볼트(옵시디언 꼴 md 폴더)를 **읽기만** 해서 화면에 넘긴다. 파이썬 `webui/wiki.py` · `wiki_sync.py` 와 같은 답.
//!
//! - 출처 `server`(배포 PC): 기상 서버 판을 받아 앱 폴더 `wiki_local/vault` 사본으로 쓴다 — 파이썬 판과 **같은 폴더 · 같은 meta.json**
//! - 출처 `folder`(원본이 있는 노트북): 설정 `wiki_dir`(기본 D:\재난)를 그대로
//! - 글 = 노드, 본문 [[링크]] = 선. 분류는 폴더(대응/풍수해 아래는 한 단계 더). 바뀐 글만 다시 읽는다(캐시 `logs/wiki_cache_rs.json`)
//! - 상위 · 하위 관계는 머리말 `up`(상위 글 링크 목록, 첫째가 주 상위) — 글마다 `up` 으로 넘기고 본문 링크 수에는 섞지 않는다
//! - 볼트 밖은 읽지 않는다 — 화면에는 글 id 만 오간다
//! - **고치기**(2026-11-27): 앱 [위키] 편집([`save`]) · 이 PC 옵시디언에서 사본을 고치면([`obsidian_open`]) 서버
//!   `POST /api/wiki/note` 로 NAS 원본에 쓴다. 사본 글마다 받은 때 지문을 `wiki_local/base.json` 에 두고, 다르면 '고친 글'로
//!   30초마다 올린다([`start`] → [`push`]). 그 사이 원본이 바뀌었으면(409) 내 글은 `wiki_local/충돌/` 로 옮기고 원본을 받는다.
//!   새 판을 받을 때는 폴더를 통째로 바꾸지 않고 글마다 고쳐 쓴다 — 옵시디언이 열고 있어도 되고 `.obsidian/` 이 산다.
//!   지우기 · 이름 바꾸기는 올리지 않는다(다음 판에 되살아난다).

use crate::{home, server};
use regex::Regex;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Instant;

use jaenan_ui::opts::SCHEMA;
static LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\[([^\]|#^]+)(?:[#^][^\]|]*)?(?:\|[^\]]*)?\]\]").unwrap());
static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)```.*?```").unwrap());
static FM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)\A---\n(.*?)\n---\n").unwrap());

const DEFAULT_VAULT: &str = r"D:\재난";
const CACHE_V: u64 = 2; // 글에서 뽑는 것이 달라지면 올린다 — 안 바뀐 글도 다시 읽게(2 = 상위 글 · 따옴표 벗기기)
const MAX_FILE: u64 = 3 * 1024 * 1024; // 글 하나(서버 wiki_store 와 같다)
const MAX_TOTAL: u64 = 80 * 1024 * 1024;

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

// ── 자리 ──

fn copy_dir() -> PathBuf {
    home::root().join("wiki_local")
}
/// 사본 볼트 — 옵시디언에서 볼트 이름으로 보이므로 '재난위키'(예전 파이썬 판 'vault' 는 옮긴다)
fn copy_vault() -> PathBuf {
    let v = copy_dir().join("재난위키");
    let old = copy_dir().join("vault");
    if !v.exists() && old.is_dir() {
        let _ = std::fs::rename(&old, &v);
    }
    v
}
fn base_file() -> PathBuf {
    copy_dir().join("base.json")
}
fn meta_file() -> PathBuf {
    copy_dir().join("meta.json")
}

/// 이 PC 사본의 판 → {ver, at, sha, files, from} 또는 Null
pub fn local_meta() -> Value {
    if !copy_vault().is_dir() {
        return Value::Null;
    }
    std::fs::read(meta_file())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}

fn wiki_dir(p: &Map<String, Value>) -> String {
    p.get("wiki_dir")
        .map(s)
        .filter(|x| !x.is_empty())
        .unwrap_or_else(|| DEFAULT_VAULT.into())
}

pub fn source(p: &Map<String, Value>) -> &'static str {
    match p.get("wiki_src").and_then(|v| v.as_str()) {
        Some("server") => "server",
        Some("folder") => "folder",
        _ if Path::new(&wiki_dir(p)).is_dir() => "folder",
        _ => "server",
    }
}

fn vault(p: &Map<String, Value>) -> PathBuf {
    if source(p) == "server" {
        let _ = unpack_seed();
        copy_vault()
    } else {
        PathBuf::from(wiki_dir(p))
    }
}

// ── 색인 ──

fn list(v: &str) -> Vec<String> {
    v.trim()
        .trim_matches(['[', ']'])
        .split(',')
        .map(|a| a.trim().trim_matches(['"', '\'']).to_string())
        .filter(|a| !a.is_empty())
        .collect()
}

/// 머리말 값 — 감싼 따옴표를 옵시디언처럼 벗긴다
fn plain(v: &str) -> String {
    if v.starts_with('"') {
        return serde_json::from_str(v).unwrap_or_else(|_| v.into());
    }
    match v.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
        Some(x) => x.replace("''", "'"),
        None => v.into(),
    }
}

/// 머리말 목록 속성(up · tags · aliases)의 줄들 — 한 줄 꼴 `[가, 나]` 도, 옵시디언이 저장하는 여러 줄 꼴 `- 가` 도
fn rows<'a>(head: &'a str, key: &str) -> Vec<&'a str> {
    let mut on = false;
    let mut out = vec![];
    for line in head.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let mut v = t.trim_start_matches("- ");
        if !line.starts_with([' ', '-']) {
            let (k, rest) = line.split_once(':').unwrap_or((line, ""));
            on = k.trim() == key;
            v = rest;
        }
        if on {
            out.push(v);
        }
    }
    out
}

/// [[링크]] 의 글 이름 — 적은 차례대로
fn links_in(t: &str) -> Vec<String> {
    LINK.captures_iter(t).map(|c| c[1].to_string()).collect()
}

/// #태그 — 앞 글자가 낱말 · / · & · # 이면 태그가 아니다(파이썬 `(?<![\w/&#])#` 와 같다)
fn tags_in(body: &str) -> Vec<String> {
    let b = CODE.replace_all(body, "");
    let chars: Vec<char> = b.chars().collect();
    let mut out = vec![];
    let ok = |c: char| {
        c.is_alphanumeric() || c == '_' || c == '/' || c == '-' || ('가'..='힣').contains(&c)
    };
    for i in 0..chars.len() {
        if chars[i] != '#' {
            continue;
        }
        if i > 0 {
            let p = chars[i - 1];
            if p.is_alphanumeric() || p == '_' || p == '/' || p == '&' || p == '#' {
                continue;
            }
        }
        let t: String = chars[i + 1..]
            .iter()
            .take_while(|c| ok(**c) && (c.is_ascii() || ('가'..='힣').contains(*c)))
            .collect();
        if !t.is_empty() {
            out.push(t);
        }
    }
    out
}

fn group_of(parts: &[&str]) -> String {
    let flood: Vec<String> = SCHEMA["wiki"]["flood_sub"]
        .as_array()
        .into_iter()
        .flatten()
        .map(s)
        .collect();
    if parts.len() > 2 && parts[0] == "대응" && parts[1] == "풍수해" {
        return if flood.iter().any(|x| x == parts[2]) {
            parts[2].into()
        } else {
            "풍수해 기타".into()
        };
    }
    if parts.first() == Some(&"대응") {
        return parts
            .get(1)
            .map(|x| x.to_string())
            .unwrap_or_else(|| "대응".into());
    }
    parts
        .first()
        .map(|x| x.to_string())
        .unwrap_or_else(|| "목차".into())
}

fn note(path: &Path, rel: &str) -> std::io::Result<Value> {
    let txt = String::from_utf8_lossy(&std::fs::read(path)?).replace("\r\n", "\n");
    let mut fm: HashMap<String, String> = HashMap::new();
    let (mut head, mut body) = ("", txt.as_str());
    if let Some(m) = FM.captures(&txt) {
        head = m.get(1).unwrap().as_str();
        for line in head.lines() {
            if let Some((k, v)) = line.split_once(':') {
                fm.insert(k.trim().into(), plain(v.trim()));
            } else {
                fm.insert(line.trim().into(), String::new());
            }
        }
        body = &txt[m.get(0).unwrap().end()..];
    }
    let parts: Vec<&str> = rel.split('/').collect();
    let dirs = &parts[..parts.len() - 1];
    let id = parts.last().unwrap().trim_end_matches(".md").to_string();
    let g = |k: &str| fm.get(k).cloned().unwrap_or_default();
    let many = |k: &str| -> Vec<String> { rows(head, k).into_iter().flat_map(list).collect() };
    let mut tags: BTreeSet<String> = many("tags").into_iter().collect();
    tags.extend(tags_in(body));
    let up: Vec<String> = rows(head, "up").into_iter().flat_map(links_in).collect();
    Ok(
        json!({"id": id, "group": group_of(dirs), "sub": dirs.join(" › "), "path": rel, "type": g("type"), "summary": g("summary"),
              "updated": g("updated"), "aliases": many("aliases"), "tags": tags, "up": up, "body": body, "links": links_in(body)}),
    )
}

fn cache_file() -> PathBuf {
    home::root().join("logs").join("wiki_cache_rs.json")
}

pub fn index(root: &Path) -> Value {
    let t0 = Instant::now();
    if !root.is_dir() {
        return json!({"err": format!("위키 폴더가 없습니다: {} — 설정에서 위키 폴더를 고르세요", root.display()), "root": root});
    }
    let root_s = root.to_string_lossy().into_owned();
    let cache: Value = std::fs::read(cache_file())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(json!({}));
    let old = if s(&cache["root"]) == root_s && cache["v"] == CACHE_V {
        cache["files"].as_object().cloned().unwrap_or_default()
    } else {
        Map::new()
    };
    let skip: HashSet<String> = SCHEMA["wiki"]["exclude"]
        .as_array()
        .into_iter()
        .flatten()
        .map(s)
        .collect();
    let mut new = Map::new();
    let mut notes: Vec<Value> = vec![];
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut reread = 0;
    let mut stack = vec![root.to_path_buf()];
    let mut files: Vec<(PathBuf, String)> = vec![];
    while let Some(d) = stack.pop() {
        let mut ents: Vec<_> = std::fs::read_dir(&d)
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        ents.sort_by_key(|e| e.file_name());
        for e in ents {
            let name = e.file_name().to_string_lossy().into_owned();
            let p = e.path();
            if p.is_dir() {
                if !skip.contains(&name) && !name.starts_with('.') {
                    stack.push(p);
                }
            } else if name.ends_with(".md") {
                let rel = p
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                files.push((p, rel));
            }
        }
    }
    files.sort_by(|a, b| a.1.cmp(&b.1));
    for (p, rel) in files {
        let Ok(md) = std::fs::metadata(&p) else {
            continue;
        };
        let mt = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let key = json!([mt, md.len()]);
        let e = match old.get(&rel).filter(|e| e["key"] == key) {
            Some(e) => e.clone(),
            None => {
                let Ok(n) = note(&p, &rel) else { continue };
                reread += 1;
                json!({"key": key, "note": n})
            }
        };
        let n = e["note"].clone();
        if seen_ids.insert(s(&n["id"])) {
            notes.push(n); // 같은 이름이 둘이면 먼저 찾은 것
        }
        new.insert(rel, e);
    }
    if reread > 0 || new.len() != old.len() {
        let _ = std::fs::create_dir_all(cache_file().parent().unwrap());
        let tmp = cache_file().with_extension("json.tmp");
        if std::fs::write(
            &tmp,
            serde_json::to_vec(&json!({"v": CACHE_V, "root": root_s, "files": new}))
                .unwrap_or_default(),
        )
        .is_ok()
        {
            let _ = std::fs::rename(&tmp, cache_file());
        }
    }
    let ids: HashSet<String> = notes.iter().map(|n| s(&n["id"])).collect();
    let mut alias: Map<String, Value> = Map::new();
    for n in &notes {
        for a in n["aliases"].as_array().into_iter().flatten() {
            alias.entry(s(a)).or_insert(n["id"].clone());
        }
    }
    let find = |t: &str| -> Option<String> {
        let t = t.trim();
        let base = t.rsplit('/').next().unwrap_or(t);
        if ids.contains(t) {
            Some(t.into())
        } else if let Some(a) = alias.get(t) {
            Some(s(a))
        } else if ids.contains(base) {
            Some(base.into())
        } else {
            None
        }
    };
    let mut links = vec![];
    let mut seen = HashSet::new();
    let mut deg: HashMap<String, i64> = ids.iter().map(|i| (i.clone(), 0)).collect();
    for n in &notes {
        let src = s(&n["id"]);
        for t in n["links"].as_array().into_iter().flatten() {
            if let Some(g) = find(&s(t))
                && g != src
                && seen.insert((src.clone(), g.clone()))
            {
                *deg.get_mut(&src).unwrap() += 1;
                *deg.get_mut(&g).unwrap() += 1;
                links.push(json!({"source": src, "target": g}));
            }
        }
    }
    let nodes: Vec<Value> = notes
        .into_iter()
        .map(|mut n| {
            let id = s(&n["id"]);
            let mut seen = HashSet::from([id.clone()]);
            let up: Vec<String> = n["up"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|t| find(&s(t)))
                .filter(|g| seen.insert(g.clone()))
                .collect();
            let o = n.as_object_mut().unwrap();
            o.insert("up".into(), json!(up));
            o.remove("links");
            o.insert("deg".into(), json!(deg[&id]));
            n
        })
        .collect();
    json!({"root": root_s, "nodes": nodes, "links": links, "alias": alias, "reread": reread, "took": (t0.elapsed().as_secs_f64() * 100.0).round() / 100.0})
}

// ── 서버에서 받기 ──

/// zip 안 이름 — 상대 경로 · .md 만(서버 wiki_store.이름검사 와 같다)
fn name_ok(name: &str) -> Result<String, String> {
    let n = name.replace('\\', "/");
    let drive = n.len() > 1 && n.as_bytes()[1] == b':' && n.as_bytes()[0].is_ascii_alphabetic();
    if n.is_empty()
        || n.starts_with('/')
        || drive
        || n.contains('\0')
        || n.split('/').any(|p| p.is_empty() || p == "." || p == "..")
        || !n.to_lowercase().ends_with(".md")
    {
        return Err(format!(
            "받을 수 없는 이름: {}",
            n.chars().take(80).collect::<String>()
        ));
    }
    Ok(n)
}

/// 묶음 지문 — 서버 wiki_store.검사 와 같은 셈(이름 차례로 이름 \0 내용 \0)
fn zip_sha(raw: &[u8]) -> Result<String, String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(raw))
        .map_err(|_| "zip 이 아닙니다".to_string())?;
    let mut names: Vec<String> = (0..z.len())
        .filter_map(|i| {
            z.by_index(i)
                .ok()
                .filter(|f| !f.is_dir())
                .map(|f| f.name().to_string())
        })
        .collect();
    names.sort();
    let mut h = Sha256::new();
    for n in names {
        let mut f = z.by_name(&n).map_err(|e| e.to_string())?;
        let mut data = vec![];
        f.read_to_end(&mut data).map_err(|e| e.to_string())?;
        h.update(n.as_bytes());
        h.update([0u8]);
        h.update(&data);
        h.update([0u8]);
    }
    Ok(format!("{:x}", h.finalize()))
}

fn sha_hex(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}

fn read_base() -> HashMap<String, String> {
    std::fs::read(base_file())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
fn write_base(m: &HashMap<String, String>) -> Result<(), String> {
    std::fs::create_dir_all(copy_dir()).map_err(|e| e.to_string())?;
    let tmp = base_file().with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(m).unwrap_or_default()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, base_file()).map_err(|e| e.to_string())
}

/// 상대 경로 → 사본 볼트 안 경로(이름 검사 · 숨김 폴더 막기)
fn rel_path(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let n = name_ok(rel)?;
    if n.split('/').any(|p| p.starts_with('.')) {
        return Err("숨김 폴더의 글은 다루지 않습니다".into());
    }
    Ok(n.split('/')
        .fold(root.to_path_buf(), |acc, part| acc.join(part)))
}

/// 사본 볼트의 .md 전부 → (상대 경로, 경로)
fn vault_files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = vec![];
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let p = e.path();
            if name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else if name.to_lowercase().ends_with(".md") {
                out.push((
                    p.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                    p,
                ));
            }
        }
    }
    out
}

/// 이 PC 사본에서 고친(또는 새로 만든) 글 — 받은 때 지문과 다른 것. 빈 글(옵시디언 '제목 없음')은 뺀다
pub fn pending() -> Vec<String> {
    if !copy_vault().is_dir() {
        return vec![];
    }
    if !base_file().exists() {
        // 예전 판(지문 기록 전)에 받은 사본 — 지금 글을 받은 그대로로 본다(전부 '고친 글'로 올리지 않게)
        let m: HashMap<String, String> = vault_files(&copy_vault())
            .into_iter()
            .filter_map(|(r, p)| Some((r, sha_hex(&std::fs::read(p).ok()?))))
            .collect();
        let _ = write_base(&m);
    }
    let base = read_base();
    vault_files(&copy_vault())
        .into_iter()
        .filter_map(|(rel, p)| {
            let b = std::fs::read(&p).ok()?;
            if b.iter().all(|c| c.is_ascii_whitespace()) {
                return None;
            }
            (base.get(&rel) != Some(&sha_hex(&b))).then_some(rel)
        })
        .collect()
}

/// 묶음 → 사본볼트. .md · 상대 경로만. 글마다 바뀐 것만 고쳐 쓰고 없어진 글은 지운다 —
/// 이 PC 에서 고치고 아직 못 올린 글은 건드리지 않는다(지문도 옛 것 그대로 — 올릴 때 충돌을 알아챈다)
fn unpack(raw: &[u8], meta: &Value) -> Result<(), String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(raw))
        .map_err(|_| "zip 이 아닙니다".to_string())?;
    let mut got: Vec<(String, Vec<u8>)> = vec![];
    let mut total = 0;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let n = name_ok(f.name())?;
        total += f.size();
        if f.size() > MAX_FILE || total > MAX_TOTAL {
            return Err("묶음이 너무 큽니다".into());
        }
        let mut data = vec![];
        f.read_to_end(&mut data).map_err(|e| e.to_string())?;
        got.push((n, data));
    }
    let root = copy_vault();
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let keep: HashSet<String> = pending().into_iter().collect();
    let old_base = read_base();
    let mut base = HashMap::new();
    let names: HashSet<String> = got.iter().map(|x| x.0.clone()).collect();
    for (n, data) in &got {
        let p = rel_path(&root, n)?;
        if keep.contains(n) {
            if let Some(b) = old_base.get(n) {
                base.insert(n.clone(), b.clone());
            }
            continue;
        }
        if std::fs::read(&p).ok().as_deref() != Some(data.as_slice()) {
            std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
            let tmp = p.with_extension("md.part");
            std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
        }
        base.insert(n.clone(), sha_hex(data));
    }
    for (rel, p) in vault_files(&root) {
        if !names.contains(&rel) && !keep.contains(&rel) {
            let _ = std::fs::remove_file(p); // 원본에서 없어진 글
        }
    }
    write_base(&base)?;
    let tmp = meta_file().with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(meta).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, meta_file()).map_err(|e| e.to_string())
}

/// 사본이 없을 때 설치본에 든 비상 사본(앱 폴더 wiki_seed.zip)으로
fn unpack_seed() -> Option<Value> {
    let p = home::root().join("wiki_seed.zip");
    if !p.is_file() || !local_meta().is_null() {
        return None;
    }
    let raw = std::fs::read(&p).ok()?;
    let at = std::fs::metadata(&p)
        .ok()?
        .modified()
        .ok()
        .map(|t| {
            chrono::DateTime::<chrono::Local>::from(t)
                .format("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_default();
    let meta = json!({"ver": "", "at": at, "sha": "", "from": "seed"});
    unpack(&raw, &meta).ok().map(|_| meta)
}

async fn server_meta() -> Result<Value, String> {
    if home::key("WEATHER_SERVER_TOKEN").is_empty() {
        return Err("기상 서버 주소 · 토큰이 없습니다(설정 › API 키 · 연결)".into());
    }
    match server::get_json("/api/wiki", 8).await {
        Ok(v) if v["ok"] == json!(true) => Ok(v),
        Ok(v) => Err(s(&v["error"])),
        Err(e) if e.contains("404") || e.contains("없") => {
            Err("서버에 아직 올린 위키가 없습니다".into())
        }
        Err(e) => Err(e),
    }
}

pub async fn status(with_server: bool) -> Value {
    let p = home::prefs();
    let src = source(&p);
    let mut out =
        json!({"src": src, "local": Value::Null, "server": Value::Null, "err": "", "newer": false});
    if src != "server" {
        return out;
    }
    let local = if local_meta().is_null() {
        unpack_seed().unwrap_or(Value::Null)
    } else {
        local_meta()
    };
    out["local"] = local.clone();
    if with_server {
        match server_meta().await {
            Ok(sv) => {
                out["newer"] = json!(s(&local["sha"]) != s(&sv["sha"]));
                out["server"] = sv;
            }
            Err(e) => out["err"] = json!(e),
        }
    }
    out
}

pub async fn update() -> Result<Value, String> {
    if !pending().is_empty() {
        let _ = push().await; // 고친 글을 먼저 올린다(못 올린 것은 사본에 그대로 남는다)
    }
    let d = server_meta().await?;
    let now = local_meta();
    if !now.is_null() && s(&now["sha"]) == s(&d["sha"]) {
        let mut st = status(false).await;
        st["server"] = d;
        st["newer"] = json!(false);
        st["same"] = json!(true);
        return Ok(st);
    }
    let raw = server::download("/api/wiki/zip")
        .await
        .map_err(|e| format!("위키 묶음을 못 받았습니다 — {e}"))?;
    if zip_sha(&raw)? != s(&d["sha"]) {
        return Err("받은 묶음이 서버 판과 다릅니다 — 다시 눌러 주세요".into());
    }
    let meta = json!({"ver": d["ver"], "at": d["at"], "sha": d["sha"], "files": d["files"], "from": "server"});
    unpack(&raw, &meta)?;
    let mut st = status(false).await;
    st["server"] = d;
    st["newer"] = json!(false);
    st["same"] = json!(false);
    st["got"] = json!(raw.len());
    Ok(st)
}

/// 화면 [위키] — 처음(서버 출처인데 사본이 없으면) 서버에서 받아 둔 뒤 색인
pub async fn read() -> Value {
    let p = home::prefs();
    let src = source(&p);
    if src == "server"
        && local_meta().is_null()
        && unpack_seed().is_none()
        && let Err(e) = update().await
    {
        return json!({"err": format!("위키를 서버에서 못 받았습니다 — {e}"), "src": "server"});
    }
    let mut d = index(&vault(&p));
    d["src"] = json!(src);
    d["local"] = if src == "server" {
        local_meta()
    } else {
        Value::Null
    };
    d
}

pub fn vault_dir() -> PathBuf {
    vault(&home::prefs())
}

// ── 고치기 ──

// ── 관리자(2026-12-02) — 서버 /api/wiki/admin/* 로 받은 열쇠를 wiki_local/admin.json 에. 열쇠가 있으면 고친 글이
//    검토 없이 원본에 들어간다(서버가 auto 로 쌓고 claude-dev wiki-queue auto 가 1분 안에 반영 · 커밋 · push).
fn admin_file() -> PathBuf {
    copy_dir().join("admin.json")
}
fn admin_token() -> String {
    std::fs::read(admin_file())
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .map(|v| s(&v["token"]))
        .unwrap_or_default()
}
/// {login} — 로그인 안 했으면 login 이 빈 글자
pub fn admin() -> Value {
    let v = std::fs::read(admin_file())
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .unwrap_or(json!({}));
    json!({"ok": true, "login": s(&v["login"])})
}
fn admin_keep(v: &Value) -> Value {
    if s(&v["token"]).is_empty() {
        return json!({"ok": true, "login": v["login"], "must_change": v["must_change"]});
    }
    let _ = std::fs::create_dir_all(copy_dir());
    match std::fs::write(
        admin_file(),
        serde_json::to_vec(&json!({"login": v["login"], "token": v["token"]})).unwrap_or_default(),
    ) {
        Ok(_) => json!({"ok": true, "login": v["login"], "must_change": false}),
        Err(e) => json!({"ok": false, "err": format!("열쇠를 저장하지 못했습니다 — {e}")}),
    }
}
/// 관리자 로그인 → {ok, login, must_change} — must_change 면 열쇠 없음(먼저 비밀번호를 바꾼다: [`admin_passwd`])
pub async fn admin_login(login: &str, pw: &str) -> Value {
    match server::post_raw(
        "/api/wiki/admin/login",
        &json!({"login": login, "pw": pw}),
        20,
    )
    .await
    {
        Ok((200, v)) => admin_keep(&v),
        Ok((_, v)) => {
            json!({"ok": false, "err": v["error"].as_str().unwrap_or("로그인하지 못했습니다")})
        }
        Err(e) => json!({"ok": false, "err": e}),
    }
}
pub async fn admin_passwd(login: &str, old: &str, new: &str) -> Value {
    match server::post_raw(
        "/api/wiki/admin/passwd",
        &json!({"login": login, "old": old, "new": new}),
        20,
    )
    .await
    {
        Ok((200, v)) => admin_keep(&v),
        Ok((_, v)) => {
            json!({"ok": false, "err": v["error"].as_str().unwrap_or("바꾸지 못했습니다")})
        }
        Err(e) => json!({"ok": false, "err": e}),
    }
}
pub fn admin_logout() -> Value {
    let _ = std::fs::remove_file(admin_file());
    json!({"ok": true})
}
/// 서버로 보내는 고침 본문 — 관리자 열쇠가 있으면 붙인다
fn note_body(rel: &str, base: &str, text: &str) -> Value {
    let mut b = json!({"path": rel, "base": base, "text": text, "who": who()});
    let k = admin_token();
    if !k.is_empty() {
        b["admin"] = json!(k);
    }
    b
}

fn who() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default()
}

/// 글 원문(머리말 포함) → {path, text, sha, exists}
pub fn get(rel: &str) -> Value {
    let p = match rel_path(&vault_dir(), rel) {
        Ok(p) => p,
        Err(e) => return json!({"ok": false, "err": e}),
    };
    match std::fs::read(&p) {
        Ok(b) => {
            json!({"ok": true, "path": rel, "text": String::from_utf8_lossy(&b).replace("\r\n", "\n"), "sha": sha_hex(&b), "exists": true})
        }
        Err(_) => json!({"ok": true, "path": rel, "text": "", "sha": "", "exists": false}),
    }
}

fn write_note(p: &Path, text: &str) -> Result<Vec<u8>, String> {
    let data = text.replace("\r\n", "\n").into_bytes();
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("md.part");
    std::fs::write(&tmp, &data).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, p).map_err(|e| e.to_string())?;
    Ok(data)
}

/// 화면 편집 저장. base = 고치기 시작한 글의 지문(새 글은 "").
/// → {ok, sha} · {ok:false, conflict:true, text, sha}(그 사이 바뀜) · {ok:true, queued:true}(서버에 안 닿아 이 PC 에만 — 닿으면 올림)
pub async fn save(rel: &str, base: &str, text: &str) -> Value {
    let p = home::prefs();
    if text.trim().is_empty() {
        return json!({"ok": false, "err": "빈 글은 저장하지 않습니다"});
    }
    let root = vault(&p);
    let path = match rel_path(&root, rel) {
        Ok(x) => x,
        Err(e) => return json!({"ok": false, "err": e}),
    };
    let now = std::fs::read(&path).ok();
    if source(&p) == "folder" {
        // 원본 폴더를 바로 — 그 사이 바뀌었으면(옵시디언 · 동기화) 묻는다
        let cur = now.as_deref().map(sha_hex).unwrap_or_default();
        if cur != base {
            return json!({"ok": false, "conflict": true, "text": String::from_utf8_lossy(now.as_deref().unwrap_or(b"")).replace("\r\n", "\n"), "sha": cur});
        }
        return match write_note(&path, text) {
            Ok(d) => json!({"ok": true, "sha": sha_hex(&d)}),
            Err(e) => json!({"ok": false, "err": e}),
        };
    }
    let body = note_body(rel, base, text);
    match server::post_raw("/api/wiki/note", &body, 30).await {
        Ok((200, v)) if v["ok"] == json!(true) => {
            if let Err(e) = write_note(&path, text) {
                return json!({"ok": false, "err": e});
            }
            let mut b = read_base();
            b.insert(rel.to_string(), s(&v["sha"]));
            let _ = write_base(&b);
            let _ = update().await; // 서버가 방금 묶은 새 판으로 — 화면에 '새 판' 이 뜨지 않게(바뀐 글만 고쳐 쓴다)
            // 서버가 원본에 쓰지 않고 고치기 요청으로 쌓았으면(queued) 화면에 '요청 보냄'으로 — 승인 뒤 원본에 들어간다
            // 관리자(auto)면 1분 안에 원본 · git 에 — 화면에 '반영 중'으로
            let auto = v["auto"] == json!(true);
            json!({"ok": true, "sha": v["sha"], "ver": v["ver"], "requested": v["queued"] == json!(true) && !auto, "auto": auto})
        }
        Ok((409, v)) => json!({"ok": false, "conflict": true, "text": v["text"], "sha": v["sha"]}),
        Ok((_, v)) => {
            json!({"ok": false, "err": v["error"].as_str().unwrap_or("서버가 받지 않았습니다")})
        }
        Err(e) => {
            // 서버에 안 닿음 — 이 PC 사본에 두면 '고친 글'로 잡혀 닿을 때 올라간다(지문은 고치기 시작한 판 그대로)
            if now.as_deref().map(sha_hex).unwrap_or_default() != base {
                return json!({"ok": false, "err": format!("{e} — 그 사이 사본도 바뀌어 저장하지 않았습니다")});
            }
            match write_note(&path, text) {
                Ok(_) => json!({"ok": true, "queued": true, "err": e}),
                Err(e2) => json!({"ok": false, "err": e2}),
            }
        }
    }
}

/// 사본에서 고친 글을 서버로 → {pushed:[…], conflicts:[{path, mine}], err}
pub async fn push() -> Value {
    let mut out = json!({"pushed": [], "conflicts": [], "err": ""});
    if source(&home::prefs()) != "server" || home::key("WEATHER_SERVER_TOKEN").is_empty() {
        return out;
    }
    let root = copy_vault();
    for rel in pending() {
        let Ok(path) = rel_path(&root, &rel) else {
            continue;
        };
        let Ok(b) = std::fs::read(&path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&b).replace("\r\n", "\n");
        let base = read_base().get(&rel).cloned().unwrap_or_default();
        match server::post_raw("/api/wiki/note", &note_body(&rel, &base, &text), 30).await {
            Ok((200, v)) if v["ok"] == json!(true) => {
                if sha_hex(text.as_bytes()) != sha_hex(&b) {
                    let _ = write_note(&path, &text); // CRLF → LF(서버와 같은 지문)
                }
                let mut m = read_base();
                m.insert(rel.clone(), s(&v["sha"]));
                let _ = write_base(&m);
                out["pushed"].as_array_mut().unwrap().push(json!(rel));
            }
            Ok((409, v)) => {
                // 그 사이 원본이 바뀜 — 내 글은 충돌 폴더로, 사본은 원본으로
                let at = chrono::Local::now().format("%Y%m%d_%H%M%S");
                let mine = copy_dir().join("충돌").join(format!(
                    "{}_{at}.md",
                    rel.trim_end_matches(".md").replace('/', " › ")
                ));
                let _ = std::fs::create_dir_all(mine.parent().unwrap());
                let _ = std::fs::write(&mine, &b);
                let theirs = s(&v["text"]);
                if theirs.is_empty() {
                    let _ = std::fs::remove_file(&path);
                } else {
                    let _ = write_note(&path, &theirs);
                }
                let mut m = read_base();
                m.insert(rel.clone(), s(&v["sha"]));
                let _ = write_base(&m);
                out["conflicts"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"path": rel, "mine": mine}));
            }
            Ok((_, v)) => {
                out["err"] = json!(format!(
                    "{rel}: {}",
                    v["error"].as_str().unwrap_or("서버가 받지 않았습니다")
                ));
            }
            Err(e) => {
                out["err"] = json!(e);
                break; // 안 닿으면 다음 차례에
            }
        }
    }
    out
}

/// 켜져 있는 동안 — 30초마다 고친 글을 올리고, 5분마다 서버 새 판을 받는다(옵시디언에서 고친 것도 이렇게 올라간다)
pub fn start(app: tauri::AppHandle) {
    use tauri::Emitter;
    tauri::async_runtime::spawn(async move {
        let mut n = 0u32;
        loop {
            // 폴더 출처 — 위키 폴더가 git 사본이면 켤 때 · 5분마다 `git pull --ff-only`(NAS · 기상 서버가 꺼져 있어도 GitHub 에서 바로)
            let p = home::prefs();
            if source(&p) == "folder" && n.is_multiple_of(10) {
                let dir = PathBuf::from(wiki_dir(&p));
                if dir.join(".git").exists() {
                    let r = tauri::async_runtime::spawn_blocking(move || git_pull(&dir))
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()));
                    note_pull(&r);
                    if r == Ok(true) {
                        let _ = app.emit("ev", json!({"t": "wiki"}));
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            if source(&home::prefs()) != "server" || local_meta().is_null() {
                n += 1;
                continue;
            }
            let mut changed = false;
            if !pending().is_empty() {
                let r = push().await;
                changed |= !r["pushed"].as_array().unwrap().is_empty();
                for c in r["conflicts"].as_array().into_iter().flatten() {
                    changed = true;
                    let _ = app.emit("ev", json!({"t": "notice", "kind": "warn", "sticky": true, "title": "위키 — 그 사이 다른 곳에서 고친 글",
                        "text": format!("'{}' 은 서버 원본이 먼저 바뀌어 원본으로 되돌렸습니다. 내가 고친 글은 {} 에 있습니다.", s(&c["path"]), s(&c["mine"]))}));
                }
            }
            n += 1;
            if (changed || n.is_multiple_of(10))
                && let Ok(st) = update().await
            {
                changed |= st["same"] != json!(true);
            }
            if changed {
                let _ = app.emit("ev", json!({"t": "wiki"}));
            }
        }
    });
}

// ── 볼트 고르기 · 위키 설정 창(왼쪽 아래 볼트 이름 · ⚙) ──

/// 마지막 git pull — {at, ok, changed, err}. 위키 설정 창이 보인다
static LAST_PULL: std::sync::Mutex<Option<Value>> = std::sync::Mutex::new(None);

fn note_pull(r: &Result<bool, String>) {
    let at = chrono::Local::now().format("%m-%d %H:%M").to_string();
    *LAST_PULL.lock().unwrap() = Some(match r {
        Ok(c) => json!({"at": at, "ok": true, "changed": c}),
        Err(e) => json!({"at": at, "ok": false, "err": e}),
    });
}

/// 볼트 이름(폴더 끝 이름)
fn vault_name(dir: &str) -> String {
    Path::new(dir.trim_end_matches(['/', '\\']))
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| dir.to_string())
}

/// 최근 볼트 — 설정 `wiki_vaults`(지금 폴더가 맨 앞, 8개까지)
fn vaults(p: &Map<String, Value>) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    let now = wiki_dir(p);
    for d in std::iter::once(now).chain(
        p.get("wiki_vaults")
            .and_then(|x| x.as_array())
            .into_iter()
            .flatten()
            .map(s),
    ) {
        if !d.trim().is_empty() && !v.iter().any(|x| x == &d) {
            v.push(d);
        }
    }
    v.truncate(8);
    v
}

/// 위키 설정 창 · 볼트 목록 → {src, dir, name, vaults:[{dir, name, ok, git}], local, git, last_pull, check}
pub fn settings() -> Value {
    let p = home::prefs();
    let dir = wiki_dir(&p);
    let vs: Vec<Value> = vaults(&p)
        .iter()
        .map(|d| json!({"dir": d, "name": vault_name(d), "ok": Path::new(d).is_dir(), "git": Path::new(d).join(".git").exists()}))
        .collect();
    json!({
        "src": source(&p), "dir": dir, "name": vault_name(&dir), "vaults": vs,
        "local": local_meta(), "git": Path::new(&dir).join(".git").exists(),
        "last_pull": LAST_PULL.lock().unwrap().clone(), "check": dir_check(&dir),
    })
}

/// 볼트 바꾸기 — src 'server' | 'folder'(dir). 폴더는 최근 목록 맨 앞으로
pub fn set_vault(src: &str, dir: &str) -> Result<Value, String> {
    let p = home::prefs();
    let mut ch = Map::new();
    match src {
        "server" => {
            ch.insert("wiki_src".into(), json!("server"));
        }
        "folder" => {
            let d = dir.trim();
            if !Path::new(d).is_dir() {
                return Err(format!("그런 폴더가 없습니다 — {d}"));
            }
            let mut vs = vaults(&p);
            vs.retain(|x| x != d);
            vs.insert(0, d.to_string());
            vs.truncate(8);
            ch.insert("wiki_src".into(), json!("folder"));
            ch.insert("wiki_dir".into(), json!(d));
            ch.insert("wiki_vaults".into(), json!(vs));
        }
        _ => return Err("출처는 server 또는 folder".into()),
    }
    crate::panels::save(ch)?;
    Ok(settings())
}

/// 최근 목록에서 빼기(폴더는 그대로). 지금 쓰는 폴더는 못 뺀다
pub fn forget_vault(dir: &str) -> Result<Value, String> {
    let p = home::prefs();
    if wiki_dir(&p) == dir {
        return Err("지금 쓰는 볼트는 뺄 수 없습니다 — 다른 볼트로 바꾼 뒤에".into());
    }
    let vs: Vec<String> = vaults(&p).into_iter().filter(|x| x != dir).collect();
    let mut ch = Map::new();
    ch.insert("wiki_vaults".into(), json!(vs));
    crate::panels::save(ch)?;
    Ok(settings())
}

/// [지금 받기] — 폴더 출처면 git pull, 서버 출처면 서버 새 판 → {ok, changed, err}
pub async fn pull_now() -> Value {
    let p = home::prefs();
    if source(&p) == "server" {
        return match update().await {
            Ok(st) => json!({"ok": true, "changed": st["same"] != json!(true), "how": "server"}),
            Err(e) => json!({"ok": false, "err": e, "how": "server"}),
        };
    }
    let dir = PathBuf::from(wiki_dir(&p));
    if !dir.join(".git").exists() {
        return json!({"ok": false, "err": "이 폴더는 git 사본이 아닙니다 — GitHub 에서 git clone 한 폴더를 고르세요", "how": "git"});
    }
    let r = tauri::async_runtime::spawn_blocking(move || git_pull(&dir))
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
    note_pull(&r);
    match r {
        Ok(c) => json!({"ok": true, "changed": c, "how": "git"}),
        Err(e) => json!({"ok": false, "err": e, "how": "git"}),
    }
}

/// 설정 › 연결 프로그램 › 위키 폴더 — 고른 폴더가 위키인가 → {ok, path, why, warn}
pub fn dir_check(path: &str) -> Value {
    let d = PathBuf::from(path.trim());
    if path.trim().is_empty() {
        return json!({"ok": false, "path": "", "why": "폴더를 적거나 [찾기]로 고르세요"});
    }
    if !d.is_dir() {
        return json!({"ok": false, "path": d.display().to_string(), "why": "그런 폴더가 없습니다"});
    }
    fn count(dir: &Path, n: &mut usize, depth: u8) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if depth < 8 && !name.starts_with('.') {
                    count(&p, n, depth + 1);
                }
            } else if name.ends_with(".md") {
                *n += 1;
            }
        }
    }
    let mut n = 0;
    count(&d, &mut n, 0);
    let git = d.join(".git").exists();
    let why = format!(
        "글 {n}개 · {}",
        if git {
            "git 사본 — 켤 때 · 5분마다 GitHub 에서 새 글을 받습니다"
        } else {
            "git 사본이 아님 — 새 글은 이 폴더를 직접 바꿔야 들어옵니다"
        }
    );
    let mut out = json!({"ok": n > 0, "path": d.display().to_string(), "why": why});
    if n == 0 {
        out["warn"] = json!(".md 글이 없습니다 — 위키 폴더(jaenan-wiki 를 받은 곳)가 맞나요?");
    }
    out
}

/// 위키 폴더가 git 사본이면 `git pull --ff-only` → Ok(바뀌었나). git 사본이 아니면 Ok(false).
/// ⚠️ 덮어쓰지 않는다 — 이 PC 에서 고친 글과 겹치거나 갈라졌으면 실패로 두고(Err) 사람이 본다(위키 운영 규칙 6절)
fn git_pull(dir: &Path) -> Result<bool, String> {
    if !dir.join(".git").exists() {
        return Ok(false);
    }
    let git = |args: &[&str]| -> Result<String, String> {
        let mut c = std::process::Command::new("git");
        c.arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_HTTP_LOW_SPEED_LIMIT", "1000")
            .env("GIT_HTTP_LOW_SPEED_TIME", "8");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // 창 깜빡임 없이
        }
        let o = c
            .output()
            .map_err(|e| format!("git 을 못 띄웠습니다 — {e}"))?;
        if o.status.success() {
            Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
        } else {
            Err(String::from_utf8_lossy(&o.stderr)
                .trim()
                .chars()
                .take(300)
                .collect())
        }
    };
    let before = git(&["rev-parse", "HEAD"])?;
    git(&["pull", "--ff-only", "--quiet"])?;
    Ok(git(&["rev-parse", "HEAD"])? != before)
}

// ── 진짜 옵시디언으로 열기 ──

fn obsidian_config() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(std::env::var_os("HOME")?)
            .join("Library")
            .join("Application Support")
    } else {
        PathBuf::from(std::env::var_os("HOME")?).join(".config")
    };
    Some(base.join("obsidian").join("obsidian.json"))
}

fn obsidian_running() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq Obsidian.exe", "/NH"])
            .creation_flags(0x0800_0000)
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .to_lowercase()
                    .contains("obsidian.exe")
            })
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("pgrep")
            .args(["-x", "Obsidian"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

fn same_path(a: &str, b: &Path) -> bool {
    let norm = |x: &str| {
        let t = x.replace('\\', "/").trim_end_matches('/').to_string();
        if cfg!(windows) { t.to_lowercase() } else { t }
    };
    norm(a) == norm(&b.to_string_lossy())
}

/// 옵시디언 주소(obsidian://open…) — 볼트가 옵시디언에 없으면 obsidian.json 에 더한다(옵시디언이 꺼져 있을 때만)
pub fn obsidian_uri(rel: &str) -> Result<String, String> {
    let root = vault_dir();
    if !root.is_dir() {
        return Err("위키 사본이 아직 없습니다 — [위키]를 한 번 연 뒤 다시".into());
    }
    let cfg = obsidian_config().ok_or("옵시디언 설정 자리를 모릅니다")?;
    if !cfg.parent().is_some_and(|d| d.is_dir()) {
        return Err(
            "이 PC 에 옵시디언이 없습니다 — https://obsidian.md 에서 설치한 뒤 다시 누르세요(무료)"
                .into(),
        );
    }
    let mut j: Value = std::fs::read(&cfg)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(json!({}));
    let known = j["vaults"]
        .as_object()
        .is_some_and(|m| m.values().any(|v| same_path(&s(&v["path"]), &root)));
    if !known {
        if obsidian_running() {
            return Err(format!(
                "옵시디언이 켜져 있어 위키를 볼트로 더하지 못했습니다 — 옵시디언을 닫고 다시 누르거나, 옵시디언에서 '폴더를 볼트로 열기'로 {} 를 여세요",
                root.display()
            ));
        }
        let id = &sha_hex(root.to_string_lossy().as_bytes())[..16];
        if !j.is_object() {
            j = json!({});
        }
        if !j["vaults"].is_object() {
            j["vaults"] = json!({});
        }
        j["vaults"][id] = json!({"path": root, "ts": chrono::Local::now().timestamp_millis()});
        let tmp = cfg.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(&j).unwrap_or_default())
            .map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &cfg).map_err(|e| e.to_string())?;
    }
    let target = if rel.is_empty() {
        root.clone()
    } else {
        rel_path(&root, rel)?
    };
    let mut u = reqwest::Url::parse("obsidian://open").map_err(|e| e.to_string())?;
    if rel.is_empty() {
        u.query_pairs_mut()
            .append_pair("path", &target.join("index.md").to_string_lossy());
    } else {
        u.query_pairs_mut()
            .append_pair("path", &target.to_string_lossy());
    }
    Ok(u.to_string().replace('+', "%20")) // 옵시디언은 + 를 빈칸으로 읽지 않는다(진짜 + 는 %2B 로 이미 바뀌어 있다)
}

// ── AI 편집(2026-12-02) — 서버(server/wiki_ai.py)가 위키에서 근거 글을 찾아 고친 안을 쓴다. 단말기에는 AI 열쇠가 없다.
//    여기서는 안만 받는다 — 저장은 글마다 [`save`](관리자면 검토 없이, 아니면 고치기 요청) 그대로.

/// 서버에서 AI 를 쓸 수 있나 → {ok, model?, error?}  (서버가 옛 판이면 404 → 쓸 수 없음으로)
pub async fn ai_ready() -> Value {
    match server::get_raw("/api/wiki/ai", 10).await {
        Ok((200, v)) => v,
        Ok((_, v)) => {
            json!({"ok": false, "error": v["error"].as_str().unwrap_or("서버가 아직 AI 편집을 모릅니다 — 서버를 새 판으로")})
        }
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// 말로 적은 고치기 → {ok, sources, note, edits:[{path,new,sha,old,text,why}], warnings, usage} · {ok:false, err}
/// 서버는 작업으로 돌리고(터널 100초 제한) 여기서 2초마다 묻는다(최대 6분).
pub async fn ai_edit(request: &str, focus: &str) -> Value {
    let body = json!({"request": request, "path": focus, "who": who()});
    let id = match server::post_raw("/api/wiki/ai", &body, 30).await {
        Ok((200, v)) if v["ok"] == json!(true) => s(&v["id"]),
        Ok((_, v)) => {
            return json!({"ok": false, "err": v["error"].as_str().unwrap_or("서버가 받지 않았습니다")});
        }
        Err(e) => return json!({"ok": false, "err": e}),
    };
    for _ in 0..180 {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        match server::get_raw(&format!("/api/wiki/ai?id={id}"), 15).await {
            Ok((200, v)) => match v["state"].as_str() {
                Some("done") => return v,
                Some("error") => {
                    return json!({"ok": false, "err": v["error"].as_str().unwrap_or("AI 가 실패했습니다")});
                }
                _ => {}
            },
            Ok((_, v)) => {
                return json!({"ok": false, "err": v["error"].as_str().unwrap_or("작업 상태를 못 읽었습니다")});
            }
            Err(_) => {} // 잠깐 끊김 — 다음 번에 다시
        }
    }
    json!({"ok": false, "err": "AI 가 6분 안에 끝나지 않았습니다 — 다시 해 보세요"})
}

// ── AI 에 넣기 ──

pub fn ai_prompt() -> Value {
    SCHEMA["wiki"]["ai_prompt"].clone()
}

/// 위키 → out_dir 에 00_먼저읽기.md · 분야 md · 지시문.txt · 안내.txt (파이썬 wiki.AI묶음 과 같은 꼴)
pub fn ai_pack(out_dir: &Path) -> Result<Value, String> {
    let d = index(&vault_dir());
    if let Some(e) = d.get("err") {
        return Err(s(e));
    }
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let nodes = d["nodes"].as_array().cloned().unwrap_or_default();
    let by: HashMap<String, Value> = nodes.iter().map(|n| (s(&n["path"]), n.clone())).collect();
    let page = |n: &Value| {
        let mut head = vec![
            format!("\n\n---\n\n# 📄 {}", s(&n["id"])),
            format!(
                "- 위치: {}",
                if s(&n["sub"]).is_empty() {
                    "(맨 위)".into()
                } else {
                    s(&n["sub"])
                }
            ),
        ];
        if !s(&n["summary"]).is_empty() {
            head.push(format!("- 요약: {}", s(&n["summary"])));
        }
        if !s(&n["updated"]).is_empty() {
            head.push(format!("- 고친 날: {}", s(&n["updated"])));
        }
        let al: Vec<String> = n["aliases"]
            .as_array()
            .into_iter()
            .flatten()
            .map(s)
            .collect();
        if !al.is_empty() {
            head.push(format!("- 다른 이름: {}", al.join(", ")));
        }
        format!("{}\n\n{}\n", head.join("\n"), s(&n["body"]).trim())
    };
    let write = |name: &str, desc: &str, ns: &[Value]| -> Result<Value, String> {
        let body: String = ns.iter().map(page).collect();
        let text = format!(
            "# 경상남도 재난업무 위키 — {desc}\n\n> 묶은 날 {today} · {}쪽. 각 쪽은 '# 📄 제목' 으로 시작한다. [[이름]] 은 다른 쪽(같은 묶음 파일들 안)을 가리킨다.\n{body}",
            ns.len()
        );
        std::fs::write(out_dir.join(format!("{name}.md")), &text).map_err(|e| e.to_string())?;
        Ok(json!({"name": format!("{name}.md"), "pages": ns.len(), "chars": text.chars().count()}))
    };
    let w = &SCHEMA["wiki"];
    let mut files = vec![];
    let first: Vec<Value> = w["ai_first"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| by.get(&s(p)).cloned())
        .collect();
    files.push(write(
        "00_먼저읽기",
        "규칙 · 목차 · 사용법 (AI 가 가장 먼저 읽는다)",
        &first,
    )?);
    let mut used: HashSet<String> = first.iter().map(|n| s(&n["path"])).collect();
    used.extend(w["ai_skip"].as_array().into_iter().flatten().map(s));
    let rest: Vec<Value> = nodes
        .iter()
        .filter(|n| {
            let p = s(&n["path"]);
            !used.contains(&p) && p.contains('/') && !p.starts_with("proposals/")
        })
        .cloned()
        .collect();
    for g in w["ai_groups"].as_array().into_iter().flatten() {
        let name = s(&g[0]);
        let kinds: Vec<String> = g[1].as_array().into_iter().flatten().map(s).collect();
        let mut ns: Vec<Value> = rest
            .iter()
            .filter(|n| {
                let p = s(&n["path"]);
                let k = if p.starts_with("대응/") {
                    s(&n["group"])
                } else {
                    p.split('/').next().unwrap_or("").to_string()
                };
                kinds.contains(&k) && !used.contains(&p)
            })
            .cloned()
            .collect();
        ns.sort_by_key(|n| s(&n["path"]));
        if !ns.is_empty() {
            let desc = name
                .split_once('_')
                .map(|x| x.1)
                .unwrap_or(&name)
                .replace('_', " · ");
            files.push(write(&name, &desc, &ns)?);
            used.extend(ns.iter().map(|n| s(&n["path"])));
        }
    }
    let mut left: Vec<Value> = rest
        .into_iter()
        .filter(|n| !used.contains(&s(&n["path"])))
        .collect();
    left.sort_by_key(|n| s(&n["path"]));
    if !left.is_empty() {
        files.push(write("11_그밖", "그 밖", &left)?);
    }
    let crlf = |t: &str| format!("\u{feff}{}", t.replace('\n', "\r\n"));
    std::fs::write(out_dir.join("지시문.txt"), crlf(&s(&ai_prompt())))
        .map_err(|e| e.to_string())?;
    let guide = format!(
        "경상남도 재난업무 위키 — AI 용 묶음 ({today})\n\n1. ChatGPT · Claude 의 '프로젝트'(또는 기관 AI 의 참고 자료 · 지식 폴더)를 하나 만든다.\n2. 이 폴더의 .md 파일을 모두 올린다 — 다 못 올리면 00_먼저읽기 와 필요한 분야만.\n3. 지시문.txt 내용을 프로젝트 지침(instructions)에 붙여 넣는다.\n4. 위키가 바뀌면 런처 위키 › [AI에 넣기] › [묶음 만들기] 로 새로 만들어, 프로젝트의 옛 파일을 지우고 새 파일을 올린다.\n\n주의: 위키에 개인정보 · 비공개 자료를 넣지 말고, 외부 AI 사용은 기관 지침을 따른다. AI 의 답은 원문으로 확인한다.\n"
    );
    std::fs::write(out_dir.join("안내.txt"), crlf(&guide)).map_err(|e| e.to_string())?;
    let pages: i64 = files.iter().map(|f| f["pages"].as_i64().unwrap_or(0)).sum();
    Ok(json!({"dir": out_dir, "files": files, "pages": pages}))
}

#[cfg(test)]
mod tests {
    #[test]
    fn 위키_폴더_git_pull() {
        let d = std::env::temp_dir().join(format!("jaenan_wikipull_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let sh = |c: &str| {
            assert!(
                std::process::Command::new("sh")
                    .arg("-c")
                    .arg(c)
                    .current_dir(&d)
                    .status()
                    .unwrap()
                    .success(),
                "{c}"
            )
        };
        std::fs::create_dir_all(&d).unwrap();
        sh(
            "git init -q -b main up && cd up && git -c user.name=t -c user.email=t@t commit -q --allow-empty -m a && cd .. && git clone -q up copy",
        );
        assert_eq!(git_pull(&d.join("copy")), Ok(false)); // 같으면 그대로
        sh(
            "cd up && echo x > a.md && git add a.md && git -c user.name=t -c user.email=t@t commit -q -m b",
        );
        assert_eq!(git_pull(&d.join("copy")), Ok(true));
        assert!(d.join("copy/a.md").is_file());
        assert_eq!(git_pull(&d.join("up/..")), Ok(false)); // git 사본이 아니면 아무것도
        let _ = std::fs::remove_dir_all(&d);
    }

    use super::*;

    #[test]
    fn tags_like_python() {
        assert_eq!(
            tags_in("#호우 와 a#b 그리고 /#x &#39; ##y #풍수해/기준"),
            vec!["호우", "풍수해/기준"]
        );
        assert!(tags_in("```\n#코드\n```").is_empty());
    }

    #[test]
    fn names() {
        assert!(name_ok("대응/a.md").is_ok());
        for bad in [
            "../x.md", "/x.md", "C:/x.md", "a/./b.md", "a.txt", "a//b.md",
        ] {
            assert!(name_ok(bad).is_err(), "{bad}");
        }
    }

    /// 실제 볼트로 파이썬 색인과 견주기 — `WIKI_VAULT=<폴더> cargo test -p jaenan-app wiki_dump -- --nocapture`
    #[test]
    fn wiki_dump() {
        let Ok(v) = std::env::var("WIKI_VAULT") else {
            return;
        };
        let r = index(Path::new(&v));
        let out = std::env::var("WIKI_DUMP").unwrap_or_else(|_| "/dev/null".into());
        let mut nodes: Vec<Value> = r["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| json!([n["id"], n["group"], n["tags"], n["deg"], n["aliases"]]))
            .collect();
        nodes.sort_by_key(|n| n[0].to_string());
        let mut links: Vec<String> = r["links"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| format!("{}>{}", s(&l["source"]), s(&l["target"])))
            .collect();
        links.sort();
        std::fs::write(
            out,
            serde_json::to_vec(&json!({"nodes": nodes, "links": links})).unwrap(),
        )
        .unwrap();
    }

    /// AI 묶음 — `WIKI_AI_OUT=<폴더> cargo test -p jaenan-app wiki_ai_dump` (볼트는 앱 설정의 위키)
    #[test]
    fn wiki_ai_dump() {
        let Ok(o) = std::env::var("WIKI_AI_OUT") else {
            return;
        };
        let r = ai_pack(Path::new(&o)).unwrap();
        std::fs::write(
            Path::new(&o).join("_r.json"),
            serde_json::to_vec(&r).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn up_links_in_order() {
        for (head, want) in [
            (
                "type: 기준\nup:\n  - \"[[가 홈]]\"\n  - \"[[나 목록]]\"\ntags: [시험]",
                vec!["가 홈", "나 목록"],
            ),
            ("up:\n- '[[가 홈|가]]'", vec!["가 홈"]),
            (
                "up: [\"[[가 홈]]\", \"[[나 목록]]\"]",
                vec!["가 홈", "나 목록"],
            ),
            ("up: \"[[폴더/가 홈#기준]]\"", vec!["폴더/가 홈"]),
            (
                "up:\n\n# 설명\n  - \"[[가]]\"\n  # - \"[[나]]\"",
                vec!["가"],
            ),
            ("up:\n관련:\n  - \"[[가]]\"", vec![]),
            ("출처: \"[[가]]\"\nupdated: 2026-12-26", vec![]),
        ] {
            let up: Vec<String> = rows(head, "up").into_iter().flat_map(links_in).collect();
            assert_eq!(up, want, "{head}");
        }
    }

    #[test]
    fn front_values_lose_their_quotes() {
        for (v, want) in [
            ("산사태 기준", "산사태 기준"),
            (r#""원문(요지: 가) 3쪽""#, "원문(요지: 가) 3쪽"),
            (r#""그는 \"대피\" 라고""#, r#"그는 "대피" 라고"#),
            ("'「가」: ''나'''", "「가」: '나'"),
            (r#"글 "나""#, r#"글 "나""#),
            (r#""가" 와 "나""#, r#""가" 와 "나""#),
            ("\"", "\""),
            ("", ""),
        ] {
            assert_eq!(plain(v), want, "{v}");
        }
    }

    #[test]
    fn index_reads_up() {
        let d = std::env::temp_dir().join(format!("wiki_up_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        home::set_test_root(Some(d.join("앱")));
        let v = d.join("볼트");
        std::fs::create_dir_all(v.join("대응")).unwrap();
        for (name, text) in [
            ("index.md", "---\ntype: 홈\n---\n[[가 홈]]"),
            (
                "대응/가 홈.md",
                "---\naliases:\n  - 가\n  - \"나: 다\"\ntags:\n  - 시험\nup:\n  - \"[[index]]\"\n---\n본문",
            ),
            (
                "대응/기준.md",
                "---\nsummary: \"요지: 기준\"\nup:\n  - \"[[가]]\"\n  - \"[[없는 글]]\"\n  - \"[[가 홈]]\"\n  - \"[[기준]]\"\n  - \"[[index]]\"\n---\n본문",
            ),
        ] {
            std::fs::write(v.join(name), text).unwrap();
        }
        let node = |r: &Value, id: &str| {
            let mut n = r["nodes"].as_array().unwrap().iter();
            n.find(|n| n["id"] == id).unwrap().clone()
        };
        let r = index(&v);
        // 별칭도 글로, 적은 차례대로 — 없는 글 · 되풀이 · 자기 자신은 뺀다
        assert_eq!(node(&r, "기준")["up"], json!(["가 홈", "index"]));
        assert_eq!(node(&r, "가 홈")["up"], json!(["index"]));
        assert_eq!(node(&r, "index")["up"], json!([]));
        assert_eq!(node(&r, "기준")["summary"], "요지: 기준");
        // 옵시디언에서 속성을 고치면 목록이 여러 줄로 저장된다
        assert_eq!(node(&r, "가 홈")["aliases"], json!(["가", "나: 다"]));
        assert_eq!(node(&r, "가 홈")["tags"], json!(["시험"]));
        // 본문 링크 수는 그대로 — 상위 글은 따로 센다
        assert_eq!(r["links"].as_array().unwrap().len(), 1);
        assert_eq!(node(&r, "가 홈")["deg"], 1);

        // 앞 판이 남긴 캐시(상위 글을 모르던 때)는 글이 그대로여도 다시 읽는다
        let mut old: Value = serde_json::from_slice(&std::fs::read(cache_file()).unwrap()).unwrap();
        old.as_object_mut().unwrap().remove("v");
        for e in old["files"].as_object_mut().unwrap().values_mut() {
            e["note"].as_object_mut().unwrap().remove("up");
        }
        std::fs::write(cache_file(), serde_json::to_vec(&old).unwrap()).unwrap();
        let r = index(&v);
        assert_eq!(r["reread"], 3);
        assert_eq!(node(&r, "기준")["up"], json!(["가 홈", "index"]));
        assert_eq!(index(&v)["reread"], 0); // 그다음부터는 바뀐 글만
        home::set_test_root(None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn index_small_vault() {
        let d = std::env::temp_dir().join(format!("wiki_t_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("대응/풍수해/기준")).unwrap();
        std::fs::write(
            d.join("index.md"),
            "---\naliases: [목차]\n---\n[[산사태]] #공통",
        )
        .unwrap();
        std::fs::write(
            d.join("대응/풍수해/기준/산사태.md"),
            "---\nsummary: 산사태 기준\n---\n[[목차|처음]]",
        )
        .unwrap();
        let r = index(&d);
        let nodes = r["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), 2);
        let land = nodes.iter().find(|n| n["id"] == "산사태").unwrap();
        assert_eq!(land["group"], "기준");
        assert_eq!(land["deg"], 2); // 보낸 선 하나 + 받은 선 하나(파이썬과 같은 셈)
        assert_eq!(r["links"].as_array().unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// 고치기 끝까지 — 시험 서버에 붙여서(맥 로컬): JAENAN_HOME · GISANG_KEYS · WIKI_TEST_SRC(서버 원본 폴더) 를 주고
///   cargo test -p jaenan-app wiki_edit_live -- --ignored --nocapture
#[cfg(test)]
mod edit_live {
    use super::*;
    #[test]
    #[ignore]
    fn wiki_edit_live() {
        tauri::async_runtime::block_on(async {
            let src = PathBuf::from(std::env::var("WIKI_TEST_SRC").unwrap());
            let r = read().await;
            assert!(r.get("err").is_none(), "{:?}", r.get("err"));
            assert!(pending().is_empty(), "처음엔 고친 글 없음: {:?}", pending());
            // 1) 화면 편집 저장
            let g = get("index.md");
            let text = format!("{}\n\n<!-- 시험 1 -->\n", s(&g["text"]));
            let v = save("index.md", &s(&g["sha"]), &text).await;
            assert_eq!(v["ok"], json!(true), "{v}");
            assert!(
                std::fs::read_to_string(src.join("index.md"))
                    .unwrap()
                    .contains("시험 1")
            );
            assert!(pending().is_empty());
            // 2) 옛 지문으로 저장 → 충돌
            let v = save("index.md", &s(&g["sha"]), "# 다른 글").await;
            assert_eq!(v["conflict"], json!(true), "{v}");
            // 3) 옵시디언에서 고친 셈 — 사본 파일을 바로 고치면 올라간다
            let p = copy_vault().join("log.md");
            std::fs::write(
                &p,
                format!(
                    "{}\n<!-- 옵시디언 -->\n",
                    std::fs::read_to_string(&p).unwrap()
                ),
            )
            .unwrap();
            assert_eq!(pending(), vec!["log.md".to_string()]);
            let r = push().await;
            assert_eq!(r["pushed"], json!(["log.md"]), "{r}");
            assert!(
                std::fs::read_to_string(src.join("log.md"))
                    .unwrap()
                    .contains("옵시디언")
            );
            // 4) 새 글
            std::fs::write(
                copy_vault().join("공통").join("시험 새 글.md"),
                "# 시험 새 글\n[[index]]\n",
            )
            .unwrap();
            let r = push().await;
            assert_eq!(r["pushed"], json!(["공통/시험 새 글.md"]), "{r}");
            // 5) 양쪽이 고침 → 충돌 폴더
            std::fs::write(src.join("log.md"), "# 서버에서 고침\n").unwrap();
            std::fs::write(&p, "# 이 PC 에서 고침\n").unwrap();
            let r = push().await;
            assert_eq!(r["conflicts"].as_array().unwrap().len(), 1, "{r}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), "# 서버에서 고침\n");
            assert!(PathBuf::from(s(&r["conflicts"][0]["mine"])).is_file());
            // 6) 새 판 받기 — 고친 글 없을 때 사본이 원본과 같아진다, .obsidian 은 남는다
            std::fs::create_dir_all(copy_vault().join(".obsidian")).unwrap();
            std::fs::write(copy_vault().join(".obsidian").join("app.json"), "{}").unwrap();
            let u = update().await.unwrap();
            println!("update: same={} ", u["same"]);
            assert!(copy_vault().join(".obsidian").join("app.json").is_file());
            assert!(pending().is_empty(), "{:?}", pending());
            // 7) 옵시디언 주소
            println!("obsidian: {:?}", obsidian_uri("공통/시험 새 글.md"));
        });
    }
}
