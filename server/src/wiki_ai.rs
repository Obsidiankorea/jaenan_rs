//! 위키 [AI 편집] — 파이썬 `server/wiki_ai.py` 그대로. 말로 적은 고치기 → 위키에서 관련 글을 찾아(점수) 근거로 → 고친 안.
//!
//! - ⚠️ 아무것도 쓰지 않는다. 고친 안만 돌려주고, 저장은 앱이 `/api/wiki/note` 로 글마다 한다
//! - 긴 부름이라 작업으로 돌리고(id) 앱이 상태를 묻는다. 한 번에 둘까지, 달리는 작업 넷까지
//! - AI: `ANTHROPIC_API_KEY`(환경변수 · api_keys.txt) → Messages API(`WIKI_AI_MODEL`, 기본 claude-opus-5-5), SSE 로 받는다.
//!   거절(refusal)이면 같은 요청을 서버 쪽 대체 모델로(`fallbacks: "default"`, beta `server-side-fallback-2026-07-01`).
//!   열쇠가 없고 `WIKI_AI_CMD`(예: `claude -p`)가 있으면 그 명령에 표준입력으로(개발 · 시험용)
//! - 기록: `<설정>/wiki_ai.jsonl`

use crate::App;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MODEL: &str = "claude-opus-5-5";
const MAX_EDITS: usize = 4;
const N_SOURCES: usize = 5;
const SRC_CHARS: usize = 9000;
const SRC_SUM: usize = 45000;
const REQ_CHARS: usize = 4000;
const NOT_SOURCE: [&str; 5] = [
    "log",
    "AGENTS",
    "CLAUDE",
    "위키 운영 규칙",
    "LLM 위키 사용법",
];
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

const SYSTEM: &str = "너는 경상남도 재난 위키(옵시디언 볼트)의 편집자다. 사용자가 위키를 어떻게 고치고 싶은지 말로 적으면, 아래 '근거 글'을 읽고 고친 글을 쓴다.

규칙
- 근거 글과 사용자의 말에 있는 것만 쓴다. 출처 없는 숫자 · 기준 · 법령 조문을 지어내지 않는다. 모르면 고치지 말고 <note> 에 무엇이 필요한지 적는다.
- 고칠 필요가 없는 곳은 글자 하나도 바꾸지 않는다(문장 다듬기 · 표 정리 · 순서 바꾸기 금지). 사용자가 부탁한 곳만 고친다.
- 머리말(frontmatter)과 옵시디언 문법을 지킨다: [[글 이름]] 링크는 '위키 글 목록'에 있는 이름(또는 별칭)만. 표 · 콜아웃(> [!warning]) · 제목 단계 그대로. 머리말 updated 는 오늘 날짜.
- 실명 · 개인 연락처는 넣지 않는다.
- 같은 사실이 다른 글에도 있으면(요약 · 표 · 목차) 그 글도 맞춰 고친다. 단 한 번에 {최대}개 글까지.
- 사용자의 말이 위키에 넣기 맞지 않거나 근거와 어긋나면 고치지 말고 <note> 에 이유를 적는다.

출력 형식(이 형식 밖의 말은 쓰지 않는다)
<note>무엇을 어떻게 고쳤는지 · 확인이 필요한 점 (한국어, 짧게)</note>
<edit path=\"폴더/글.md\"><why>이 글을 고친 이유 한 줄</why><text>고친 글 전체(머리말 포함)</text></edit>
(고칠 글마다 <edit> 하나. 새 글이 꼭 필요하면 새 경로로. 고칠 것이 없으면 <edit> 없이 <note> 만.)";

#[derive(Clone, Debug)]
pub struct Note {
    pub path: String,
    pub id: String,
    pub aliases: Vec<String>,
    pub summary: String,
    pub tags: Vec<String>,
    pub body: String,
    pub text: String,
}

/// 머리말 '---\n…\n---' → ({키: 값}, 본문)
pub fn front(txt: &str) -> (HashMap<String, String>, String) {
    let mut fm = HashMap::new();
    if let Some(rest) = txt.strip_prefix("---\n")
        && let Some(end) = rest.find("\n---")
    {
        for l in rest[..end].lines() {
            let (k, v) = l.split_once(':').unwrap_or((l, ""));
            fm.insert(k.trim().to_string(), v.trim().to_string());
        }
        let after = &rest[end + 4..];
        return (fm, after.strip_prefix('\n').unwrap_or(after).to_string());
    }
    (fm, txt.to_string())
}

fn list(v: Option<&String>) -> Vec<String> {
    v.map(|s| {
        s.trim()
            .trim_matches(|c| c == '[' || c == ']')
            .split(',')
            .map(|a| a.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
            .filter(|a| !a.is_empty())
            .collect()
    })
    .unwrap_or_default()
}

/// 볼트 → 글들(.md · 빼는 폴더 · 숨김 빼고)
pub fn index(root: &Path) -> Vec<Note> {
    let mut out = vec![];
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
            let Some(id) = name
                .strip_suffix(".md")
                .or_else(|| name.strip_suffix(".MD"))
            else {
                continue;
            };
            let Ok(b) = std::fs::read(&p) else { continue };
            let Ok(t) = String::from_utf8(b) else {
                continue;
            };
            let text = t.replace("\r\n", "\n");
            let (fm, body) = front(&text);
            let rel = p
                .strip_prefix(root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            out.push(Note {
                path: rel,
                id: id.to_string(),
                aliases: list(fm.get("aliases")),
                summary: fm.get("summary").cloned().unwrap_or_default(),
                tags: list(fm.get("tags")),
                body,
                text,
            });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn variants(tok: &str) -> Vec<(String, f64)> {
    let cs: Vec<char> = tok.chars().collect();
    let mut v = vec![(tok.to_string(), 1.0)];
    for cut in [1usize, 2] {
        if cs.len() >= cut + 2 {
            v.push((
                cs[..cs.len() - cut].iter().collect(),
                0.8 - 0.1 * cut as f64,
            ));
        }
    }
    v
}

fn tokens(s: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        if cur.chars().count() >= 2 && !out.contains(cur) {
            out.push(cur.clone());
        }
        cur.clear();
    };
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || ('가'..='힣').contains(&c) {
            cur.push(c);
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out.truncate(30);
    out
}

/// 요청 → 관련 글 [(점수, 글)] — 중심(보던 글)은 늘 맨 앞
pub fn search<'a>(notes: &'a [Note], said: &str, center: &str) -> Vec<(f64, &'a Note)> {
    let toks = tokens(said);
    let mut scored: Vec<(f64, &Note)> = vec![];
    for g in notes {
        if NOT_SOURCE.contains(&g.id.as_str()) || g.id.starts_with("index") {
            continue;
        }
        let name = std::iter::once(g.id.clone())
            .chain(g.aliases.iter().cloned())
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let summ = [g.summary.clone(), g.tags.join(" "), g.path.clone()]
            .join(" ")
            .to_lowercase();
        let body = g.body.to_lowercase();
        let (nb, sb) = (name.replace(' ', ""), summ.replace(' ', ""));
        let mut s = 0.0;
        for t in &toks {
            let mut best: f64 = 0.0;
            for (v, w) in variants(&t.to_lowercase()) {
                if name.contains(&v) || nb.contains(&v) {
                    best = best.max(6.0 * w);
                } else if summ.contains(&v) || sb.contains(&v) {
                    best = best.max(3.0 * w);
                } else {
                    let n = body.matches(v.as_str()).count();
                    if n > 0 {
                        best = best.max(n.min(6) as f64 * 0.6 * w);
                    }
                }
            }
            s += best;
        }
        if s > 0.0 {
            scored.push((s, g));
        }
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut picked: Vec<(f64, &Note)> = vec![];
    if !center.is_empty()
        && let Some(c) = notes.iter().find(|g| g.path == center)
    {
        picked.push((999.0, c));
    }
    for (s, g) in scored {
        if picked.len() >= N_SOURCES {
            break;
        }
        if picked.iter().all(|x| !std::ptr::eq(x.1, g)) {
            picked.push((s, g));
        }
    }
    picked
}

pub fn prompt(said: &str, sources: &[(f64, &Note)], notes: &[Note], rules: &str) -> String {
    let titles: Vec<String> = notes
        .iter()
        .map(|g| {
            format!(
                "- {}{}",
                g.path,
                if g.aliases.is_empty() {
                    String::new()
                } else {
                    format!(
                        "  (별칭: {})",
                        g.aliases
                            .iter()
                            .take(4)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            )
        })
        .collect();
    let mut used = 0;
    let mut docs = vec![];
    for (_, g) in sources {
        let chars: Vec<char> = g.text.chars().collect();
        let (t, cut) = if chars.len() > SRC_CHARS {
            (
                chars[..SRC_CHARS].iter().collect::<String>(),
                "\n(…길어서 여기까지만 보여 줌 — 이 글은 고치지 말 것)",
            )
        } else {
            (g.text.clone(), "")
        };
        let n = t.chars().count();
        if used + n > SRC_SUM {
            break;
        }
        used += n;
        docs.push(format!("<doc path=\"{}\">\n{t}{cut}\n</doc>", g.path));
    }
    format!(
        "오늘 날짜: {}\n\n=== 위키 규칙 ===\n{rules}\n\n=== 위키 글 목록(경로) ===\n{}\n\n=== 근거 글 ===\n{}\n\n=== 사용자 요청 ===\n{said}\n",
        chrono::Local::now().format("%Y-%m-%d"),
        titles.join("\n"),
        docs.join("\n")
    )
}

fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let i = s.find(open)? + open.len();
    let j = s[i..].find(close)? + i;
    Some(&s[i..j])
}

/// [[링크]] 이름들
fn links(t: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = t;
    while let Some(i) = rest.find("[[") {
        let r = &rest[i + 2..];
        let Some(j) = r.find("]]") else { break };
        let inner = &r[..j];
        let name = inner.split(['|', '#', '^']).next().unwrap_or("").trim();
        if !name.is_empty() && !inner.contains('[') {
            out.push(name.to_string());
        }
        rest = &r[j + 2..];
    }
    out
}

fn drop_updated(t: &str) -> String {
    t.trim()
        .lines()
        .filter(|l| !l.starts_with("updated:"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// AI 답 → {note, edits, warnings}. 경로 · 머리말 · 링크를 서버가 다시 본다
pub fn read_answer(
    ans: &str,
    notes: &[Note],
    sources: &[(f64, &Note)],
    check_path: &dyn Fn(&str) -> Result<String, String>,
) -> Value {
    let note = between(ans, "<note>", "</note>")
        .unwrap_or("")
        .trim()
        .to_string();
    let byp: HashMap<&str, &Note> = notes.iter().map(|g| (g.path.as_str(), g)).collect();
    let names: std::collections::HashSet<String> = notes
        .iter()
        .flat_map(|g| std::iter::once(g.id.clone()).chain(g.aliases.iter().cloned()))
        .collect();
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut edits: Vec<Value> = vec![];
    let mut warn: Vec<String> = vec![];
    let mut rest = ans;
    while let Some(i) = rest.find("<edit path=\"") {
        let r = &rest[i + 12..];
        let Some(q) = r.find("\">") else { break };
        let path0 = r[..q].trim().to_string();
        let Some(end) = r.find("</edit>") else { break };
        let inner = &r[q + 2..end];
        rest = &r[end + 7..];
        let why = between(inner, "<why>", "</why>")
            .unwrap_or("")
            .trim()
            .to_string();
        let Some(t) = between(inner, "<text>", "</text>") else {
            warn.push(format!("{path0}: 고친 글이 비어 있어 뺐습니다"));
            continue;
        };
        let path = match check_path(&path0) {
            Ok(p) => p,
            Err(e) => {
                warn.push(format!("{path0}: {e} — 뺐습니다"));
                continue;
            }
        };
        if edits.len() >= MAX_EDITS {
            warn.push(format!("{path}: 한 번에 {MAX_EDITS}개까지라 뺐습니다"));
            continue;
        }
        let old = byp.get(path.as_str()).copied();
        let mut new = format!("{}\n", t.replace("\r\n", "\n").trim_matches('\n'));
        if new.trim().is_empty() {
            continue;
        }
        let len0 = new.chars().count();
        if let Some(o) = old {
            let (ofm, _) = front(&o.text);
            let (nfm, _) = front(&new);
            if !ofm.is_empty() && nfm.is_empty() {
                let head = o
                    .text
                    .strip_prefix("---\n")
                    .and_then(|r| {
                        r.find("\n---\n")
                            .map(|j| format!("---\n{}\n---\n", &r[..j]))
                    })
                    .unwrap_or_default();
                new = head + new.trim_start_matches('\n');
                warn.push(format!("{path}: 머리말이 빠져 원래 머리말을 붙였습니다"));
            }
        }
        // 머리말 updated 는 오늘로
        let has_updated = new.starts_with("---\n")
            && new[4..]
                .find("\n---")
                .is_some_and(|j| new[4..4 + j].lines().any(|l| l.starts_with("updated:")));
        if has_updated {
            let mut done = false;
            new = new
                .lines()
                .map(|l| {
                    if !done && l.starts_with("updated:") {
                        done = true;
                        format!("updated: {today}")
                    } else {
                        l.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
        } else if old.is_none() {
            warn.push(format!(
                "{path}: 새 글인데 머리말(updated)이 없습니다 — 저장 전에 확인하세요"
            ));
        }
        if let Some(o) = old {
            if drop_updated(&new) == drop_updated(&o.text) {
                continue; // 날짜만 달라진 것은 고침이 아니다
            }
            if (len0 as f64) < o.text.chars().count() as f64 * 0.5 {
                warn.push(format!(
                    "{path}: 글이 절반 넘게 줄었습니다 — 지워진 곳이 없는지 확인하세요"
                ));
            }
            if !sources.iter().any(|(_, g)| g.path == path) {
                warn.push(format!(
                    "{path}: 근거로 넣지 않은 글입니다(이름만 보고 고침) — 꼭 확인하세요"
                ));
            }
        }
        let new_names: std::collections::HashSet<String> = edits
            .iter()
            .filter_map(|e| e["path"].as_str().map(String::from))
            .chain(std::iter::once(path.clone()))
            .filter(|p| !byp.contains_key(p.as_str()))
            .map(|p| {
                p.rsplit('/')
                    .next()
                    .unwrap_or("")
                    .trim_end_matches(".md")
                    .to_string()
            })
            .collect();
        let mut broken: Vec<String> = links(&new)
            .into_iter()
            .filter(|l| !names.contains(l) && !new_names.contains(l))
            .collect();
        broken.sort();
        broken.dedup();
        if !broken.is_empty() {
            warn.push(format!(
                "{path}: 위키에 없는 [[링크]] — {}",
                broken
                    .iter()
                    .take(6)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        edits.push(json!({"path": path, "new": old.is_none(), "sha": old.map(|o| crate::crypto::sha256_hex(o.text.as_bytes())).unwrap_or_default(),
                          "old": old.map(|o| o.text.clone()).unwrap_or_default(), "text": new, "why": why}));
    }
    json!({"note": note, "edits": edits, "warnings": warn})
}

// ── 부르기 ──────────────────────────────────────────────────────────

pub(crate) fn api_key(app: &App) -> String {
    app.keys.get("ANTHROPIC_API_KEY")
}

fn model() -> String {
    std::env::var("WIKI_AI_MODEL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| MODEL.into())
}

pub fn ready(app: &App) -> Value {
    if !api_key(app).is_empty() {
        return json!({"ok": true, "how": "api", "model": model()});
    }
    if std::env::var("WIKI_AI_CMD").is_ok_and(|s| !s.trim().is_empty()) {
        return json!({"ok": true, "how": "cmd", "model": "cmd"});
    }
    json!({"ok": false, "error": "서버에 AI 열쇠(ANTHROPIC_API_KEY)가 없습니다 — 서버 config/api_keys.txt 에 한 줄 넣어 주세요"})
}

/// SSE 본문(조각들) → (글, stop_reason, usage)
pub fn read_sse(raw: &str) -> (String, String, Value) {
    let (mut text, mut stop, mut usage) = (String::new(), String::new(), json!({}));
    for l in raw.lines() {
        let Some(d) = l.strip_prefix("data:") else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(d.trim()) else {
            continue;
        };
        match v["type"].as_str() {
            Some("message_start") => {
                usage["in"] = v["message"]["usage"]["input_tokens"].clone();
                usage["model"] = v["message"]["model"].clone();
            }
            Some("content_block_delta") if v["delta"]["type"] == "text_delta" => {
                text.push_str(v["delta"]["text"].as_str().unwrap_or(""))
            }
            Some("message_delta") => {
                if let Some(s) = v["delta"]["stop_reason"].as_str() {
                    stop = s.to_string();
                }
                usage["out"] = v["usage"]["output_tokens"].clone();
            }
            Some("error") => {
                stop = format!("error: {}", v["error"]["message"].as_str().unwrap_or(""))
            }
            _ => {}
        }
    }
    (text, stop, usage)
}

async fn call(app: &App, system: &str, user: &str) -> Result<(String, Value), String> {
    call_with(
        app,
        json!(system),
        user,
        json!({"effort": "medium"}),
        &model(),
        32000,
    )
    .await
}

/// Messages API 한 번 — `system` 은 글이나 블록 배열(cache_control 붙여 캐시), `output_config` 에 effort · format(JSON 스키마)
pub(crate) async fn call_with(
    app: &App,
    system: Value,
    user: &str,
    output_config: Value,
    model: &str,
    max_tokens: u32,
) -> Result<(String, Value), String> {
    let k = api_key(app);
    if k.is_empty() {
        let cmd = std::env::var("WIKI_AI_CMD").unwrap_or_default();
        let mut parts = cmd.split_whitespace();
        let Some(prog) = parts.next() else {
            return Err(ready(app)["error"].as_str().unwrap_or("").to_string());
        };
        let mut c = tokio::process::Command::new(prog);
        c.args(parts)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut ch = c
            .spawn()
            .map_err(|e| format!("AI 명령을 못 켬: {}", e.kind()))?;
        if let Some(mut si) = ch.stdin.take() {
            use tokio::io::AsyncWriteExt;
            let sys = system
                .as_str()
                .map(String::from)
                .unwrap_or_else(|| system[0]["text"].as_str().unwrap_or("").to_string());
            let _ = si.write_all(format!("{sys}\n\n{user}").as_bytes()).await;
        }
        let o = tokio::time::timeout(Duration::from_secs(600), ch.wait_with_output())
            .await
            .map_err(|_| "AI 명령이 너무 오래 걸립니다".to_string())?
            .map_err(|e| e.to_string())?;
        if !o.status.success() {
            let e = if o.stderr.is_empty() {
                &o.stdout
            } else {
                &o.stderr
            };
            return Err(format!(
                "AI 명령이 실패했습니다: {}",
                String::from_utf8_lossy(e)
                    .chars()
                    .take(200)
                    .collect::<String>()
            ));
        }
        return Ok((
            String::from_utf8_lossy(&o.stdout).to_string(),
            json!({"model": "cmd"}),
        ));
    }
    let body = json!({
        "model": model, "max_tokens": max_tokens, "stream": true, "system": system,
        "output_config": output_config, "fallbacks": "default",
        "messages": [{"role": "user", "content": user}],
    });
    let mut r = app
        .net
        .client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", k)
        .header("anthropic-version", "2026-10-21")
        .header("anthropic-beta", "server-side-fallback-2026-07-01")
        .header("content-type", "application/json")
        .body(body.to_string())
        .timeout(Duration::from_secs(600))
        .send()
        .await
        .map_err(|e| {
            format!(
                "AI 부르기 실패 — {}",
                if e.is_timeout() {
                    "Timeout"
                } else {
                    "ConnectionError"
                }
            )
        })?;
    let st = r.status().as_u16();
    let mut raw: Vec<u8> = vec![];
    while let Some(c) = r
        .chunk()
        .await
        .map_err(|_| "AI 답을 읽다 끊겼습니다".to_string())?
    {
        raw.extend_from_slice(&c);
    }
    let raw = String::from_utf8_lossy(&raw).to_string();
    if st >= 400 {
        let msg = serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|v| v["error"]["message"].as_str().map(String::from))
            .unwrap_or_default();
        return Err(format!(
            "AI 부르기 실패 — HTTP {st} {}",
            msg.chars().take(200).collect::<String>()
        ));
    }
    let (text, stop, usage) = read_sse(&raw);
    match stop.as_str() {
        "refusal" => Err("AI 가 이 요청을 거절했습니다 — 말을 바꿔 다시 해 보세요".into()),
        "max_tokens" => {
            Err("고친 글이 너무 길어 중간에 끊겼습니다 — 한 번에 고칠 범위를 줄여 주세요".into())
        }
        s if s.starts_with("error") => Err(format!(
            "AI 부르기 실패 — {}",
            s.chars().take(200).collect::<String>()
        )),
        _ => Ok((text, usage)),
    }
}

// ── 작업 ────────────────────────────────────────────────────────────

pub struct Jobs {
    jobs: Mutex<HashMap<String, (Instant, Value)>>,
    slots: tokio::sync::Semaphore,
}

impl Default for Jobs {
    fn default() -> Self {
        Jobs {
            jobs: Mutex::default(),
            slots: tokio::sync::Semaphore::new(2),
        }
    }
}

fn check_said(s: &str) -> Result<String, String> {
    let s = s.trim().to_string();
    let n = s.chars().count();
    if n < 4 {
        return Err("고치고 싶은 내용을 조금 더 적어 주세요".into());
    }
    if n > REQ_CHARS {
        return Err(format!("요청이 너무 깁니다({REQ_CHARS}자까지)"));
    }
    Ok(s)
}

async fn once(app: &Arc<App>, said: &str, center: &str, who: &str) -> Result<Value, String> {
    let root = app.wiki.source.clone();
    let notes = tokio::task::spawn_blocking(move || index(&root))
        .await
        .unwrap_or_default();
    if notes.is_empty() {
        return Err("서버에 원본 위키가 연결돼 있지 않습니다".into());
    }
    let focus = if center.is_empty() {
        String::new()
    } else {
        center
            .rsplit('/')
            .next()
            .unwrap_or("")
            .trim_end_matches(".md")
            .to_string()
    };
    let sources = search(&notes, &format!("{said} {focus}"), center);
    if sources.is_empty() {
        return Err(
            "요청과 관련된 위키 글을 찾지 못했습니다 — 글 이름이나 용어를 넣어 다시 적어 주세요"
                .into(),
        );
    }
    let rules: String = std::fs::read_to_string(app.wiki.source.join("AGENTS.md"))
        .unwrap_or_default()
        .chars()
        .take(9000)
        .collect();
    let permit = tokio::time::timeout(Duration::from_secs(8), app.ai.slots.acquire())
        .await
        .map_err(|_| "AI 가 다른 요청을 처리 중입니다 — 잠시 뒤 다시".to_string())?
        .map_err(|_| "닫힘".to_string())?;
    let t0 = Instant::now();
    let r = call(
        app,
        &SYSTEM.replace("{최대}", &MAX_EDITS.to_string()),
        &prompt(said, &sources, &notes, &rules),
    )
    .await;
    drop(permit);
    let (ans, mut usage) = r?;
    let w = app.wiki.clone();
    let mut out = read_answer(&ans, &notes, &sources, &|p| {
        w.read_note(p)
            .map(|v| v["path"].as_str().unwrap_or("").to_string())
    });
    out["sources"] = json!(sources.iter().map(|(s, g)| json!({"path": g.path, "id": g.id, "summary": g.summary, "score": (s * 10.0).round() / 10.0})).collect::<Vec<_>>());
    usage["sec"] = ((t0.elapsed().as_secs_f64() * 10.0).round() / 10.0).into();
    out["usage"] = usage;
    let line = json!({"at": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), "who": who, "request": said.chars().take(300).collect::<String>(), "focus": center,
                      "sources": out["sources"].as_array().map(|a| a.iter().map(|s| s["path"].clone()).collect::<Vec<_>>()), "edits": out["edits"].as_array().map(|a| a.iter().map(|e| e["path"].clone()).collect::<Vec<_>>()), "usage": out["usage"]});
    let log = app
        .wiki
        .dir
        .parent()
        .map(|d| d.join("wiki_ai.jsonl"))
        .unwrap_or_default();
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    {
        use std::io::Write;
        let _ = writeln!(f, "{line}");
    }
    Ok(out)
}

/// 작업 시작 → id
pub fn start(app: &Arc<App>, said: &str, center: &str, who: &str) -> Result<String, String> {
    let said = check_said(said)?;
    let c = ready(app);
    if c["ok"] != true {
        return Err(c["error"].as_str().unwrap_or("").to_string());
    }
    let id = {
        let mut j = app.ai.jobs.lock().map_err(|_| "잠금 실패".to_string())?;
        j.retain(|_, (t, _)| t.elapsed() < Duration::from_secs(1800));
        if j.values().filter(|(_, v)| v["state"] == "running").count() >= 4 {
            return Err("AI 요청이 몰려 있습니다 — 잠시 뒤 다시".into());
        }
        let mut r = [0u8; 6];
        let _ = getrandom::getrandom(&mut r);
        let id: String = r.iter().map(|b| format!("{b:02x}")).collect();
        j.insert(id.clone(), (Instant::now(), json!({"state": "running"})));
        id
    };
    let (a, i, center, who) = (app.clone(), id.clone(), center.to_string(), who.to_string());
    tokio::spawn(async move {
        let r = once(&a, &said, &center, &who).await;
        if let Err(e) = &r {
            tracing::warn!("[위키] AI 편집 실패: {}", a.mask(e));
        }
        if let Ok(mut j) = a.ai.jobs.lock()
            && let Some(x) = j.get_mut(&i)
        {
            x.1 = match r {
                Ok(v) => {
                    let mut v = v;
                    v["state"] = "done".into();
                    v
                }
                Err(e) => {
                    json!({"state": "error", "error": a.mask(&e).chars().take(300).collect::<String>()})
                }
            };
        }
    });
    Ok(id)
}

pub fn status(app: &App, id: &str) -> Result<Value, String> {
    let j = app.ai.jobs.lock().map_err(|_| "잠금 실패".to_string())?;
    let (t, v) = j
        .get(id)
        .ok_or("없는 작업입니다(서버가 다시 켜졌거나 오래됨) — 다시 요청해 주세요")?;
    let mut d = v.clone();
    d["sec"] = t.elapsed().as_secs().into();
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str, text: &str) -> Note {
        let (fm, body) = front(text);
        Note {
            path: path.into(),
            id: path
                .rsplit('/')
                .next()
                .unwrap()
                .trim_end_matches(".md")
                .into(),
            aliases: list(fm.get("aliases")),
            summary: fm.get("summary").cloned().unwrap_or_default(),
            tags: list(fm.get("tags")),
            body,
            text: text.into(),
        }
    }

    #[test]
    fn front_matter() {
        let (fm, body) = front("---\naliases: [가, \"나\"]\nupdated: 2026-01-01\n---\n본문");
        assert_eq!(list(fm.get("aliases")), vec!["가", "나"]);
        assert_eq!(body, "본문");
    }

    #[test]
    fn searching() {
        let ns = vec![
            note(
                "재난/호우경보.md",
                "---\naliases: [호우]\n---\n호우 경보 기준",
            ),
            note("기타/바람.md", "강풍 이야기"),
            note("log.md", "호우경보 호우경보"),
        ];
        let r = search(&ns, "호우경보를 고쳐 줘", "");
        assert_eq!(r[0].1.path, "재난/호우경보.md");
        assert!(r.iter().all(|x| x.1.id != "log"));
        let r = search(&ns, "호우", "기타/바람.md");
        assert_eq!(r[0].1.path, "기타/바람.md");
    }

    #[test]
    fn answer_checks() {
        let ns = vec![note(
            "a/하나.md",
            "---\nupdated: 2020-01-01\n---\n옛 글 [[하나]] 길게 길게 길게",
        )];
        let src: Vec<(f64, &Note)> = vec![(1.0, &ns[0])];
        let ans = "<note>고침</note>\n<edit path=\"a/하나.md\"><why>이유</why><text>\n새 글 [[없는글]]\n</text></edit><edit path=\"../밖.md\"><text>x</text></edit>";
        let ok = |p: &str| {
            if p.contains("..") {
                Err("볼트 밖입니다".to_string())
            } else {
                Ok(p.to_string())
            }
        };
        let r = read_answer(ans, &ns, &src, &ok);
        assert_eq!(r["note"], "고침");
        assert_eq!(r["edits"].as_array().unwrap().len(), 1);
        let t = r["edits"][0]["text"].as_str().unwrap();
        assert!(
            t.starts_with("---\nupdated: ") && !t.contains("2020-01-01"),
            "{t}"
        );
        let w = r["warnings"].to_string();
        assert!(
            w.contains("머리말이 빠져") && w.contains("없는글") && w.contains("볼트 밖"),
            "{w}"
        );
    }

    #[test]
    fn sse() {
        let raw = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"model\":\"m\",\"usage\":{\"input_tokens\":5}}}\n\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"안\"}}\n\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"녕\"}}\n\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":2}}\n";
        let (t, s, u) = read_sse(raw);
        assert_eq!(
            (t.as_str(), s.as_str(), u["in"].as_i64(), u["out"].as_i64()),
            ("안녕", "end_turn", Some(5), Some(2))
        );
    }
}
