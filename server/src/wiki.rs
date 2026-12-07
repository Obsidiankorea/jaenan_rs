//! 위키 — 파이썬 `server/wiki_store.py` · `wiki_admin.py` 그대로.
//!
//! - 판: `WIKI_STORE`(기본 `<설정>/wiki`)에 `wiki_<YYYYMMDDHHMMSS>.zip` + `current.json` {ver, at, sha, files, bytes, unpacked, by}, 최근 5판
//! - 올리기: `POST /api/wiki`(올리기 열쇠 `WIKI_UPLOAD_TOKEN`/`_FILE`) — .md 만 · 상대 경로만 · UTF-8 · 크기 제한, 틀리면 통째로 거절
//! - 자동: `WIKI_SOURCE`(기본 `/wiki_src`) 볼트가 있으면 10분마다 묶어 바뀌었으면 새 판
//! - 글 고치기: 원본에 쓰지 않고 `<설정>/wiki_requests/<시각>_<지문8>.json` 으로 쌓는다(base 가 다르면 충돌 409)
//! - 관리자: `wiki_admins.json`(scrypt) · 서명 열쇠(`wiki_admin_secret`, 30일)

use crate::crypto;
use base64::Engine;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

pub const MAX_ZIP: usize = 30 * 1024 * 1024;
const MAX_FILES: usize = 3000;
const MAX_NOTE: u64 = 3 * 1024 * 1024;
const MAX_SUM: u64 = 80 * 1024 * 1024;
const KEEP: usize = 5;
const SKIP_DIRS: [&str; 9] = [
    ".git",
    ".obsidian",
    ".trash",
    "_install",
    "raw",
    "tools",
    "data",
    "__pycache__",
    "node_modules",
];

pub struct Wiki {
    pub dir: PathBuf,
    pub source: PathBuf,
    upload_file: PathBuf,
    lock: Mutex<()>,
    note_lock: Mutex<()>,
    admin_lock: Mutex<HashMap<String, Vec<f64>>>,
}

#[derive(Debug)]
pub enum NoteError {
    Bad(String),
    /// 그 사이 바뀌었다 — (지금 글, 지금 지문)
    Conflict(String, String),
}

fn env(k: &str) -> Option<String> {
    std::env::var(k)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn now_s() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// zip 안 이름 — 상대 경로 · .md 만
pub fn check_name(name: &str) -> Result<String, String> {
    let n = name.replace('\\', "/");
    let drive = n.as_bytes().get(1) == Some(&b':') && n.as_bytes()[0].is_ascii_alphabetic();
    if n.is_empty()
        || n.starts_with('/')
        || drive
        || n.contains('\0')
        || n.split('/').any(|p| p.is_empty() || p == "." || p == "..")
        || !n.to_lowercase().ends_with(".md")
    {
        return Err(format!(
            "받을 수 없는 이름: {}",
            name.chars().take(80).collect::<String>()
        ));
    }
    Ok(n)
}

/// zip 바이트 → (지문, 글 수, 풀린 합)
pub fn inspect(body: &[u8]) -> Result<(String, usize, u64), String> {
    if body.is_empty() || body.len() > MAX_ZIP {
        return Err("묶음이 없거나 너무 큽니다(30MB 까지)".into());
    }
    let mut es: Vec<crate::zipfile::Entry> = crate::zipfile::entries(body)?
        .into_iter()
        .filter(|e| !e.is_dir())
        .collect();
    if es.is_empty() {
        return Err("빈 묶음입니다".into());
    }
    if es.len() > MAX_FILES {
        return Err(format!("글이 너무 많습니다({}개)", es.len()));
    }
    es.sort_by(|a, b| a.name.cmp(&b.name));
    let mut h: Vec<u8> = vec![];
    let mut sum = 0u64;
    let mut seen = std::collections::HashSet::new();
    for e in &es {
        let n = check_name(&e.name)?;
        let short: String = n.chars().take(80).collect();
        if !seen.insert(n.to_lowercase()) {
            return Err(format!("같은 이름이 둘: {short}"));
        }
        if e.size > MAX_NOTE {
            return Err(format!("글이 너무 큽니다: {short}"));
        }
        sum += e.size;
        if sum > MAX_SUM {
            return Err("풀었을 때 너무 큽니다".into());
        }
        let data = crate::zipfile::read(body, e)?;
        std::str::from_utf8(&data).map_err(|_| format!("UTF-8 이 아닙니다: {short}"))?;
        h.extend(n.as_bytes());
        h.push(0);
        h.extend(&data);
        h.push(0);
    }
    Ok((crypto::sha256_hex(&h), es.len(), sum))
}

impl Wiki {
    pub fn new(conf: &crate::conf::Conf) -> Self {
        Wiki {
            dir: env("WIKI_STORE")
                .map(PathBuf::from)
                .unwrap_or_else(|| conf.config.join("wiki")),
            source: env("WIKI_SOURCE")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/wiki_src")),
            upload_file: env("WIKI_UPLOAD_TOKEN_FILE")
                .map(PathBuf::from)
                .unwrap_or_else(|| conf.config.join("wiki_upload_token.txt")),
            lock: Mutex::new(()),
            note_lock: Mutex::new(()),
            admin_lock: Mutex::default(),
        }
    }

    fn config_dir(&self) -> PathBuf {
        self.dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("/config"))
    }

    pub fn upload_key(&self) -> String {
        env("WIKI_UPLOAD_TOKEN").unwrap_or_else(|| {
            std::fs::read_to_string(&self.upload_file)
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        })
    }

    pub fn zip_path(&self, ver: &str) -> Option<PathBuf> {
        (ver.len() == 14 && ver.bytes().all(|b| b.is_ascii_digit()))
            .then(|| self.dir.join(format!("wiki_{ver}.zip")))
    }

    /// 지금 판(없으면 None)
    pub fn current(&self) -> Option<Map<String, Value>> {
        let d: Value =
            serde_json::from_slice(&std::fs::read(self.dir.join("current.json")).ok()?).ok()?;
        let o = d.as_object()?.clone();
        self.zip_path(o.get("ver")?.as_str()?)
            .filter(|p| p.is_file())
            .map(|_| o)
    }

    /// 검사하고 새 판으로 → 판 정보(같은 내용이면 same)
    pub fn upload(&self, body: &[u8], from: &str) -> Result<Value, String> {
        let (sha, n, sum) = inspect(body)?;
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut cur) = self.current()
            && cur.get("sha").and_then(Value::as_str) == Some(sha.as_str())
        {
            cur.insert("same".into(), true.into());
            return Ok(Value::Object(cur));
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let mut ver = chrono::Local::now().format("%Y%m%d%H%M%S").to_string();
        while self.zip_path(&ver).is_some_and(|p| p.exists()) {
            std::thread::sleep(Duration::from_millis(1000)); // 1초 안에 두 번
            ver = chrono::Local::now().format("%Y%m%d%H%M%S").to_string();
        }
        let p = self.zip_path(&ver).ok_or("판 이름 오류")?;
        let tmp = p.with_extension("zip.tmp");
        std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
        let d = json!({"ver": ver, "at": chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(), "sha": sha, "files": n, "bytes": body.len(), "unpacked": sum, "by": from.chars().take(80).collect::<String>()});
        let cj = self.dir.join("current.json");
        std::fs::write(cj.with_extension("json.tmp"), d.to_string()).map_err(|e| e.to_string())?;
        std::fs::rename(cj.with_extension("json.tmp"), &cj).map_err(|e| e.to_string())?;
        let mut old: Vec<String> = std::fs::read_dir(&self.dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| n.starts_with("wiki_") && n.ends_with(".zip") && n.len() == 23)
                    .collect()
            })
            .unwrap_or_default();
        old.sort();
        let cut = old.len().saturating_sub(KEEP);
        for x in &old[..cut] {
            let _ = std::fs::remove_file(self.dir.join(x));
        }
        let mut d = d;
        d["same"] = false.into();
        Ok(d)
    }

    /// 볼트 → zip(.md 만, 빼는 폴더 · 숨김 폴더 빼고)
    pub fn pack(root: &Path) -> (Vec<u8>, usize) {
        let mut files: Vec<(String, Vec<u8>)> = vec![];
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let p = e.path();
                if p.is_dir() {
                    if !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                        stack.push(p);
                    }
                    continue;
                }
                if !name.to_lowercase().ends_with(".md") {
                    continue;
                }
                let Ok(rel) = p.strip_prefix(root) else {
                    continue;
                };
                let rel = rel.to_string_lossy().replace('\\', "/");
                let Ok(rel) = check_name(&rel) else { continue };
                let Ok(data) = std::fs::read(&p) else {
                    continue;
                };
                if std::str::from_utf8(&data).is_err() || data.len() as u64 > MAX_NOTE {
                    continue;
                }
                files.push((rel, data));
            }
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let n = files.len();
        (crate::zipfile::write(&files), n)
    }

    /// 원본 볼트가 있으면 묶어 올린다(없으면 None)
    pub fn auto_once(&self) -> Option<Result<Value, String>> {
        if !self.source.is_dir() {
            return None;
        }
        let (body, n) = Self::pack(&self.source);
        if n == 0 {
            return None;
        }
        Some(self.upload(&body, "자동(NAS 원본)"))
    }

    /// 상대 경로 → 볼트 안 실제 경로
    fn note_path(&self, rel: &str) -> Result<(String, PathBuf), String> {
        let rel = check_name(rel)?;
        if rel.split('/').any(|p| p.starts_with('.')) {
            return Err("숨김 폴더의 글은 고칠 수 없습니다".into());
        }
        let root = std::fs::canonicalize(&self.source)
            .map_err(|_| "서버에 원본 위키가 연결돼 있지 않습니다".to_string())?;
        if !root.is_dir() {
            return Err("서버에 원본 위키가 연결돼 있지 않습니다".into());
        }
        let p = rel.split('/').fold(root.clone(), |a, b| a.join(b));
        // 이미 있으면 링크를 따라가 본다(볼트 밖으로 새지 않게)
        let real = std::fs::canonicalize(&p).unwrap_or_else(|_| {
            p.parent()
                .and_then(|d| std::fs::canonicalize(d).ok())
                .map(|d| d.join(p.file_name().unwrap_or_default()))
                .unwrap_or(p.clone())
        });
        if !real.starts_with(&root) || real == root {
            return Err("볼트 밖입니다".into());
        }
        Ok((rel, real))
    }

    pub fn read_note(&self, rel: &str) -> Result<Value, String> {
        let (rel, p) = self.note_path(rel)?;
        Ok(match std::fs::read(&p) {
            Ok(b) => {
                json!({"path": rel, "text": String::from_utf8_lossy(&b), "sha": crypto::sha256_hex(&b), "exists": true})
            }
            Err(_) => json!({"path": rel, "text": "", "sha": "", "exists": false}),
        })
    }

    pub fn requests_dir(&self) -> PathBuf {
        self.config_dir().join("wiki_requests")
    }

    /// 고치기 요청 쌓기 → {path, sha, same, queued, auto?, ver}
    pub fn write_note(&self, got: &Value, from: &str) -> Result<Value, NoteError> {
        let bad = NoteError::Bad;
        let Some(o) = got.as_object() else {
            return Err(bad("본문은 JSON 객체여야 합니다".into()));
        };
        let s = |k: &str| o.get(k).map(crate::jobs::as_text).unwrap_or_default();
        let (rel, p) = self.note_path(&s("path")).map_err(bad)?;
        let base = s("base");
        let text = o
            .get("text")
            .map(|v| {
                v.as_str()
                    .map(String::from)
                    .unwrap_or_else(|| crate::jobs::as_text(v))
            })
            .unwrap_or_default()
            .replace("\r\n", "\n");
        let who: String = s("who").chars().take(20).collect();
        let admin_tok = s("admin");
        let admin = if admin_tok.is_empty() {
            String::new()
        } else {
            self.who(&admin_tok)
        };
        if !admin_tok.is_empty() && admin.is_empty() {
            return Err(bad(
                "관리자 로그인이 끝났습니다 — 다시 로그인해 주세요".into()
            ));
        }
        let data = text.as_bytes();
        if data.len() as u64 > MAX_NOTE {
            return Err(bad("글이 너무 큽니다(3MB 까지)".into()));
        }
        if text.trim().is_empty() {
            return Err(bad("빈 글은 저장하지 않습니다(지우기는 서버에서)".into()));
        }
        let ver = self
            .current()
            .and_then(|c| c.get("ver").and_then(Value::as_str).map(String::from))
            .unwrap_or_default();
        let _g = self.note_lock.lock().unwrap_or_else(|e| e.into_inner());
        let old = std::fs::read(&p).ok();
        let now_sha = old
            .as_ref()
            .map(|b| crypto::sha256_hex(b))
            .unwrap_or_default();
        let new_sha = crypto::sha256_hex(data);
        if new_sha == now_sha {
            return Ok(json!({"path": rel, "sha": now_sha, "same": true, "ver": ver}));
        }
        if now_sha != base {
            return Err(NoteError::Conflict(
                old.map(|b| String::from_utf8_lossy(&b).to_string())
                    .unwrap_or_default(),
                now_sha,
            ));
        }
        let d = self.requests_dir();
        std::fs::create_dir_all(&d).map_err(|e| bad(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)); // claude-dev 가 읽기만
        }
        let tail = format!("_{}.json", &new_sha[..8]);
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().ends_with(&tail)
                && let Ok(b) = std::fs::read(e.path())
                && serde_json::from_slice::<Value>(&b)
                    .ok()
                    .is_some_and(|v| v["path"] == rel.as_str())
            {
                return Ok(
                    json!({"path": rel, "sha": new_sha, "same": false, "queued": true, "ver": ver}),
                ); // 같은 글 · 같은 내용은 한 번만
            }
        }
        let now = chrono::Local::now();
        let name = format!("{}{tail}", now.format("%Y%m%d%H%M%S"));
        let tmp = d.join(format!(".{name}.tmp"));
        let rec = json!({"at": now.format("%Y-%m-%d %H:%M:%S").to_string(), "path": rel, "base": base, "sha": new_sha, "new": old.is_none(),
                         "who": if admin.is_empty() { who.clone() } else { format!("관리자 {admin}") }, "from": from.chars().take(40).collect::<String>(), "auto": !admin.is_empty(), "text": text});
        std::fs::write(&tmp, serde_json::to_vec_pretty(&rec).unwrap_or_default())
            .map_err(|e| bad(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644));
        }
        std::fs::rename(&tmp, d.join(&name)).map_err(|e| bad(e.to_string()))?;
        if !admin.is_empty() {
            return Ok(
                json!({"path": rel, "sha": new_sha, "same": false, "queued": true, "auto": true, "ver": ver}),
            );
        }
        tracing::info!(
            "[위키] 고치기 요청 — {rel} ({})",
            if who.is_empty() { from } else { &who }
        ); // 파이썬 판의 텔레그램 알림(telegram_notify)은 원본이 없어 꺼져 있었다
        Ok(json!({"path": rel, "sha": new_sha, "same": false, "queued": true, "ver": ver}))
    }

    // ── 관리자 ──────────────────────────────────────────────────────

    fn accounts_file(&self) -> PathBuf {
        self.config_dir().join("wiki_admins.json")
    }

    fn write_private(p: &Path, body: &[u8]) -> Result<(), String> {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let tmp = p.with_extension("tmp");
        std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, p).map_err(|e| e.to_string())
    }

    fn accounts(&self) -> Result<Map<String, Value>, String> {
        let p = self.accounts_file();
        if !p.exists() {
            let init = env("WIKI_ADMIN_INIT").unwrap_or_else(|| "a1234567!".into());
            let d = json!({"admin": {"pw": hash(&init, None), "must_change": true}});
            Self::write_private(&p, &serde_json::to_vec_pretty(&d).unwrap_or_default())?;
        }
        let b = std::fs::read(&p).map_err(|e| e.to_string())?;
        serde_json::from_slice::<Value>(&b)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .ok_or_else(|| "계정 파일 형식".to_string())
    }

    fn secret(&self) -> Result<Vec<u8>, String> {
        let p = self.config_dir().join("wiki_admin_secret");
        if !p.exists() {
            let mut r = [0u8; 32];
            getrandom::getrandom(&mut r).map_err(|e| e.to_string())?;
            Self::write_private(
                &p,
                r.iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
                    .as_bytes(),
            )?;
        }
        Ok(std::fs::read_to_string(&p)
            .map_err(|e| e.to_string())?
            .trim()
            .as_bytes()
            .to_vec())
    }

    fn sign(&self, login: &str, exp: i64, pw: &str) -> Result<String, String> {
        let tail: String = pw
            .chars()
            .rev()
            .take(16)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let h = crypto::hmac_sha256(&self.secret()?, format!("{login}|{exp}|{tail}").as_bytes());
        Ok(h.iter().map(|b| format!("{b:02x}")).collect())
    }

    fn key(&self, login: &str, pw: &str) -> Result<String, String> {
        let exp = chrono::Utc::now().timestamp() + 30 * 86400;
        Ok(base64::engine::general_purpose::URL_SAFE
            .encode(format!("{login}|{exp}|{}", self.sign(login, exp, pw)?)))
    }

    /// 로그인 → {login, must_change, token?}. Err(true, 글) = 너무 많이 틀림(429)
    pub fn login(&self, login: &str, pw: &str) -> Result<Value, (bool, String)> {
        let login = login.trim().to_string();
        let now = now_s();
        let a = {
            let mut fails = self.admin_lock.lock().unwrap_or_else(|e| e.into_inner());
            let f: Vec<f64> = fails
                .get(&login)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|t| now - t < 900.0)
                .collect();
            if f.len() >= 10 {
                return Err((true, "잘못 넣은 횟수가 많습니다 — 15분 뒤에 다시".into()));
            }
            fails.insert(login.clone(), f);
            let a = self
                .accounts()
                .map_err(|e| (false, e))?
                .get(&login)
                .cloned();
            match a {
                Some(a) if verify(pw, a["pw"].as_str().unwrap_or("")) => {
                    fails.remove(&login);
                    a
                }
                _ => {
                    fails.entry(login.clone()).or_default().push(now);
                    return Err((false, "아이디 또는 비밀번호가 맞지 않습니다".into()));
                }
            }
        };
        if a["must_change"] == true {
            return Ok(json!({"login": login, "must_change": true}));
        }
        let tok = self
            .key(&login, a["pw"].as_str().unwrap_or(""))
            .map_err(|e| (false, e))?;
        Ok(json!({"login": login, "must_change": false, "token": tok}))
    }

    pub fn change_password(&self, login: &str, old: &str, new: &str) -> Result<Value, String> {
        let login = login.trim().to_string();
        if new.chars().count() < 8 {
            return Err("새 비밀번호는 8자 이상".into());
        }
        if new == old {
            return Err("지금과 다른 비밀번호로".into());
        }
        let mut fails = self.admin_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut d = self.accounts()?;
        let ok = d
            .get(&login)
            .is_some_and(|a| verify(old, a["pw"].as_str().unwrap_or("")));
        if !ok {
            fails.entry(login.clone()).or_default().push(now_s());
            return Err("지금 비밀번호가 맞지 않습니다".into());
        }
        let pw = hash(new, None);
        d.insert(login.clone(), json!({"pw": pw, "must_change": false}));
        Self::write_private(
            &self.accounts_file(),
            &serde_json::to_vec_pretty(&Value::Object(d)).unwrap_or_default(),
        )?;
        Ok(json!({"login": login, "must_change": false, "token": self.key(&login, &pw)?}))
    }

    /// 관리자 열쇠 → 아이디(틀리거나 만료 · 비밀번호 바뀜이면 '')
    pub fn who(&self, token: &str) -> String {
        let Ok(b) = base64::engine::general_purpose::URL_SAFE.decode(token.trim()) else {
            return String::new();
        };
        let Ok(s) = String::from_utf8(b) else {
            return String::new();
        };
        let p: Vec<&str> = s.split('|').collect();
        let [login, exp, sig] = p[..] else {
            return String::new();
        };
        let Ok(exp) = exp.parse::<i64>() else {
            return String::new();
        };
        let Ok(acc) = self.accounts() else {
            return String::new();
        };
        let Some(a) = acc.get(login) else {
            return String::new();
        };
        let ok = a["must_change"] != true
            && exp > chrono::Utc::now().timestamp()
            && self
                .sign(login, exp, a["pw"].as_str().unwrap_or(""))
                .is_ok_and(|want| crypto::same(want.as_bytes(), sig.as_bytes()));
        if ok { login.to_string() } else { String::new() }
    }
}

/// 'scrypt$<salt b64>$<hash b64>'
pub fn hash(pw: &str, salt: Option<&[u8]>) -> String {
    let mut s = [0u8; 16];
    match salt {
        Some(x) => s[..x.len().min(16)].copy_from_slice(&x[..x.len().min(16)]),
        None => {
            let _ = getrandom::getrandom(&mut s);
        }
    }
    let salt = salt.unwrap_or(&s);
    let h = crypto::scrypt(pw.as_bytes(), salt, 1 << 14, 8, 1, 32);
    let e = &base64::engine::general_purpose::STANDARD;
    format!("scrypt${}${}", e.encode(salt), e.encode(h))
}

pub fn verify(pw: &str, stored: &str) -> bool {
    let p: Vec<&str> = stored.split('$').collect();
    let [_, s, h] = p[..] else { return false };
    let e = &base64::engine::general_purpose::STANDARD;
    let (Ok(s), Ok(h)) = (e.decode(s), e.decode(h)) else {
        return false;
    };
    crypto::same(&crypto::scrypt(pw.as_bytes(), &s, 1 << 14, 8, 1, 32), &h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wiki(tag: &str) -> (Wiki, PathBuf) {
        let d = std::env::temp_dir().join(format!("gnrs-wiki-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("src/글")).unwrap();
        let w = Wiki {
            dir: d.join("cfg/wiki"),
            source: d.join("src"),
            upload_file: d.join("cfg/up.txt"),
            lock: Mutex::new(()),
            note_lock: Mutex::new(()),
            admin_lock: Mutex::default(),
        };
        (w, d)
    }

    #[test]
    fn names() {
        assert!(check_name("a/b.md").is_ok());
        for n in ["/a.md", "C:/a.md", "a/../b.md", "a.txt", "a//b.md", ""] {
            assert!(check_name(n).is_err(), "{n}");
        }
    }

    #[test]
    fn upload_pack_and_notes() {
        let (w, d) = wiki("up");
        std::fs::write(d.join("src/글/하나.md"), "# 하나").unwrap();
        std::fs::create_dir_all(d.join("src/.obsidian")).unwrap();
        std::fs::write(d.join("src/.obsidian/x.md"), "숨김").unwrap();
        let r = w.auto_once().unwrap().unwrap();
        assert_eq!(
            (r["files"].as_u64(), r["same"].as_bool()),
            (Some(1), Some(false))
        );
        assert_eq!(w.auto_once().unwrap().unwrap()["same"], true);
        assert!(w.current().is_some());
        assert!(inspect(&crate::zipfile::write(&[("../x.md".into(), b"x".to_vec())])).is_err());
        // 글 읽기 · 고치기 요청
        let n = w.read_note("글/하나.md").unwrap();
        let sha = n["sha"].as_str().unwrap().to_string();
        assert!(matches!(
            w.write_note(
                &json!({"path": "글/하나.md", "base": "틀림", "text": "# 둘"}),
                "pc"
            ),
            Err(NoteError::Conflict(..))
        ));
        let q = w
            .write_note(
                &json!({"path": "글/하나.md", "base": sha, "text": "# 둘"}),
                "pc",
            )
            .unwrap();
        assert_eq!(q["queued"], true);
        assert_eq!(std::fs::read_dir(w.requests_dir()).unwrap().count(), 1);
        assert!(w.read_note("../밖.md").is_err());
        assert!(w.read_note(".obsidian/x.md").is_err());
    }

    #[test]
    fn admin_flow() {
        let (w, _d) = wiki("adm");
        let r = w.login("admin", "a1234567!").unwrap();
        assert_eq!(r["must_change"], true);
        assert!(w.login("admin", "틀림").is_err());
        let r = w
            .change_password("admin", "a1234567!", "새비밀번호123")
            .unwrap();
        let tok = r["token"].as_str().unwrap().to_string();
        assert_eq!(w.who(&tok), "admin");
        assert_eq!(w.who("엉터리"), "");
        let r = w.login("admin", "새비밀번호123").unwrap();
        assert!(r["token"].is_string());
    }
}
