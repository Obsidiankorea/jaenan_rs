//! 경로 — 파이썬 `server/app.py` `처리` 의 do_GET · do_PUT · do_POST 와 같은 주소 · 같은 답 꼴.
//!
//! 모든 답에 `Cache-Control: no-store`. 감시 주소(`/watch` · `/api/watch`)는 보안 머리글을 더하고 질의 문자열을 로그에 남기지 않는다.

use crate::App;
use crate::queue::RunError;
use axum::{
    Extension, Router,
    body::Bytes,
    extract::{ConnectInfo, DefaultBodyLimit, Path, RawQuery, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{any, get},
};
use jaenan_core::source::{self, DataSource, Track, VIA_SERVER, VIA_SERVER_NOTE};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

type S = State<Arc<App>>;

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/", get(health))
        .route("/health", get(health))
        .route("/api/jobs", get(jobs_list))
        .route("/api/settings", any(settings))
        .route("/api/data-source", any(data_source))
        .route("/api/data-source/check", any(data_source_check))
        .route("/api/run/{job}", any(run))
        .route("/api/progress", get(progress))
        .route("/api/phrases/meeting", get(phrases))
        .route("/api/river", get(river))
        .route("/api/requests", any(requests))
        .route("/api/kma/{*path}", get(kma_relay))
        .route("/api/daily-src/{src}/{day}", get(daily_src))
        .route("/api/daily-ai", axum::routing::post(daily_ai))
        .route("/api/daily-wx/{day}", get(daily_wx))
        .route("/files/{name}", get(file))
        .route("/api/logos", any(logos))
        .route("/api/logos/img", get(logo_img))
        .route("/api/logos/selected", any(logo_select))
        .route("/api/bot", get(bot_status))
        .route("/api/bot/update", any(bot_update))
        .route(
            "/api/wiki",
            any(wiki_root).layer(DefaultBodyLimit::max(crate::wiki::MAX_ZIP + 1024)),
        )
        .route("/api/wiki/zip", get(wiki_zip))
        .route("/api/wiki/note", any(wiki_note))
        .route("/api/wiki/admin/{what}", any(wiki_admin))
        .route("/api/wiki/ai", any(wiki_ai))
        .route("/watch", get(watch_page))
        .route("/watch/app.js", get(watch_page))
        .route("/watch/style.css", get(watch_page))
        .route("/api/watch/{*rest}", any(watch_api))
        .route("/api/ui/ev", get(ui_ev))
        .route("/api/ui/{name}", any(ui_call))
        .route("/ui/{*path}", get(webui))
        .route("/release/{*path}", get(release_file))
        .fallback(|| async {
            send(
                StatusCode::NOT_FOUND,
                json!({"ok": false, "error": "없는 주소"}),
            )
        })
        .layer(DefaultBodyLimit::max(4 * 1024 * 1024))
        .layer(axum::middleware::from_fn(no_store))
        .with_state(app)
}

async fn no_store(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let path = req.uri().path().to_string();
    let method = req.method().clone();
    let mut r = next.run(req).await;
    let h = r.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if path.starts_with("/watch") || path.starts_with("/api/watch") {
        h.insert("Referrer-Policy", HeaderValue::from_static("no-referrer"));
        h.insert(
            "X-Content-Type-Options",
            HeaderValue::from_static("nosniff"),
        );
        h.insert(
            "Content-Security-Policy",
            HeaderValue::from_static("default-src 'self'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"),
        );
    } else {
        tracing::debug!("[http] {method} {path} {}", r.status().as_u16()); // 질의(토큰)는 찍지 않는다
    }
    r
}

pub fn send(code: StatusCode, v: Value) -> Response {
    let body = serde_json::to_vec_pretty(&v).unwrap_or_default();
    (
        code,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body,
    )
        .into_response()
}

fn bytes(code: StatusCode, ctype: &str, b: Vec<u8>) -> Response {
    (
        code,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_str(ctype)
                .unwrap_or(HeaderValue::from_static("application/octet-stream")),
        )],
        b,
    )
        .into_response()
}

/// 질의 — 같은 이름이 여럿이면 마지막(파이썬 `parse_qs(...)[-1]`)
pub fn query(raw: &Option<String>) -> HashMap<String, String> {
    form_urlencoded::parse(raw.as_deref().unwrap_or("").as_bytes())
        .into_owned()
        .collect()
}

fn unauthorized() -> Response {
    send(
        StatusCode::UNAUTHORIZED,
        json!({"ok": false, "error": "토큰이 없거나 틀렸습니다"}),
    )
}

fn ok_token(app: &App, h: &HeaderMap, q: &HashMap<String, String>) -> bool {
    crate::auth::allowed(&app.conf.token(), h, q.get("token").map(String::as_str))
}

fn header_only(app: &App, h: &HeaderMap) -> bool {
    crate::auth::allowed(&app.conf.token(), h, None)
}

fn peer(ci: &Option<Extension<ConnectInfo<SocketAddr>>>) -> String {
    ci.as_ref()
        .map(|c| c.0.0.ip().to_string())
        .unwrap_or_default()
}

/// 본문 JSON — 길이 · 꼴 검사(파이썬: 길이 0 이거나 너무 크면 400/413)
#[allow(clippy::result_large_err)] // 답 하나를 바로 돌려준다
fn body_json(b: &Bytes, max: usize) -> Result<Value, Response> {
    if b.len() > max {
        return Err(send(
            StatusCode::PAYLOAD_TOO_LARGE,
            json!({"ok": false, "error": "본문이 너무 큽니다"}),
        ));
    }
    if b.is_empty() {
        return Err(send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "본문이 없거나 너무 큽니다"}),
        ));
    }
    serde_json::from_slice(b).map_err(|e| {
        send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": e.to_string().chars().take(200).collect::<String>()}),
        )
    })
}

// ── 경로 ────────────────────────────────────────────────────────────

async fn health(State(app): S) -> Response {
    let now = chrono::Local::now();
    let b = app.bot.status(&app);
    let bot = json!({"on": b["on"], "username": b["username"], "receiver_mode": b["receiver_mode"], "relay_ready": b["relay_ready"]});
    send(
        StatusCode::OK,
        json!({
            "ok": true, "version": app.conf.version, "time": now.format("%Y-%m-%d %H:%M:%S").to_string(),
            "tz": now.format("%Z").to_string(), "token_set": !app.conf.token().is_empty(),
            "busy": app.queue.busy.load(std::sync::atomic::Ordering::SeqCst), "rhwp": "v0.9.2", "engine": "rust",
            "bot": bot,
            "data_source": app.net.source_json(),
            "parallel": app.queue.parallel_json(),
        }),
    )
}

/// `GET·PUT /api/data-source` — 자료 받는 곳(`auto` · `server` · `kma`) 보기 · 바꾸기(토큰). 본문 `{"mode": "server"}`.
/// 지도 서버 주소 · 열쇠는 `api_keys.txt`(읽기 전용으로 붙인다) — 여기서는 고르기만 바꾼다
async fn data_source(
    State(app): S,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    body: Bytes,
) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    let modes = jaenan_core::source::DataSource::ALL
        .iter()
        .map(|m| json!({"v": m.as_str(), "label": m.label()}))
        .collect::<Vec<_>>();
    if method == Method::GET {
        let mut v = app.net.source_json();
        v["ok"] = true.into();
        v["modes"] = modes.into();
        v["parallel"] = app.queue.parallel_json();
        return send(StatusCode::OK, v);
    }
    if method != Method::PUT && method != Method::POST {
        return send(
            StatusCode::METHOD_NOT_ALLOWED,
            json!({"ok": false, "error": "GET · PUT 만"}),
        );
    }
    // 본문 {"mode": "auto|server|kma"} · {"parallel": 1~6} — 하나 또는 둘 다
    let got: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let mode = match got.get("mode") {
        None | Some(Value::Null) => None,
        Some(x) => match x.as_str().and_then(jaenan_core::source::DataSource::parse) {
            Some(m) => Some(m),
            None => {
                return send(
                    StatusCode::BAD_REQUEST,
                    json!({"ok": false, "error": "mode 는 auto · server · kma 중 하나"}),
                );
            }
        },
    };
    let par = match got.get("parallel") {
        None | Some(Value::Null) => None,
        Some(x) => match jaenan_core::parallel::parse(x) {
            Some(n) => Some(n),
            None => {
                return send(
                    StatusCode::BAD_REQUEST,
                    json!({"ok": false, "error": "parallel 은 1~6"}),
                );
            }
        },
    };
    if mode.is_none() && par.is_none() {
        return send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "mode(auto · server · kma) 또는 parallel(1~6)"}),
        );
    }
    let a2 = app.clone();
    let r = tokio::task::spawn_blocking(move || -> Result<Vec<String>, String> {
        let mut warn = vec![];
        if let Some(m) = mode {
            if VIA_SERVER {
                warn.push(format!("{VIA_SERVER_NOTE}(고른 것은 풀린 뒤에 쓰입니다)"));
            }
            let (now, _) = a2.net.set_mode(m)?;
            a2.queue.clear_cache(); // 받는 곳이 바뀌었으니 만들어 둔 것은 다시
            if now != m {
                warn.push(format!(
                    "자료 받는 곳은 환경변수 {}={} 이 이깁니다",
                    jaenan_core::source::ENV_KEY,
                    now.as_str()
                ));
            }
        }
        if let Some(n) = par {
            let p = a2.queue.set_parallel(n)?;
            if p["from"] == "env" {
                warn.push(format!(
                    "동시에 만들기는 환경변수 {} 가 이깁니다",
                    jaenan_core::parallel::ENV_KEY
                ));
            } else if p["effective"].as_u64() < Some(n as u64) {
                warn.push(format!(
                    "메모리 한도로 동시에 {}개까지만 만듭니다",
                    p["effective"]
                ));
            }
        }
        Ok(warn)
    })
    .await;
    match r {
        Ok(Ok(warn)) => {
            let mut v = app.net.source_json();
            v["ok"] = true.into();
            if let Some(m) = mode {
                v["saved"] = m.as_str().into();
            }
            v["modes"] = modes.into();
            v["parallel"] = app.queue.parallel_json();
            if !warn.is_empty() {
                v["warn"] = warn.join(" · ").into();
            }
            send(StatusCode::OK, v)
        }
        Ok(Err(e)) => send(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"ok": false, "error": e}),
        ),
        Err(_) => send(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"ok": false, "error": "저장 중 멈춤"}),
        ),
    }
}

/// `POST /api/data-source/check` — [연결 확인]: 지도 서버(닿나 · 열쇠 받나) · 기상청(이 서버 키) 둘 다(토큰)
async fn data_source_check(State(app): S, headers: HeaderMap, RawQuery(raw): RawQuery) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    let mut v = jaenan_core::source::check(&*app.net).await;
    v["ok"] = true.into();
    send(StatusCode::OK, v)
}

async fn bot_status(State(app): S, headers: HeaderMap, RawQuery(raw): RawQuery) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    let p = crate::telegram::prefs(&app);
    let mut v = app.bot.status(&app);
    v["ok"] = true.into();
    v["seen"] = crate::telegram::seen(&app);
    v["help"] =
        crate::telegram::help_text(&p, crate::telegram::receiver_mode(&app) == "relay").into();
    v["prefs"] = p;
    send(StatusCode::OK, v)
}

/// `POST /api/bot/update` — Hermes 가 넘긴 Update(relay). 주소 토큰은 받지 않는다(헤더만)
async fn bot_update(State(app): S, method: Method, headers: HeaderMap, body: Bytes) -> Response {
    if method != Method::POST {
        return send(
            StatusCode::METHOD_NOT_ALLOWED,
            json!({"ok": false, "error": "POST 만"}),
        );
    }
    if !header_only(&app, &headers) {
        return unauthorized();
    }
    if crate::telegram::receiver_mode(&app) != "relay" {
        return send(
            StatusCode::CONFLICT,
            json!({"ok": false, "error": "relay 수신 모드가 아닙니다"}),
        );
    }
    if crate::telegram::token().is_empty() {
        return send(
            StatusCode::SERVICE_UNAVAILABLE,
            json!({"ok": false, "error": "봇 토큰이 없습니다"}),
        );
    }
    if body.len() > 64 * 1024 {
        return send(
            StatusCode::PAYLOAD_TOO_LARGE,
            json!({"ok": false, "error": "본문이 너무 큽니다"}),
        );
    }
    let bad = || {
        send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "Telegram Update JSON 형식이 틀렸습니다"}),
        )
    };
    if body.is_empty() || headers.contains_key(header::TRANSFER_ENCODING) {
        return bad();
    }
    let Ok(u) = serde_json::from_slice::<Value>(&body) else {
        return bad();
    };
    if crate::telegram::check_update(&u).is_err() {
        return bad();
    }
    match app.bot.relay(&app, &u).await {
        Ok(mut r) => {
            r["ok"] = true.into();
            send(StatusCode::OK, r)
        }
        Err(_) => send(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"ok": false, "error": "RuntimeError"}),
        ), // 본문 · 토큰 · 주소를 싣지 않는다
    }
}

async fn jobs_list(State(app): S, headers: HeaderMap, RawQuery(raw): RawQuery) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    let m: Map<String, Value> = crate::jobs::JOBS
        .iter()
        .map(|(k, d, a)| (k.to_string(), json!({"설명": d, "인자": a})))
        .collect();
    send(StatusCode::OK, Value::Object(m))
}

async fn settings(
    State(app): S,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    ci: Option<Extension<ConnectInfo<SocketAddr>>>,
    body: Bytes,
) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    if method == Method::GET {
        let mut v = crate::store::read_settings(&app.conf);
        v["ok"] = true.into();
        v["version"] = app.conf.version.clone().into();
        return send(StatusCode::OK, v);
    }
    if method != Method::PUT && method != Method::POST {
        return send(
            StatusCode::METHOD_NOT_ALLOWED,
            json!({"ok": false, "error": "GET · PUT 만"}),
        );
    }
    if body.is_empty() || body.len() > crate::store::MAX_SETTINGS {
        return send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "본문이 없거나 너무 큽니다"}),
        );
    }
    let got: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            return send(
                StatusCode::BAD_REQUEST,
                json!({"ok": false, "error": e.to_string().chars().take(200).collect::<String>()}),
            );
        }
    };
    let from = got
        .get("from")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| peer(&ci));
    let c = app.conf.clone();
    let r =
        tokio::task::spawn_blocking(move || crate::store::write_settings(&c, &got, &from)).await;
    match r {
        Ok(Ok(saved)) => {
            app.queue.clear_cache(); // 설정이 바뀌었으니 만들어 둔 그림은 다시
            tracing::info!("[서버] 설정 받음 {saved} ← {}", peer(&ci));
            send(
                StatusCode::OK,
                json!({"ok": true, "saved": saved, "version": app.conf.version}),
            )
        }
        Ok(Err(e)) => send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": e.chars().take(200).collect::<String>()}),
        ),
        Err(_) => send(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"ok": false, "error": "저장 중 멈춤"}),
        ),
    }
}

async fn run(
    State(app): S,
    Path(job): Path<String>,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    body: Bytes,
) -> Response {
    let q = query(&raw);
    if !ok_token(&app, &headers, &q) {
        return unauthorized();
    }
    let mut args: Map<String, Value> = Map::new();
    if method == Method::POST && !body.is_empty() {
        if body.len() > 64 * 1024 {
            return send(
                StatusCode::PAYLOAD_TOO_LARGE,
                json!({"ok": false, "error": "본문이 너무 큽니다"}),
            );
        }
        match serde_json::from_slice::<Value>(&body) {
            Ok(Value::Object(o)) => {
                args.extend(o.into_iter().filter(|(k, _)| k != "token" && k != "image"))
            }
            Ok(_) => {
                return send(
                    StatusCode::BAD_REQUEST,
                    json!({"ok": false, "error": "본문은 JSON 객체여야 합니다"}),
                );
            }
            Err(e) => {
                return send(
                    StatusCode::BAD_REQUEST,
                    json!({"ok": false, "error": e.to_string().chars().take(200).collect::<String>()}),
                );
            }
        }
    } else if method != Method::GET && method != Method::POST {
        return send(
            StatusCode::METHOD_NOT_ALLOWED,
            json!({"ok": false, "error": "GET · POST 만"}),
        );
    }
    for (k, v) in &q {
        args.insert(k.clone(), Value::String(v.clone())); // 같은 이름이면 주소 인자가 이긴다
    }
    if !crate::jobs::known(&job) {
        return send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": format!("없는 작업: {job}"), "jobs": crate::jobs::JOBS.iter().map(|j| j.0).collect::<Vec<_>>()}),
        );
    }
    let image = q.get("image").is_some_and(|v| !v.is_empty());
    match app.queue.make(&job, args).await {
        Err(RunError::Waiting(st)) => send(
            StatusCode::OK,
            json!({"ok": false, "waiting": true, "job": job, "status": st}),
        ),
        Err(RunError::NotPorted(what)) => send(
            StatusCode::NOT_IMPLEMENTED,
            json!({"ok": false, "ported": false, "job": job, "error": format!("아직 Rust 서버에 없는 기능 — {what}")}),
        ),
        Err(RunError::Failed(e)) => send(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"ok": false, "error": app.mask(&e)}),
        ),
        Ok(mut r) => {
            let names: Vec<String> = r["names"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            if image && let Some(n) = names.first() {
                return file_response(&app, n).await;
            }
            r["files"] = json!(
                names
                    .iter()
                    .map(|n| format!("/files/{}", pct(n)))
                    .collect::<Vec<_>>()
            );
            let ok = r["ok"].as_bool().unwrap_or(false);
            send(
                if ok {
                    StatusCode::OK
                } else {
                    StatusCode::BAD_GATEWAY
                },
                r,
            )
        }
    }
}

/// 주소 조각 인코딩(파이썬 `quote` — `/` 는 그대로)
pub fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

async fn progress(State(app): S, headers: HeaderMap, RawQuery(raw): RawQuery) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    let all = app.queue.progress();
    let mut v = all
        .first()
        .cloned()
        .unwrap_or_else(|| json!({"running": false}));
    v["jobs"] = Value::Array(all);
    v["ok"] = true.into();
    send(StatusCode::OK, v)
}

async fn phrases(State(app): S, headers: HeaderMap, RawQuery(raw): RawQuery) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    match crate::jobs::phrases(&app.conf.root) {
        Ok(mut v) => {
            if let Some(o) = v.as_object_mut() {
                o.insert("ok".into(), true.into());
            }
            send(StatusCode::OK, v)
        }
        Err(e) => send(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"ok": false, "error": e}),
        ),
    }
}

async fn river(State(app): S, headers: HeaderMap, RawQuery(raw): RawQuery) -> Response {
    let q = query(&raw);
    if !ok_token(&app, &headers, &q) {
        return unauthorized();
    }
    let mut names: Vec<String> = q
        .get("names")
        .map(|s| {
            s.split(',')
                .map(|n| n.trim().chars().take(20).collect::<String>())
                .filter(|n| !n.is_empty())
                .take(20)
                .collect()
        })
        .unwrap_or_default();
    if names.is_empty() {
        names = crate::river::MEETING
            .iter()
            .map(|s| s.to_string())
            .collect();
    }
    match crate::river::levels(&app.net, &names).await {
        Some(rows) => send(StatusCode::OK, json!({"ok": true, "rows": rows})),
        None => send(
            StatusCode::BAD_GATEWAY,
            json!({"ok": false, "rows": null, "error": "지도 서버 · 홍수통제소 모두 못 받음"}),
        ),
    }
}

async fn requests(
    State(app): S,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    ci: Option<Extension<ConnectInfo<SocketAddr>>>,
    body: Bytes,
) -> Response {
    if method == Method::GET {
        if !ok_token(&app, &headers, &query(&raw)) {
            return unauthorized();
        }
        return send(
            StatusCode::OK,
            json!({"ok": true, "items": crate::store::requests(&app.conf)}),
        );
    }
    if method != Method::POST {
        return send(
            StatusCode::METHOD_NOT_ALLOWED,
            json!({"ok": false, "error": "GET · POST 만"}),
        );
    }
    if !header_only(&app, &headers) {
        return unauthorized();
    }
    if body.is_empty() || body.len() > 16 * 1024 {
        return send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "본문이 없거나 너무 큽니다"}),
        );
    }
    let got: Value = match body_json(&body, 16 * 1024) {
        Ok(v) => v,
        Err(r) => return r,
    };
    match crate::store::post_request(&app.conf, &got, &peer(&ci)) {
        Ok(item) => {
            tracing::info!(
                "[서버] 기능개선요청 {} ← {}",
                item["id"].as_str().unwrap_or(""),
                peer(&ci)
            );
            send(StatusCode::OK, json!({"ok": true, "item": item}))
        }
        Err(e) => send(StatusCode::BAD_REQUEST, json!({"ok": false, "error": e})),
    }
}

/// `GET /api/kma/api/typ0[123]/…` — PC 런처가 기상청에 못 닿을 때 서버 키로 대신 묻는다(보낸 authKey 는 버린다). 답은 기상청 바이트 그대로
async fn kma_relay(
    State(app): S,
    Path(path): Path<String>,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    let p = path.trim_start_matches('/');
    let ok_path = ["api/typ01/", "api/typ02/", "api/typ03/"]
        .iter()
        .any(|s| p.starts_with(s))
        && p.len() > 10
        && !p.contains("..")
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b));
    if !ok_path {
        return send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "기상청 api/typ01~03 길만"}),
        );
    }
    let mut q: Vec<(String, String)> =
        form_urlencoded::parse(raw.as_deref().unwrap_or("").as_bytes())
            .into_owned()
            .filter(|(k, _)| !k.eq_ignore_ascii_case("authkey") && k != "token")
            .collect();
    // 지도 서버가 제 키로 대신(파이썬 판은 이 중계도 kma_guard 를 거쳤다) — 성공이든 '기상청 실패'든 그 답을, 못 닿으면 기상청에 직접
    // 실패 답에는 `X-GN-Kma-Fail`(지도 서버가 붙인 것 · 기상청 직접이 실패한 것) — PC 앱이 '서버 안 됨'으로 읽고 2분 동안
    // 기상청 직접(행망 PC 는 닿지 않는다)으로 돌아서지 않게. 산사태 분석 시각 `x-anal` 도 그대로
    let pass = |r: reqwest::Response| async move {
        let st = StatusCode::from_u16(r.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
        let ct = r
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("application/octet-stream")
            .to_string();
        let anal = r.headers().get("x-anal").cloned();
        let got_at = r.headers().get(source::GOT_AT).cloned();
        match r.bytes().await {
            Ok(b) => {
                let mut res = bytes(st, &ct, b.to_vec());
                if let Some(a) = anal {
                    res.headers_mut().insert("x-anal", a);
                }
                if let Some(a) = got_at {
                    res.headers_mut().insert("x-gn-got-at", a);
                }
                if st.as_u16() >= 400 {
                    res.headers_mut()
                        .insert("x-gn-kma-fail", header::HeaderValue::from_static("1"));
                }
                res
            }
            Err(_) => kma_fail(send(
                StatusCode::GATEWAY_TIMEOUT,
                json!({"ok": false, "error": "기상청 응답 없음 — 읽기 실패"}),
            )),
        }
    };
    // 자료 받는 곳 — 보고서와 같은 고르기(`source`): 기상청 직접만이면 지도 서버를 건너뛰고, 서버만이면 기상청에 직접 묻지 않는다.
    // 당분간 서버 경유 동안은 고르기와 상관없이 늘 지도 서버에만(여기 오는 것은 모두 키로 부르는 기상청 API 다) — 지도 서버가 정말 멈췄을 때만 이 서버 키로
    let (mode, _) = app.net.mode();
    let it = jaenan_core::source::item(p);
    let strict = headers.contains_key(source::STRICT.0); // 새 앱 — 기한 지난 특보는 받지 않는다. 옛 앱에는 지금처럼 준다
    let dead = VIA_SERVER && source::still_dead(&*app.net, &app.net.health).await;
    if app.net.has_gn()
        && !dead
        && (VIA_SERVER || (mode != DataSource::KmaOnly && !app.net.health.down()))
    {
        // 지도 서버가 매분 · 매시 받아 둔 것 먼저(`/api/kma/raw` 원문 · `/api/alerts/raw` 특보 · `/api/report-data/aws-hourly` 정시 AWS) —
        // 있으면 기상청에 묻지 않는다(보고서 서버 제 작업과 같은 차례, `source::routes`). 없거나 5초 넘으면 대신 받기로
        if let Some(r) = stored(&app, p, &q, strict).await {
            app.net.health.note(Track::Server, &it, true, "");
            return r;
        }
        let mut gq: Vec<(String, String)> = vec![("path".into(), format!("/{p}"))];
        gq.extend(q.iter().cloned());
        if let Ok(r) = app
            .net
            .gn_get_as("/api/kma/pass", strict)
            .query(&gq)
            .timeout(std::time::Duration::from_secs(95))
            .send()
            .await
            && (r.status().as_u16() == 200 || r.headers().contains_key("X-GN-Kma-Fail"))
        {
            app.net.health.note(Track::Server, &it, true, "");
            return pass(r).await;
        }
        app.net
            .health
            .note(Track::Server, &it, false, "중계 — 지도 서버 안 됨");
    }
    if VIA_SERVER {
        // '기상청 실패' 머리를 붙인다 — 옛 판 PC 앱이 '서버 안 됨'으로 읽고 제 키로 직접 묻지 않게
        let fail = |e: String| {
            kma_fail(send(
                StatusCode::BAD_GATEWAY,
                json!({"ok": false, "error": format!("{it} — {e}")}),
            ))
        };
        if !source::server_dead(&*app.net, &app.net.health).await {
            return fail(format!("지도 서버에서 못 받음 · {VIA_SERVER_NOTE}"));
        }
        // 지도 서버가 멈췄다 — 이 서버 키로(동시 자리 · 다시 묻기는 보고서와 같은 길)
        let note = app.net.health.dead_note().unwrap_or_default();
        let url = format!("{}&authKey=", ask_url(p, &q));
        let r = source::Transport::kma(&*app.net, &url, false).await;
        app.net.health.note(Track::Kma, &it, r.is_ok(), "");
        return match r {
            Ok(b) => bytes(StatusCode::OK, "application/octet-stream", b),
            Err(e) => fail(format!("{note}({e})")),
        };
    }
    if mode == DataSource::ServerOnly {
        return send(
            StatusCode::BAD_GATEWAY,
            json!({"ok": false, "error": format!("{it} — 지도 서버 안 됨 · '서버만'이라 기상청에 직접 묻지 않습니다")}),
        );
    }
    q.push(("authKey".into(), app.net.org_key().to_string()));
    let mut last = None;
    for n in 0..2 {
        if n == 1 {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        match app
            .net
            .client
            .get(format!(
                "{}/{p}",
                jaenan_core::kma::base_for(app.net.org_key())
            ))
            .query(&q)
            .timeout(std::time::Duration::from_secs(30))
            .send()
            .await
        {
            Ok(r) if n == 0 && matches!(r.status().as_u16(), 502..=504) => continue, // 504 는 다시 물으면 대개 바로 온다
            Ok(r) => return pass(r).await,
            Err(e) => {
                last = Some(if e.is_timeout() {
                    "Timeout"
                } else {
                    "ConnectionError"
                })
            }
        }
    }
    kma_fail(send(
        StatusCode::GATEWAY_TIMEOUT,
        json!({"ok": false, "error": format!("기상청 응답 없음 — {}", last.unwrap_or("Timeout"))}),
    ))
}

/// 일일상황보고 원자료(경남소방 · 행안부 게시판 첨부 한글 파일) 대신 받기 — 행망 PC 는 홈페이지에 못 닿을 수 있다.
/// `/api/daily-src/{fire|mois}/{yyyymmdd}` → 파일 바이트, 이름은 `x-name`(퍼센트 인코딩). 없으면 404 와 까닭
/// 그날 06시 기준 예보(05:20 에 받아 둔 것 — wxpack.rs). PC 일일상황보고가 기상청 대신 이것부터
async fn daily_wx(
    State(app): S,
    Path(day): Path<String>,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    let Ok(day) = chrono::NaiveDate::parse_from_str(&day, "%Y%m%d") else {
        return send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "yyyymmdd 만"}),
        );
    };
    match crate::wxpack::get(app.clone(), day).await {
        Ok(mut v) => {
            v["ok"] = json!(true);
            send(StatusCode::OK, v)
        }
        Err(e) => send(StatusCode::NOT_FOUND, json!({"ok": false, "error": e})),
    }
}

async fn daily_src(
    State(app): S,
    Path((src, day)): Path<(String, String)>,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    use jaenan_reports::web;
    let (Some(src), Ok(day)) = (
        web::Src::parse(&src),
        chrono::NaiveDate::parse_from_str(&day, "%Y%m%d"),
    ) else {
        return send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "fire · mois 와 yyyymmdd 만"}),
        );
    };
    // 받아 둔 것(아침 자동 · 앞서 다른 PC)이 있으면 그것 — 없으면 받아서 둔다(autodaily.rs)
    let got = async {
        let p = crate::autodaily::get(&app.conf.config, src, day).await?;
        let b = tokio::fs::read(&p).await.map_err(|e| e.to_string())?;
        Ok::<_, String>((crate::autodaily::orig_name(&p), b))
    }
    .await;
    match got {
        Ok((name, b)) => {
            let mut res = bytes(StatusCode::OK, "application/octet-stream", b);
            let enc: String = form_urlencoded::byte_serialize(name.as_bytes()).collect();
            if let Ok(v) = HeaderValue::from_str(&enc) {
                res.headers_mut().insert("x-name", v);
            }
            res
        }
        Err(e) => send(StatusCode::NOT_FOUND, json!({"ok": false, "error": e})),
    }
}

/// 일일상황보고 1쪽 🤖 AI 고르기 · 다듬기 — PC 앱 고르기 창이 고른 소방 파일을 보내면 서버 열쇠로(PC 에는 열쇠를 두지 않는다, 사용자 2026-12-13).
/// `POST /api/daily-ai` 본문 `{name, b64}` → `{ok, picks: [{key, body, reason, flags, fixed}], usage}`.
/// `kind: "mois"` 면 2쪽(행안부) 다듬기 → `{ok, blocks, accidents, changed, usage}`
async fn daily_ai(
    State(app): S,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    body: Bytes,
) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    let v: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => {
            return send(
                StatusCode::BAD_REQUEST,
                json!({"ok": false, "error": "JSON 본문"}),
            );
        }
    };
    // PC 가 고른 모델(sonnet · opus) — 이 요청 안에서만
    let m = crate::daily_ai::model_of(v["model"].as_str().unwrap_or(""));
    crate::daily_ai::PICKED.scope(m, daily_ai_in(app, v)).await
}

async fn daily_ai_in(app: std::sync::Arc<crate::App>, v: Value) -> Response {
    use base64::Engine;
    if v["kind"].as_str() == Some("wx_lessons") {
        // 기상 다듬기에 쌓인 '고친 말' — 보기 · 지우기(설정)
        let p = crate::daily_ai::lessons_path(&app);
        let r = if v["op"].as_str() == Some("del") {
            crate::daily_ai::lessons_del(
                &p,
                v["at"].as_str().unwrap_or(""),
                v["text"].as_str().unwrap_or(""),
            )
        } else {
            Ok(crate::daily_ai::lessons_read(&p))
        };
        return match r {
            Ok(l) => send(StatusCode::OK, json!({"ok": true, "lessons": l})),
            Err(e) => send(StatusCode::OK, json!({"ok": false, "error": e})),
        };
    }
    if v["kind"].as_str() == Some("wx") {
        // ✨ 기상상황 다듬기 — 글만(파일 없음). ask 가 있으면 말로 고치기(prev = 지금 글)
        return match crate::daily_ai::polish_wx(
            &app,
            &v["texts"],
            v["prompt"].as_str().unwrap_or(""),
            &v["prev"],
            v["ask"].as_str().unwrap_or(""),
        )
        .await
        {
            Ok(mut v) => {
                v["ok"] = json!(true);
                send(StatusCode::OK, v)
            }
            Err(e) => send(StatusCode::OK, json!({"ok": false, "error": app.mask(&e)})),
        };
    }
    let name = v["name"].as_str().unwrap_or("").to_lowercase();
    let Ok(b) =
        base64::engine::general_purpose::STANDARD.decode(v["b64"].as_str().unwrap_or("").trim())
    else {
        return send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "b64"}),
        );
    };
    let ext = if name.ends_with(".hwp") {
        "hwp"
    } else {
        "hwpx"
    };
    let dir = app.conf.config.join("daily_src").join("_ai");
    let _ = std::fs::create_dir_all(&dir);
    let f = dir.join(format!(
        "in_{}.{ext}",
        std::process::id() as u64 ^ rand_id()
    ));
    if let Err(e) = std::fs::write(&f, &b) {
        return send(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"ok": false, "error": e.to_string()}),
        );
    }
    let r = if v["kind"].as_str() == Some("mois") {
        crate::daily_ai::polish_mois_file(&app, &f).await
    } else {
        crate::daily_ai::pick_file(&app, &f).await
    };
    let _ = std::fs::remove_file(&f);
    match r {
        Ok(mut v) => {
            v["ok"] = json!(true);
            send(StatusCode::OK, v)
        }
        Err(e) => send(StatusCode::OK, json!({"ok": false, "error": app.mask(&e)})),
    }
}

fn rand_id() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

/// 기상청 쪽 실패 표시(`X-GN-Kma-Fail`) — 서버는 닿았다
fn kma_fail(mut r: Response) -> Response {
    r.headers_mut()
        .insert("x-gn-kma-fail", header::HeaderValue::from_static("1"));
    r
}

/// 중계 길 `p`(api/typ01/…) · 물음 `q` → 기상청 주소(인증키 없이)
fn ask_url(p: &str, q: &[(String, String)]) -> String {
    format!(
        "https://{}/{p}?{}",
        jaenan_core::source::PASS_HOST,
        form_urlencoded::Serializer::new(String::new())
            .extend_pairs(q)
            .finish()
    )
}

/// 중계 길 `p` · 물음 `q` 를 지도 서버에 받아 둔 것에서 — 200 이고 비지 않은 답만(`strict` 면 기한 지난 특보는 빼고)
async fn stored(app: &App, p: &str, q: &[(String, String)], strict: bool) -> Option<Response> {
    let url = ask_url(p, q);
    for r in jaenan_core::source::routes(&url)
        .into_iter()
        .filter(|r| r.soft)
    {
        let Ok(x) = app
            .net
            .gn_get_as(r.path, strict)
            .query(&r.q)
            .timeout(std::time::Duration::from_secs(5))
            .send()
            .await
        else {
            continue;
        };
        let got_at = x.headers().get(source::GOT_AT).cloned();
        if x.status().as_u16() != 200 || (strict && got_at.is_some() && source::is_alert(&url)) {
            continue;
        }
        let ct = x
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("text/plain")
            .to_string();
        if let Ok(b) = x.bytes().await
            && !b.is_empty()
        {
            let mut res = bytes(StatusCode::OK, &ct, b.to_vec());
            if let Some(a) = got_at {
                res.headers_mut().insert("x-gn-got-at", a);
            }
            return Some(res);
        }
    }
    None
}

pub fn mime(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "gif" => "image/gif",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "html" | "htm" => "text/html; charset=utf-8",
        "txt" | "md" => "text/plain; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "hwp" => "application/x-hwp",
        "hwpx" => "application/hwp+zip",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "woff2" => "font/woff2",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    }
}

async fn file_response(app: &App, name: &str) -> Response {
    let n = crate::queue::safe_file(name);
    match tokio::fs::read(app.conf.output.join(&n)).await {
        Ok(b) => bytes(StatusCode::OK, mime(&n), b),
        Err(_) => send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "파일 없음"}),
        ),
    }
}

async fn file(
    State(app): S,
    Path(name): Path<String>,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    file_response(&app, &name).await
}

async fn logos(
    State(app): S,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    body: Bytes,
) -> Response {
    let q = query(&raw);
    if !ok_token(&app, &headers, &q) {
        return unauthorized();
    }
    if method == Method::GET {
        let l = crate::logos::list(&app.conf);
        let sel = Some(crate::logos::chosen(&app.conf))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| crate::logos::DEFAULT.into());
        return send(
            StatusCode::OK,
            json!({"ok": true, "logos": l.iter().map(|x| json!({"name": x.name, "user": x.user})).collect::<Vec<_>>(), "selected": sel, "default": crate::logos::DEFAULT}),
        );
    }
    if body.is_empty() || body.len() > crate::logos::MAX_BYTES {
        return send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": if body.is_empty() { "본문이 없습니다" } else { "그림은 2MB 이하로 올려 주세요" }}),
        );
    }
    let c = app.conf.clone();
    let name = q.get("name").cloned().unwrap_or_else(|| "로고".into());
    match tokio::task::spawn_blocking(move || crate::logos::add(&c, &body, &name)).await {
        Ok(Ok(n)) => send(StatusCode::OK, json!({"ok": true, "name": n})),
        Ok(Err(e)) => send(StatusCode::BAD_REQUEST, json!({"ok": false, "error": e})),
        Err(_) => send(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"ok": false, "error": "그림 처리 중 멈춤"}),
        ),
    }
}

async fn logo_img(State(app): S, headers: HeaderMap, RawQuery(raw): RawQuery) -> Response {
    let q = query(&raw);
    if !ok_token(&app, &headers, &q) {
        return unauthorized();
    }
    let name = q.get("name").cloned().unwrap_or_default();
    match crate::logos::list(&app.conf)
        .into_iter()
        .find(|x| x.name == name)
    {
        Some(l) => match tokio::fs::read(&l.path).await {
            Ok(b) => bytes(StatusCode::OK, "image/png", b),
            Err(_) => send(
                StatusCode::NOT_FOUND,
                json!({"ok": false, "error": "없는 로고"}),
            ),
        },
        None => send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "없는 로고"}),
        ),
    }
}

async fn logo_select(
    State(app): S,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    body: Bytes,
) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    if method != Method::PUT && method != Method::POST {
        return send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "없는 주소"}),
        );
    }
    let got = match body_json(&body, crate::logos::MAX_BYTES) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(o) = got.as_object() else {
        return send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "본문은 {\"name\": …} JSON 객체여야 합니다"}),
        );
    };
    let name = o.get("name").map(crate::jobs::as_text).unwrap_or_default();
    match crate::logos::choose(&app.conf, &name) {
        Ok(()) => {
            app.queue.clear_cache(); // 로고가 바뀌었으니 만들어 둔 보고서는 다시
            let sel = Some(crate::logos::chosen(&app.conf))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| crate::logos::DEFAULT.into());
            send(StatusCode::OK, json!({"ok": true, "selected": sel}))
        }
        Err(e) => send(StatusCode::BAD_REQUEST, json!({"ok": false, "error": e})),
    }
}

/// 감시 화면 셋(`server/static` — `GN_STATIC`)
async fn watch_page(State(app): S, uri: axum::http::Uri) -> Response {
    let (name, ctype) = match uri.path() {
        "/watch/app.js" => ("watch.js", "application/javascript; charset=utf-8"),
        "/watch/style.css" => ("watch.css", "text/css; charset=utf-8"),
        _ => ("watch.html", "text/html; charset=utf-8"),
    };
    match tokio::fs::read(app.conf.static_dir.join(name)).await {
        Ok(b) => bytes(StatusCode::OK, ctype, b),
        Err(_) => send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "화면 파일 없음"}),
        ),
    }
}

/// 감시 API(watch_web.handle) — 헤더 토큰만 · 다른 사이트 요청 막기 · JSON 16KB
async fn watch_api(
    State(app): S,
    method: Method,
    uri: axum::http::Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let path = uri.path().trim_end_matches('/');
    if !header_only(&app, &headers) {
        return send(
            StatusCode::UNAUTHORIZED,
            json!({"ok": false, "error": "서버 토큰을 확인하세요"}),
        );
    }
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let cross = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|o| {
            o.split_once("://")
                .map(|(_, r)| r)
                .unwrap_or(o)
                .split('/')
                .next()
                != Some(host)
        })
        || headers
            .get("sec-fetch-site")
            .is_some_and(|v| v == "cross-site");
    if cross {
        return send(
            StatusCode::FORBIDDEN,
            json!({"ok": false, "error": "다른 사이트에서 요청할 수 없습니다"}),
        );
    }
    let w = &app.watch;
    if method == Method::GET {
        match path {
            "/api/watch/config" => {
                return match w.store.read() {
                    Ok(c) => send(StatusCode::OK, json!({"ok": true, "config": c})),
                    Err(e) => send(StatusCode::BAD_REQUEST, json!({"ok": false, "error": e})),
                };
            }
            "/api/watch/status" => {
                let c = match w.store.read() {
                    Ok(c) => c,
                    Err(e) => {
                        return send(StatusCode::BAD_REQUEST, json!({"ok": false, "error": e}));
                    }
                };
                let mode = c["source_mode"].as_str().unwrap_or("auto").to_string();
                let mut v = w.status();
                v["ok"] = true.into();
                v["config"] = Value::Object(c);
                v["allowed_chats"] = json!(crate::telegram::allowed_chats(&app));
                v["source"] = match mode.as_str() {
                    "auto" => "GN 자료 우선 · 실패/오래된 자료면 기상청 직접조회",
                    "direct" => "기상청 직접조회",
                    _ => "GN 자료만",
                }
                .into();
                v["source_mode"] = mode.into();
                return send(StatusCode::OK, v);
            }
            "/api/watch/check" | "/api/watch/test" => {
                return send(
                    StatusCode::METHOD_NOT_ALLOWED,
                    json!({"ok": false, "error": "POST 전용"}),
                );
            }
            _ => {}
        }
    }
    if ![
        "/api/watch/config",
        "/api/watch/check",
        "/api/watch/test",
        "/api/watch/status",
    ]
    .contains(&path)
    {
        return send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "없는 감시 주소"}),
        );
    }
    if !((path == "/api/watch/config" && method == Method::PUT)
        || ((path == "/api/watch/check" || path == "/api/watch/test") && method == Method::POST))
    {
        return send(
            StatusCode::METHOD_NOT_ALLOWED,
            json!({"ok": false, "error": "요청 방식을 확인하세요"}),
        );
    }
    if body.len() > 16 * 1024 {
        return send(
            StatusCode::PAYLOAD_TOO_LARGE,
            json!({"ok": false, "error": "본문이 너무 큽니다"}),
        );
    }
    let bad = |e: &str| {
        send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": e.chars().take(160).collect::<String>()}),
        )
    };
    if body.is_empty() || headers.contains_key(header::TRANSFER_ENCODING) {
        return bad("JSON 본문이 필요합니다");
    }
    if headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap_or("").trim())
        != Some("application/json")
    {
        return bad("application/json 본문이 필요합니다");
    }
    let Ok(data) = serde_json::from_slice::<Value>(&body) else {
        return bad("JSON 형식이 틀렸습니다");
    };
    if path == "/api/watch/config" {
        if let Err(e) = crate::watch::validate(&data) {
            return bad(&e);
        }
        let allowed = crate::telegram::allowed_chats(&app);
        if data
            .get("recipients")
            .and_then(Value::as_array)
            .is_some_and(|r| {
                r.iter()
                    .any(|c| !c.as_i64().is_some_and(|c| allowed.contains(&c)))
            })
        {
            return bad("기존 봇 설정에서 허용한 대화방만 선택하세요");
        }
        return match w.store.update(&data) {
            Ok(c) => {
                w.wake();
                send(StatusCode::OK, json!({"ok": true, "config": c}))
            }
            Err(e) => bad(&e),
        };
    }
    if data != json!({}) {
        return bad("빈 JSON 객체를 보내세요");
    }
    if path == "/api/watch/check" {
        return match w.request_check() {
            Ok(()) => send(StatusCode::ACCEPTED, json!({"ok": true, "queued": true})),
            Err(e) => bad(&e),
        };
    }
    match w.test_send(&app).await {
        Ok(r) => {
            let ok = r["ok"] == true;
            send(
                if ok {
                    StatusCode::OK
                } else {
                    StatusCode::BAD_GATEWAY
                },
                r,
            )
        }
        Err(e) => bad(&e),
    }
}

// ── 위키 ────────────────────────────────────────────────────────────

/// `GET /api/wiki` 판 · `POST /api/wiki` 올리기(올리기 열쇠로만)
async fn wiki_root(
    State(app): S,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    ci: Option<Extension<ConnectInfo<SocketAddr>>>,
    body: Bytes,
) -> Response {
    if method == Method::POST {
        let key = app.wiki.upload_key();
        let h = headers
            .get(header::AUTHORIZATION)
            .map(|v| v.as_bytes())
            .unwrap_or(b"");
        if key.is_empty() || !crate::auth::same(h, format!("Bearer {key}").as_bytes()) {
            return send(
                StatusCode::UNAUTHORIZED,
                json!({"ok": false, "error": "올리기 열쇠가 없거나 틀렸습니다(서버 /config/wiki_upload_token.txt)"}),
            );
        }
        if body.is_empty()
            || body.len() > crate::wiki::MAX_ZIP
            || headers.contains_key(header::TRANSFER_ENCODING)
        {
            return send(
                StatusCode::BAD_REQUEST,
                json!({"ok": false, "error": "묶음이 없거나 너무 큽니다(30MB 까지)"}),
            );
        }
        let (w, from) = (app.wiki.clone(), peer(&ci));
        return match tokio::task::spawn_blocking(move || w.upload(&body, &from)).await {
            Ok(Ok(mut d)) => {
                tracing::info!(
                    "[서버] 위키 {} {} · 글 {}개 ← {}",
                    if d["same"] == true {
                        "같은 내용"
                    } else {
                        "새 판"
                    },
                    d["ver"],
                    d["files"],
                    peer(&ci)
                );
                d["ok"] = true.into();
                send(StatusCode::OK, d)
            }
            Ok(Err(e)) => send(
                StatusCode::BAD_REQUEST,
                json!({"ok": false, "error": e.chars().take(200).collect::<String>()}),
            ),
            Err(_) => send(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"ok": false, "error": "RuntimeError"}),
            ),
        };
    }
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    match app.wiki.current() {
        Some(mut d) => {
            d.insert("ok".into(), true.into());
            send(StatusCode::OK, Value::Object(d))
        }
        None => send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "아직 올린 위키가 없습니다"}),
        ),
    }
}

async fn wiki_zip(State(app): S, headers: HeaderMap, RawQuery(raw): RawQuery) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    let Some(p) = app.wiki.current().and_then(|d| {
        d.get("ver")
            .and_then(Value::as_str)
            .and_then(|v| app.wiki.zip_path(v))
    }) else {
        return send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "아직 올린 위키가 없습니다"}),
        );
    };
    match tokio::fs::read(p).await {
        Ok(b) => bytes(StatusCode::OK, "application/zip", b),
        Err(_) => send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "아직 올린 위키가 없습니다"}),
        ),
    }
}

/// `GET /api/wiki/note?path=` 글 하나 · `POST` 고치기 요청(헤더 토큰)
async fn wiki_note(
    State(app): S,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    ci: Option<Extension<ConnectInfo<SocketAddr>>>,
    body: Bytes,
) -> Response {
    let q = query(&raw);
    if method == Method::GET {
        if !ok_token(&app, &headers, &q) {
            return unauthorized();
        }
        return match app
            .wiki
            .read_note(q.get("path").map(String::as_str).unwrap_or(""))
        {
            Ok(mut v) => {
                v["ok"] = true.into();
                send(StatusCode::OK, v)
            }
            Err(e) => send(
                StatusCode::BAD_REQUEST,
                json!({"ok": false, "error": e.chars().take(200).collect::<String>()}),
            ),
        };
    }
    if method != Method::POST {
        return send(
            StatusCode::METHOD_NOT_ALLOWED,
            json!({"ok": false, "error": "GET · POST 만"}),
        );
    }
    if !header_only(&app, &headers) {
        return unauthorized();
    }
    if body.is_empty()
        || body.len() > 4 * 1024 * 1024
        || headers.contains_key(header::TRANSFER_ENCODING)
    {
        return send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "본문이 없거나 너무 큽니다"}),
        );
    }
    let got = match body_json(&body, 4 * 1024 * 1024) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (w, from) = (app.wiki.clone(), peer(&ci));
    match tokio::task::spawn_blocking(move || w.write_note(&got, &from)).await {
        Ok(Ok(mut d)) => {
            d["ok"] = true.into();
            send(StatusCode::OK, d)
        }
        Ok(Err(crate::wiki::NoteError::Conflict(text, sha))) => send(
            StatusCode::CONFLICT,
            json!({"ok": false, "error": "그 사이 다른 곳에서 고쳤습니다", "conflict": true, "text": text, "sha": sha}),
        ),
        Ok(Err(crate::wiki::NoteError::Bad(e))) => send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": e.chars().take(200).collect::<String>()}),
        ),
        Err(_) => send(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"ok": false, "error": "RuntimeError"}),
        ),
    }
}

/// `POST /api/wiki/admin/login {login, pw}` · `/passwd {login, old, new}`
async fn wiki_admin(
    State(app): S,
    Path(what): Path<String>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if method != Method::POST || !(what == "login" || what == "passwd") {
        return send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "없는 주소"}),
        );
    }
    if !header_only(&app, &headers) {
        return unauthorized();
    }
    if body.is_empty() || body.len() > 4096 || headers.contains_key(header::TRANSFER_ENCODING) {
        return send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "본문이 없거나 너무 큽니다"}),
        );
    }
    let b = match body_json(&body, 4096) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let s = |k: &str| b.get(k).map(crate::jobs::as_text).unwrap_or_default();
    let (login, pw, old, new) = (s("login"), s("pw"), s("old"), s("new"));
    let w = app.wiki.clone();
    let wl = what.clone();
    let r = tokio::task::spawn_blocking(move || {
        if wl == "login" {
            w.login(&login, &pw)
        } else {
            w.change_password(&login, &old, &new)
                .map_err(|e| (false, e))
        }
    })
    .await;
    match r {
        Ok(Ok(mut d)) => {
            tracing::info!("[위키] 관리자 {what} {}", d["login"].as_str().unwrap_or(""));
            d["ok"] = true.into();
            send(StatusCode::OK, d)
        }
        Ok(Err((true, e))) => send(
            StatusCode::TOO_MANY_REQUESTS,
            json!({"ok": false, "error": e}),
        ),
        Ok(Err((false, e))) => send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": e.chars().take(200).collect::<String>()}),
        ),
        Err(_) => send(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"ok": false, "error": "RuntimeError"}),
        ),
    }
}

/// `GET /api/wiki/ai[?id=]` 쓸 수 있나 · 작업 상태, `POST {request, path, who}` → {ok, id}
async fn wiki_ai(
    State(app): S,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    body: Bytes,
) -> Response {
    if !header_only(&app, &headers) {
        return unauthorized();
    }
    if method == Method::GET {
        let q = query(&raw);
        return match q.get("id").filter(|s| !s.is_empty()) {
            None => send(StatusCode::OK, crate::wiki_ai::ready(&app)),
            Some(id) => match crate::wiki_ai::status(&app, id) {
                Ok(mut v) => {
                    v["ok"] = true.into();
                    send(StatusCode::OK, v)
                }
                Err(e) => send(StatusCode::NOT_FOUND, json!({"ok": false, "error": e})),
            },
        };
    }
    if method != Method::POST {
        return send(
            StatusCode::METHOD_NOT_ALLOWED,
            json!({"ok": false, "error": "GET · POST 만"}),
        );
    }
    if body.is_empty() || body.len() > 32 * 1024 || headers.contains_key(header::TRANSFER_ENCODING)
    {
        return send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": "본문이 없거나 너무 큽니다"}),
        );
    }
    let b = match body_json(&body, 32 * 1024) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let s = |k: &str| b.get(k).map(crate::jobs::as_text).unwrap_or_default();
    let who: String = s("who").chars().take(20).collect();
    match crate::wiki_ai::start(&app, &s("request"), &s("path"), &who) {
        Ok(id) => {
            tracing::info!("[위키] AI 편집 {id}");
            send(StatusCode::OK, json!({"ok": true, "id": id}))
        }
        Err(e) => send(
            StatusCode::BAD_REQUEST,
            json!({"ok": false, "error": e.chars().take(300).collect::<String>()}),
        ),
    }
}

/// 웹 입구 — 화면이 `window.pywebview.api.X(…)` 로 부르던 것(`webui/static/web.js`). 본문 = 인자 배열.
/// 답 = {ok: true, v} · {ok: false, err}(PC 앱의 invoke 성공 · 실패와 같은 뜻)
async fn ui_call(
    State(app): S,
    Path(name): Path<String>,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    body: Bytes,
) -> Response {
    if !ok_token(&app, &headers, &query(&raw)) {
        return unauthorized();
    }
    if method != Method::POST {
        return send(
            StatusCode::METHOD_NOT_ALLOWED,
            json!({"ok": false, "error": "POST 만"}),
        );
    }
    let args: Vec<Value> = if body.is_empty() {
        vec![]
    } else {
        match serde_json::from_slice::<Value>(&body) {
            Ok(Value::Array(a)) => a,
            _ => {
                return send(
                    StatusCode::BAD_REQUEST,
                    json!({"ok": false, "error": "본문은 인자 배열(JSON)이어야 합니다"}),
                );
            }
        }
    };
    match crate::ui::call(&app, &name, &args).await {
        Ok(v) => send(StatusCode::OK, json!({"ok": true, "v": v})),
        Err(e) => send(StatusCode::OK, json!({"ok": false, "err": e})),
    }
}

/// 웹 입구 진행 소식 — `?after=N` 다음 것(없으면 지금 번호만). 화면이 1초마다 가져간다
async fn ui_ev(State(app): S, headers: HeaderMap, RawQuery(raw): RawQuery) -> Response {
    let q = query(&raw);
    if !ok_token(&app, &headers, &q) {
        return unauthorized();
    }
    send(
        StatusCode::OK,
        app.ui.events(q.get("after").and_then(|v| v.parse().ok())),
    )
}

/// `/ui/…` — PC 화면 파일(`webui/static` — `GN_WEBUI`). 폴더 밖으로 못 나간다
async fn webui(State(app): S, Path(path): Path<String>) -> Response {
    let rel = std::path::Path::new(&path);
    if rel
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "없는 주소"}),
        );
    }
    match tokio::fs::read(app.conf.webui_dir.join(rel)).await {
        Ok(b) => bytes(StatusCode::OK, mime(&path), b),
        Err(_) => send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "없는 주소"}),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_last_wins() {
        let q = query(&Some("a=1&a=2&b=%ED%95%9C".into()));
        assert_eq!(q["a"], "2");
        assert_eq!(q["b"], "한");
    }

    #[test]
    fn pct_keeps_slash() {
        assert_eq!(pct("20261207_a b/한.png"), "20261207_a%20b/%ED%95%9C.png");
    }
}

#[cfg(test)]
mod serve_tests {
    //! 루프백으로 띄워 부른다 — 바깥 서비스는 부르지 않는다(지도 서버도 루프백 가짜)
    use super::*;

    async fn start(tag: &str, keys: crate::keys::Keys) -> (String, Arc<App>) {
        let c = crate::store::tests::conf(tag);
        std::fs::write(&c.token_file, "test-token-123\n").unwrap();
        let app = App::new(c, keys, tokio::runtime::Handle::current());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let r = router(app.clone());
        tokio::spawn(async move {
            axum::serve(l, r.into_make_service_with_connect_info::<SocketAddr>())
                .await
                .unwrap()
        });
        (format!("http://{addr}"), app)
    }

    async fn get(url: &str, token: bool) -> (u16, Value) {
        let mut rb = reqwest::Client::new().get(url);
        if token {
            rb = rb.bearer_auth("test-token-123");
        }
        let r = rb.send().await.unwrap();
        let st = r.status().as_u16();
        (
            st,
            serde_json::from_slice(&r.bytes().await.unwrap()).unwrap_or(Value::Null),
        )
    }

    /// 웹 입구 — PC 앱 화면이 부르는 이름 그대로(카드 목록은 jaenan-ui), PC 전용은 까닭 글, 진행 소식 번호
    #[tokio::test(flavor = "multi_thread")]
    async fn web_ui_entrance() {
        let (base, _app) = start("ui", crate::keys::Keys::default()).await;
        let call = |name: &str, args: Value, token: bool| {
            let mut rb = reqwest::Client::new()
                .post(format!("{base}/api/ui/{name}"))
                .header("content-type", "application/json")
                .body(args.to_string());
            if token {
                rb = rb.bearer_auth("test-token-123");
            }
            async move {
                let r = rb.send().await.unwrap();
                let st = r.status().as_u16();
                (
                    st,
                    serde_json::from_slice::<Value>(&r.bytes().await.unwrap())
                        .unwrap_or(Value::Null),
                )
            }
        };
        assert_eq!(call("init", json!([]), false).await.0, 401);
        let (st, v) = call("init", json!([]), true).await;
        assert_eq!(st, 200);
        assert_eq!(v["ok"], true);
        assert_eq!(v["v"]["web"], true);
        assert_eq!(v["v"]["server"].as_array().unwrap().len(), 9);
        let (_, v) = call("open_template", json!(["x"]), true).await;
        assert_eq!(v["ok"], false);
        assert!(v["err"].as_str().unwrap().contains("PC 앱"));
        assert_eq!(call("init", json!({"a": 1}), true).await.0, 400);
        // 없는 카드를 걸면 실패 소식이 온다
        let (_, ev0) = get(&format!("{base}/api/ui/ev"), true).await;
        let (_, v) = call("run", json!(["dashboard", "", "202612091200", {}]), true).await;
        let jid = v["v"].as_u64().unwrap();
        let mut got = Value::Null;
        for _ in 0..50 {
            let (_, e) = get(&format!("{base}/api/ui/ev?after={}", ev0["n"]), true).await;
            if let Some(x) = e["ev"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["state"] == "fail")
            {
                got = x.clone();
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert_eq!(got["id"], jid);
        assert!(got["text"].as_str().unwrap().contains("PC 앱"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn health_auth_and_not_ported() {
        let (base, _app) = start("srv", crate::keys::Keys::default()).await;
        let (st, h) = get(&format!("{base}/health"), false).await;
        assert_eq!(st, 200);
        assert_eq!(h["token_set"], true);
        assert_eq!(h["busy"], 0);
        assert_eq!(get(&format!("{base}/api/jobs"), false).await.0, 401);
        assert_eq!(
            get(&format!("{base}/api/jobs?token=wrong"), false).await.0,
            401
        );
        let (st, j) = get(&format!("{base}/api/jobs?token=test-token-123"), false).await;
        assert_eq!(st, 200);
        assert!(j["weather"]["설명"].is_string());
        let (st, r) = get(&format!("{base}/api/run/gif?sample=209901010000"), true).await;
        assert_eq!(st, 500, "{r}"); // 그 시각 저장본 없음
        assert!(r["error"].as_str().unwrap_or("").contains("저장본"));
        assert_eq!(get(&format!("{base}/api/run/nope"), true).await.0, 404);
        assert_eq!(get(&format!("{base}/api/wiki"), true).await.0, 404); // 아직 올린 위키 없음
        let (st, a) = get(&format!("{base}/api/wiki/ai"), true).await;
        assert_eq!(st, 200);
        assert!(a["ok"].is_boolean());
        let (st, w) = get(&format!("{base}/api/watch/status"), true).await;
        assert_eq!(st, 200, "{w}");
        assert_eq!(w["config"]["enabled"], false);
        assert_eq!(
            get(
                &format!("{base}/api/watch/status?token=test-token-123"),
                false
            )
            .await
            .0,
            401
        );
        let (st, p) = get(&format!("{base}/api/progress"), true).await;
        assert_eq!(
            (st, p["running"].clone(), p["ok"].clone()),
            (200, json!(false), json!(true))
        );
        assert_eq!(
            get(&format!("{base}/files/../../etc/passwd"), true).await.0,
            404
        );
        assert_eq!(get(&format!("{base}/nothing"), true).await.0, 404);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn settings_put_get() {
        let (base, _app) = start("srvset", crate::keys::Keys::default()).await;
        let c = reqwest::Client::new();
        let r = c
            .put(format!("{base}/api/settings"))
            .bearer_auth("test-token-123")
            .body(r#"{"launcher": {"alert_compact": true}}"#)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
        let r = c
            .put(format!("{base}/api/settings"))
            .bearer_auth("test-token-123")
            .body("[1]")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 400);
        let (st, s) = get(&format!("{base}/api/settings"), true).await;
        assert_eq!(st, 200);
        assert_eq!(s["launcher"]["alert_compact"], true);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn data_source_put_get_and_check() {
        // 가짜 지도 서버 — 열쇠가 맞으면 특보 원자료, 틀리면 401
        let fake = Router::new().route(
            "/api/alerts/raw",
            axum::routing::get(|h: HeaderMap| async move {
                if h.get("x-gn-key").map(|v| v.as_bytes()) != Some(b"gk") {
                    return send(StatusCode::UNAUTHORIZED, json!({}));
                }
                (StatusCode::OK, "RAW").into_response()
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gn = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
        let (base, app) = start(
            "srvds",
            crate::keys::Keys::from_pairs(&[("GN_URL", &gn), ("GN_API_KEY", "gk")]),
        )
        .await;
        let (_, h) = get(&format!("{base}/health"), false).await;
        assert_eq!(h["data_source"]["mode"], "auto");
        assert_eq!(h["data_source"]["server"]["ready"], true);
        assert!(h["data_source"]["server"].get("key").is_none()); // 열쇠 값은 싣지 않는다
        assert_eq!(get(&format!("{base}/api/data-source"), false).await.0, 401);
        let c = reqwest::Client::new();
        let put = |body: &'static str| {
            c.put(format!("{base}/api/data-source"))
                .bearer_auth("test-token-123")
                .body(body)
                .send()
        };
        assert_eq!(
            put(r#"{"mode": "x"}"#).await.unwrap().status().as_u16(),
            400
        );
        let r = put(r#"{"mode": "server"}"#).await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        assert_eq!(app.net.mode().0, DataSource::ServerOnly);
        let saved = crate::store::read_json(&app.conf.launcher_prefs);
        assert_eq!(
            (saved["data_source"].as_str(), saved["kma_first"].as_str()),
            (Some("server"), Some("server"))
        );
        // PC 가 특보 옵션을 보내도 서버의 자료 받는 곳은 남는다
        let r = c
            .put(format!("{base}/api/settings"))
            .bearer_auth("test-token-123")
            .body(r#"{"launcher": {"alert_compact": true, "data_source": "kma"}}"#)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
        assert_eq!(
            crate::store::read_json(&app.conf.launcher_prefs)["data_source"],
            "server"
        );
        let (st, d) = get(&format!("{base}/api/data-source"), true).await;
        assert_eq!((st, d["mode"].as_str()), (200, Some("server")));
        assert_eq!(d["modes"].as_array().map(Vec::len), Some(3));
        // 연결 확인 — 서버는 열쇠 받음, 기상청은 이 서버에 키가 없다(바깥에는 부르지 않는다)
        let r = c
            .post(format!("{base}/api/data-source/check"))
            .bearer_auth("test-token-123")
            .send()
            .await
            .unwrap();
        let v: Value = serde_json::from_slice(&r.bytes().await.unwrap()).unwrap();
        assert_eq!(v["server"]["ok"], true, "{v}");
        let (ok, msg) = (&v["kma"]["ok"], v["kma"]["msg"].as_str().unwrap());
        if VIA_SERVER {
            assert!(ok.is_null() && msg.contains(VIA_SERVER_NOTE), "{v}"); // 당분간 기상청은 부르지 않는다
        } else {
            assert!(ok == false && msg.contains("ORG_API_KEY"), "{v}");
        }
        // 서버만 — 중계도 기상청에 직접 묻지 않는다(가짜 지도 서버에는 pass 길이 없다)
        let (st, e) = get(
            &format!("{base}/api/kma/api/typ01/url/fct_afs_dl.php?reg="),
            true,
        )
        .await;
        assert_eq!(st, 502, "{e}");
        let why = if VIA_SERVER {
            VIA_SERVER_NOTE
        } else {
            "서버만"
        };
        assert!(e["error"].as_str().unwrap().contains(why), "{e}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn river_from_fake_monitor() {
        // 가짜 지도 서버 — 열쇠가 맞을 때만 답한다
        let fake = Router::new().route(
            "/api/river",
            axum::routing::get(|h: HeaderMap| async move {
                if h.get("x-gn-key").map(|v| v.as_bytes()) != Some(b"gk") {
                    return send(StatusCode::FORBIDDEN, json!({}));
                }
                let t = chrono::Local::now().format("%Y%m%d%H%M").to_string();
                send(StatusCode::OK, json!({"rows": [{"kind": "wl", "name": "창녕군(적포교)", "v": 2.5, "t": t, "thr": [1, 2, 3, 4]}]}))
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gn = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
        let (base, _app) = start(
            "srvriver",
            crate::keys::Keys::from_pairs(&[("GN_URL", &gn), ("GN_API_KEY", "gk")]),
        )
        .await;
        let (st, r) = get(&format!("{base}/api/river?names=적포교"), true).await;
        assert_eq!(st, 200, "{r}");
        assert_eq!(r["rows"][0]["st"], "주의");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn kma_relay_goes_through_monitor() {
        let fake = Router::new().route(
            "/api/kma/pass",
            axum::routing::get(|q: RawQuery| async move {
                let q = q.0.unwrap_or_default();
                assert!(
                    !q.to_lowercase().contains("authkey") && !q.contains("token"),
                    "{q}"
                );
                (
                    [(header::CONTENT_TYPE, "text/plain;charset=EUC-KR")],
                    format!("PASSED {q}"),
                )
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gn = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
        let (base, _app) = start(
            "srvkma",
            crate::keys::Keys::from_pairs(&[("GN_URL", &gn), ("GN_API_KEY", "gk")]),
        )
        .await;
        let r = reqwest::Client::new()
            .get(format!(
                "{base}/api/kma/api/typ01/url/x.php?a=1&authKey=zz&token=test-token-123"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(
            r.headers()[header::CONTENT_TYPE],
            "text/plain;charset=EUC-KR"
        );
        let t = r.text().await.unwrap();
        assert!(
            t.starts_with("PASSED path=%2Fapi%2Ftyp01%2Furl%2Fx.php&a=1"),
            "{t}"
        );
        assert_eq!(
            get(&format!("{base}/api/kma/etc/passwd"), true).await.0,
            400
        );
    }

    /// 중계 — 지도 서버가 받아 둔 매분 AWS 원문이 있으면 그것(대신 받기를 부르지 않는다) · 대신 받기가 기상청 실패면 표시를 붙여 넘긴다
    #[tokio::test(flavor = "multi_thread")]
    async fn kma_relay_uses_stored_first() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static PASS: AtomicUsize = AtomicUsize::new(0);
        let fake = Router::new()
            .route(
                "/api/kma/raw",
                axum::routing::get(|q: RawQuery| async move {
                    let q = q.0.unwrap_or_default();
                    if q.contains("nph-aws2_min") {
                        (StatusCode::OK, format!("STORED {q}")).into_response()
                    } else {
                        (StatusCode::NOT_FOUND, "보관하지 않는 자료").into_response()
                    }
                }),
            )
            .route(
                "/api/kma/pass",
                axum::routing::get(|| async {
                    PASS.fetch_add(1, Ordering::SeqCst);
                    (StatusCode::BAD_GATEWAY, [("X-GN-Kma-Fail", "1")], "kma 502")
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gn = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
        let (base, _app) = start(
            "srvkmast",
            crate::keys::Keys::from_pairs(&[("GN_URL", &gn), ("GN_API_KEY", "gk")]),
        )
        .await;
        let c = reqwest::Client::new();
        let r = c
            .get(format!("{base}/api/kma/api/typ01/cgi-bin/url/nph-aws2_min?tm2=202612121300&stn=0&disp=0&help=0&authKey=zz&token=test-token-123"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        assert!(r.text().await.unwrap().starts_with("STORED"));
        assert_eq!(
            PASS.load(Ordering::SeqCst),
            0,
            "받아 둔 것이 있으면 기상청에 묻지 않는다"
        );
        // 받아 두지 않는 자료 — 대신 받기로, 기상청 실패는 X-GN-Kma-Fail 을 붙여
        let r = c
            .get(format!(
                "{base}/api/kma/api/typ01/url/fct_afs_dl.php?reg=&token=test-token-123"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 502);
        assert!(r.headers().contains_key("X-GN-Kma-Fail"));
        assert_eq!(PASS.load(Ordering::SeqCst), 1);
    }

    /// 중계 — 기한 지난 답의 머리(X-GN-Got-At)를 넘기고, 새 앱(X-GN-Strict)에는 옛 특보를 주지 않는다(옛 앱에는 지금처럼).
    /// 지도 서버가 멈췄으면 이 서버 키로 — 이 시험엔 키가 없어 '키 없음'으로 드러난다(바깥에 안 나간다)
    #[tokio::test(flavor = "multi_thread")]
    async fn kma_relay_old_answers_and_dead_monitor() {
        let fake = Router::new()
            .route(
                "/api/alerts/raw",
                axum::routing::get(|| async { ([("X-GN-Got-At", "2026-12-26T18:40")], "OLD") }),
            )
            .route(
                "/api/kma/pass",
                axum::routing::get(|h: HeaderMap, q: RawQuery| async move {
                    if q.0.unwrap_or_default().contains("wrn_now") {
                        assert!(h.contains_key("x-gn-strict"));
                        return (StatusCode::BAD_GATEWAY, [("X-GN-Kma-Fail", "1")], "x")
                            .into_response();
                    }
                    ([("X-GN-Got-At", "2026-12-26T18:40")], "OLD").into_response()
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gn = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
        let ask = |base: String, p: &'static str, strict: bool| async move {
            let mut rb = reqwest::Client::new()
                .get(format!("{base}/api/kma/api/typ01/url/{p}"))
                .bearer_auth("test-token-123");
            if strict {
                rb = rb.header("X-GN-Strict", "1");
            }
            let r = rb.send().await.unwrap();
            let at = r
                .headers()
                .get("x-gn-got-at")
                .map(|v| v.to_str().unwrap().to_string());
            (r.status().as_u16(), at, r.text().await.unwrap())
        };
        let (base, _app) = start(
            "srvkmaold",
            crate::keys::Keys::from_pairs(&[("GN_URL", &gn), ("GN_API_KEY", "gk")]),
        )
        .await;
        let at = Some("2026-12-26T18:40".to_string());
        let wrn = "wrn_now_data.php?fe=f&tm=&disp=0&help=0";
        assert_eq!(
            ask(base.clone(), wrn, false).await,
            (200, at.clone(), "OLD".to_string())
        );
        assert_eq!(ask(base.clone(), wrn, true).await.0, 502);
        assert_eq!(ask(base, "fct_afs_dl.php?reg=", true).await.1, at);
        let dead = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            format!("http://{}", l.local_addr().unwrap())
        };
        let (base, app) = start(
            "srvkmadead",
            crate::keys::Keys::from_pairs(&[("GN_URL", &dead), ("GN_API_KEY", "gk")]),
        )
        .await;
        let (st, _, t) = ask(base, "fct_afs_dl.php?reg=", true).await;
        assert!(st == 502 && t.contains("지도 서버가 멈췄고"), "{t}");
        assert!(app.net.health.dead());
    }
}

/// 배포 거울(src/release.rs) — 공개 배포 저장소와 같은 파일이라 열쇠 없이. 행망 PC 의 업데이트 · [런처 열기]가 먼저 부른다
async fn release_file(State(app): S, Path(p): Path<String>) -> Response {
    if !crate::release::safe_rel(&p) {
        return send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "없는 주소"}),
        );
    }
    match tokio::fs::read(crate::release::dir(&app.conf.config).join(&p)).await {
        Ok(b) => bytes(StatusCode::OK, crate::release::ctype(&p), b),
        Err(_) => send(
            StatusCode::NOT_FOUND,
            json!({"ok": false, "error": "아직 받아 두지 않은 파일"}),
        ),
    }
}

/// 실제 홈페이지에서 받아 보기(손으로만 — 바깥에 묻는다) — cargo test -p gn-report-server daily_src_real -- --ignored
#[cfg(test)]
mod daily_src_real {
    #[tokio::test]
    #[ignore]
    async fn daily_src_real() {
        use jaenan_reports::web::{Src, fetch};
        let c = reqwest::Client::builder()
            .http1_ignore_invalid_headers_in_responses(true)
            .build()
            .unwrap();
        for (src, day) in [(Src::Fire, (2026, 12, 12)), (Src::Mois, (2026, 12, 11))] {
            let d = chrono::NaiveDate::from_ymd_opt(day.0, day.1, day.2).unwrap();
            let c = c.clone();
            let (n, b) = fetch(src, d, |u: String| {
                let c = c.clone();
                async move {
                    let r = c
                        .get(&u)
                        .header("user-agent", "Mozilla/5.0")
                        .send()
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok(r.bytes().await.map_err(|e| e.to_string())?.to_vec())
                }
            })
            .await
            .unwrap();
            println!("{src:?} {n} {}", b.len());
            assert!(b.starts_with(b"PK"));
        }
    }
}
