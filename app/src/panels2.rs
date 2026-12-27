//! 설정 판 둘째 묶음 — 연결 프로그램(set_connect) · 긴급보고서(opt_emergency) · 대시보드(opt_dashboard).
//! 파이썬 `webui/panels/<판>.py` 와 같은 이름 · 같은 답. 1단계(서버에 맡기는 앱)에 맞춘 것:
//! - 연결 프로그램: 서버 주소 · 동기화 · 텔레그램 봇 설정은 그대로, 대시보드 · 스방 폴더는 값만 남긴다(이 앱은 그 프로그램을 띄우지 않는다)
//! - 긴급보고서: 설정은 같은 `emergency_prefs.json` 에 같은 검증으로, 실행은 서버 작업(report · forecast · rain · combo · gif)으로
//! - 대시보드: 늘 '기상 서버만'(이 앱은 지도 프로그램을 띄우지 않는다) — 서버 대시보드를 연다

use crate::{home, panels, server};
use chrono::{Local, NaiveDateTime};
use jaenan_core::source::{VIA_SERVER, VIA_SERVER_NOTE};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    LazyLock, Mutex,
    atomic::{AtomicBool, Ordering},
};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use jaenan_ui::opts::SCHEMA;

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}
fn b(v: &Value) -> bool {
    match v {
        Value::Bool(x) => *x,
        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(t) => matches!(
            t.trim().to_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        _ => false,
    }
}

pub async fn call(
    app: &AppHandle,
    ns: &str,
    f: &str,
    a: &[Value],
) -> Option<Result<Value, String>> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(Value::Null);
    Some(match (ns, f) {
        // ── 연결 프로그램 ──
        ("set_connect", "읽기") => Ok(connect_read()),
        ("set_connect", "저장") => connect_save(&arg(0)),
        ("set_connect", "대시보드확인") => Ok(dir_check(&s(&arg(0)), "대시보드")),
        ("set_connect", "위키확인") => Ok(crate::wiki::dir_check(&s(&arg(0)))),
        ("set_connect", "스방확인") => Ok(dir_check(&s(&arg(0)), "스방")),
        ("set_connect", "대시보드자동" | "스방자동") => Ok(json!("")),
        ("set_connect", "찾기시작") => Ok(json!(find_start(&s(&arg(0))))),
        ("set_connect", "상대로") => Ok(json!(relative(&s(&arg(0))))),
        ("set_connect", "서버확인") => Ok(server_check(&s(&arg(0))).await),
        ("set_connect", "서버보내기") => Ok(send_settings(&s(&arg(0)), None).await),
        ("set_connect", "서버받기") => Ok(receive_settings(&s(&arg(0))).await),
        ("set_connect", "봇읽기") => Ok(bot_read()),
        ("set_connect", "봇상태") => Ok(bot_status(&s(&arg(0))).await),
        ("set_connect", "봇저장") => bot_save(&arg(0), &s(&arg(1))).await,
        ("set_connect", "도움말") => Ok(
            json!({"text": SCHEMA["bot_help"], "token_cmd": SCHEMA["bot_token_cmd"], "update_cmd": SCHEMA["bot_update_cmd"]}),
        ),
        // ── 긴급보고서 ──
        ("opt_emergency", "읽기") => Ok(em_read()),
        ("opt_emergency", "요약") => Ok(json!(em_summary(&em_prefs()))),
        ("opt_emergency", "저장") => em_save(&arg(0)).await.map(Value::String),
        ("opt_emergency", "장수") => Ok(json!(gif_count(&arg(0)))),
        ("opt_emergency", "소스계열") => Ok(json!(if s(&arg(0)).starts_with("vsrt") {
            "vsrt"
        } else {
            "qpf"
        })),
        ("opt_emergency", "기본시각") => Ok(json!(
            (Local::now() - chrono::Duration::hours(6))
                .format("%Y-%m-%d %H:00")
                .to_string()
        )),
        ("opt_emergency", "지도") => {
            Err("Rust 판 1단계에는 아직 없습니다 — 크롭 범위 지도(그림은 4단계)".into())
        }
        ("opt_emergency", "실행") => em_run(app, &s(&arg(0)), arg(1)).await,
        ("opt_emergency", "작업") => em_job(&s(&arg(0))),
        ("opt_emergency", "파일열기") => em_open(app, &s(&arg(0))),
        // ── 대시보드 ──
        ("opt_dashboard", "읽기") => Ok(
            json!({"kma": dash_kma(), "via": VIA_SERVER.then_some(VIA_SERVER_NOTE), "bangjae": false, "server": dash_url(), "state": dash_state(),
                   "auto": dash_flag_or("dash_open", false), "fallback": dash_flag("dash_fallback")}),
        ),
        // [런처 열기] — 이 PC 에서 대시보드를 띄운다(dashlocal.rs). arg0 = 자료 받는 곳(kma · server), 비면 저장된 것
        ("opt_dashboard", "런처열기") => {
            let mode = match s(&arg(0)).as_str() {
                m @ ("kma" | "server") => m.to_string(),
                _ => dash_kma(),
            };
            open_by_hand(app, &mode).await
        }
        ("opt_dashboard", "런처끄기") => {
            if let Some(w) = app.get_webview_window(DASH_WIN) {
                let _ = w.close();
            }
            crate::dashlocal::stop();
            crate::dashlocal::why("");
            Ok(dash_state())
        }
        ("opt_dashboard", "상태") => Ok(dash_state()),
        ("opt_dashboard", "자료위치") => {
            tauri::async_runtime::spawn_blocking(crate::dashlocal::store)
                .await
                .map_err(|e| e.to_string())
        }
        ("opt_dashboard", "자료폴더") => dash_store_dir(app),
        ("opt_dashboard", "자료비우기") => dash_clear(app).await,
        ("opt_dashboard", "연결확인") => Ok(json!(dash_alive(&s(&arg(0))).await)),
        ("opt_dashboard", "저장") => {
            dash_save(&s(&arg(0)), &s(&arg(2)), arg(3).as_bool(), arg(4).as_bool())
        }
        ("opt_dashboard", "켜기" | "확인하기") => Ok(dash_on().await),
        ("opt_dashboard", "끄기") => {
            *DASH.lock().unwrap() = DashState::default();
            Ok(dash_state())
        }
        ("opt_dashboard", "열기") => Ok(dash_open(app, &s(&arg(0))).await),
        ("opt_dashboard", "폴더쓰기") => {
            Err("이 앱은 이 PC 지도 프로그램을 띄우지 않습니다 — 서버 대시보드를 씁니다".into())
        }
        // ── 감시모드 — 보기만(서버 감시 상태). 켜고 끄기 · 설정은 서버 /watch 화면에서. PC 감시는 5단계 ──
        ("opt_watch", "읽기") => Ok(watch_read().await),
        ("opt_watch", "상태" | "지금조회") => Ok(watch_state().await.1),
        ("opt_watch", "텔레그램상태") => {
            Ok(json!({"text": "알림은 서버 감시가 보냅니다(보기만)", "ok": true}))
        }
        ("opt_watch", "카톡방들") => Ok(json!([])),
        ("opt_watch", "소리") => Ok(json!(true)),
        ("opt_watch", "알림답") => Ok(json!(false)),
        // 켜고 끄기만 서버에 바로(사용자 2026-12-14 — 감시가 안 꺼져 기상청 호출이 많다). 기준 바꾸기는 서버 /watch 화면
        ("opt_watch", "켜기") => match watch_enable(arg(0).as_bool().unwrap_or(false)).await {
            Ok(()) => Ok(watch_state().await.1),
            Err(e) => Err(e),
        },
        ("opt_watch", "저장" | "텔레그램시험") => Err(WATCH_RO.into()),
        _ => return None,
    })
}

// ═══ 연결 프로그램 ══════════════════════════════════════════════════════

fn connect_read() -> Value {
    let p = panels::prefs();
    let get = |k: &str, d: &Value| {
        p.get(k)
            .filter(|v| !s(v).is_empty())
            .cloned()
            .unwrap_or(d.clone())
    };
    let last = LAST_SEND.lock().unwrap().clone();
    json!({
        "dash": get("dashboard_dir", &SCHEMA["dashboard_default"]),
        "bj": get("bangjae_dir", &SCHEMA["bangjae_default"]),
        "srv": get("weather_server_url", &SCHEMA["server_default"]),
        // 옛 두 칸 '데이터 받는 곳' — 설정 › 자료 받는 곳(data_source)과 같은 값을 보인다(기상청 직접만 = API 직접)
        "via": VIA_SERVER.then_some(VIA_SERVER_NOTE),
        "route": if jaenan_core::source::DataSource::from_prefs(&p) == jaenan_core::source::DataSource::KmaOnly { "kma" } else { "server" },
        "engine": "rhwp",
        "rhwp": [true, "Rust 판은 보고서를 서버에서 만듭니다(이 칸은 파이썬 판 몫)"],
        "local_report": p.get("dash_local_report").map(b).unwrap_or(true),
        "sync": p.get("weather_server_sync").map(b).unwrap_or(true),
        "last": last.map(|(ok, m)| json!([ok, format!("마지막 자동 보내기 — {m}")])),
        "wiki_src": crate::wiki::source(&p), // 정하지 않았으면 위키가 실제로 쓰는 쪽(폴더가 있으면 폴더)
        "wiki_dir": get("wiki_dir", &SCHEMA["wiki_default"]),
        "wiki_local": crate::wiki::local_meta(),
    })
}

fn connect_save(v: &Value) -> Result<Value, String> {
    let or = |x: &Value, d: &Value| {
        let t = s(x).trim().to_string();
        if t.is_empty() { d.clone() } else { json!(t) }
    };
    let mut ch = Map::new();
    ch.insert(
        "dashboard_dir".into(),
        or(&v["dash"], &SCHEMA["dashboard_default"]),
    );
    ch.insert(
        "bangjae_dir".into(),
        or(&v["bj"], &SCHEMA["bangjae_default"]),
    );
    ch.insert(
        "weather_server_url".into(),
        or(&v["srv"], &SCHEMA["server_default"]),
    );
    ch.insert("weather_server_sync".into(), json!(b(&v["sync"])));
    // 옛 두 칸으로 바꾸면 자료 받는 곳도 따라간다 — 'API 직접' = 기상청 직접만, '서버' = (기상청 직접만이었으면) 서버 먼저, 아니면 그대로
    {
        use jaenan_core::source::DataSource;
        let now = DataSource::from_prefs(&panels::prefs());
        let m = match (s(&v["route"]) == "kma", now) {
            (true, _) => DataSource::KmaOnly,
            (false, DataSource::KmaOnly) => DataSource::Auto,
            (false, m) => m,
        };
        ch.extend(m.to_prefs());
    }
    // 보고서 엔진 · 대시보드 보고서는 파이썬 판 몫 — 화면이 보낸 값을 그대로 둔다(파이썬 판이 같은 파일을 읽는다)
    ch.insert(
        "report_engine".into(),
        json!(if s(&v["engine"]) == "pyhwpx" {
            "pyhwpx"
        } else {
            "rhwp"
        }),
    );
    ch.insert(
        "dash_local_report".into(),
        json!(v.get("local_report").map(b).unwrap_or(true)),
    );
    if matches!(s(&v["wiki_src"]).as_str(), "server" | "folder") {
        ch.insert("wiki_src".into(), v["wiki_src"].clone());
    }
    if !s(&v["wiki_dir"]).trim().is_empty() {
        ch.insert("wiki_dir".into(), json!(s(&v["wiki_dir"]).trim()));
    }
    panels::save(ch)?;
    Ok(json!(true))
}

/// 상대경로(이 프로그램 폴더 기준) → 절대경로
fn resolve(v: &str) -> PathBuf {
    let p = PathBuf::from(v.trim());
    if p.is_absolute() {
        p
    } else {
        home::root().join(p)
    }
}
fn dir_check(v: &str, what: &str) -> Value {
    let p = resolve(v);
    let ok = p.is_dir();
    json!({"path": p, "ok": ok, "why": if ok { format!("{what} 폴더가 있습니다(이 앱은 그 프로그램을 띄우지 않고 값만 남깁니다)") } else { "폴더가 없습니다".into() }, "warn": ""})
}
fn find_start(v: &str) -> String {
    let p = resolve(v);
    if p.is_dir() {
        p
    } else {
        home::root()
            .parent()
            .map(|x| x.to_path_buf())
            .unwrap_or_default()
    }
    .to_string_lossy()
    .into_owned()
}
/// 고른 절대경로 → 이 프로그램 폴더 기준 상대경로(같은 드라이브 · 부모 아래일 때)
fn relative(v: &str) -> String {
    let p = PathBuf::from(v);
    let root = home::root();
    if let Ok(r) = p.strip_prefix(&root) {
        return r.to_string_lossy().into_owned();
    }
    if let Some(parent) = root.parent()
        && let Ok(r) = p.strip_prefix(parent)
    {
        return PathBuf::from("..").join(r).to_string_lossy().into_owned();
    }
    v.to_string()
}

// ── 기상 서버(server_sync) ──

static LAST_SEND: LazyLock<Mutex<Option<(bool, String)>>> = LazyLock::new(|| Mutex::new(None));
static LAST_PRINT: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new(String::new()));

fn url_or_default(u: &str) -> String {
    let u = u.trim().trim_end_matches('/');
    if u.is_empty() {
        home::server_url()
    } else {
        u.to_string()
    }
}

async fn call_server(
    method: reqwest::Method,
    url: &str,
    path: &str,
    body: Option<&Value>,
    secs: u64,
) -> Result<(u16, Value), String> {
    let t = home::key("WEATHER_SERVER_TOKEN");
    let mut rb = server::client(secs).request(method, format!("{url}{path}"));
    if !t.is_empty() {
        rb = rb.bearer_auth(t.trim());
    }
    if let Some(b) = body {
        rb = rb.json(b);
    }
    let r = rb.send().await.map_err(|e| {
        if e.is_timeout() { "서버가 답하지 않습니다(시간 초과)".to_string() } else { "서버에 닿지 않습니다 — 주소를 확인하세요(집 안이면 Tailscale, 바깥 주소면 이 PC 의 프록시 · 방화벽)".to_string() }
    })?;
    let code = r.status().as_u16();
    let j = r.json::<Value>().await.unwrap_or(json!({}));
    Ok((code, j))
}

async fn server_check(u: &str) -> Value {
    let url = url_or_default(u);
    let (c, h) = match call_server(reqwest::Method::GET, &url, "/health", None, 5).await {
        Ok(x) => x,
        Err(e) => return json!([false, e]),
    };
    if c != 200 || h["ok"] != json!(true) {
        return json!([
            false,
            format!("응답이 이상합니다(HTTP {c}) — 기상 서버 주소가 맞나요")
        ]);
    }
    let ver = s(&h["version"]);
    if home::key("WEATHER_SERVER_TOKEN").is_empty() {
        return json!([
            false,
            format!(
                "서버는 떠 있습니다(판 {ver}) — 토큰이 비었습니다([API 키] 탭 '기상 서버 토큰')"
            )
        ]);
    }
    match call_server(reqwest::Method::GET, &url, "/api/settings", None, 5).await {
        Ok((401, _)) => json!([
            false,
            format!("서버는 떠 있지만 토큰이 틀렸습니다(판 {ver})")
        ]),
        Ok((200, st)) => {
            let at = st["meta"]["updated"]
                .as_str()
                .unwrap_or("아직 받은 적 없음")
                .to_string();
            json!([true, format!("연결됨 · 판 {ver} · 서버 설정 {at}")])
        }
        Ok((c2, _)) => json!([false, format!("설정을 읽지 못했습니다(HTTP {c2})")]),
        Err(e) => json!([false, e]),
    }
}

/// 서버로 보낼 것 — 긴급보고서 설정 · 특보 옵션(런처키) · 봇 설정. 파이썬 server_sync.보낼것 과 같은 꼴.
/// ⚠️ 서버는 받은 묶음으로 **통째로 덮어쓴다**(server/settings.쓰기). 그래서 이 PC 에 없는 것은 보내지 않는다:
/// 긴급보고서 설정 파일이 없거나 비었으면 emergency 를 빼고, 특보 옵션은 기본값이 아니라 이 PC 가 저장한 것만
/// (빈 PC 가 서버 설정을 지우던 길 — Rust 판에서 막음, 2026-11-26).
fn payload(bot: Option<&Value>) -> Value {
    let mut em = home::emergency_prefs();
    for k in ["preset", "preset_dt", "_run"] {
        em.remove(k);
    }
    let p = home::prefs();
    let la: Map<String, Value> = SCHEMA["sync_keys"]
        .as_array()
        .into_iter()
        .flatten()
        .map(s)
        .filter_map(|k| p.get(&k).map(|v| (k, v.clone())))
        .collect();
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "rust-app".into());
    let mut d = json!({"from": host});
    if !em.is_empty() {
        d["emergency"] = json!(em);
    }
    if !la.is_empty() {
        d["launcher"] = json!(la);
    }
    if let Some(bt) = bot
        .cloned()
        .or_else(|| home::prefs().get("bot").cloned())
        .filter(|x| x.is_object())
    {
        d["bot"] = bt;
    }
    d
}

async fn send_settings(u: &str, bot: Option<&Value>) -> Value {
    if home::key("WEATHER_SERVER_TOKEN").is_empty() {
        return json!([false, "토큰이 비었습니다([API 키] '기상 서버 토큰')"]);
    }
    let d = payload(bot);
    if d.get("emergency").is_none() && d.get("launcher").is_none() && d.get("bot").is_none() {
        return json!([
            false,
            "보낼 설정이 없습니다 — 이 PC 에서 긴급보고서 · 특보 옵션을 저장한 뒤에 보냅니다(빈 설정으로 서버를 덮지 않게)"
        ]);
    }
    match call_server(
        reqwest::Method::PUT,
        &url_or_default(u),
        "/api/settings",
        Some(&d),
        10,
    )
    .await
    {
        Ok((200, r)) if r["ok"] == json!(true) => {
            *LAST_PRINT.lock().unwrap() = fingerprint(&d);
            let sv = &r["saved"];
            let bot = if sv.get("bot").is_some() {
                format!(" · 봇 허용 대화방 {}곳", s(&sv["bot"]))
            } else {
                String::new()
            };
            json!([
                true,
                format!(
                    "보냄 · 긴급보고서 설정 {}개 · 특보 옵션 {}개{bot} (서버 판 {})",
                    sv["emergency"].as_i64().unwrap_or(0),
                    sv["launcher"].as_i64().unwrap_or(0),
                    s(&r["version"])
                )
            ])
        }
        Ok((401, _)) => json!([false, "토큰이 틀렸습니다"]),
        Ok((c, r)) => json!([
            false,
            format!("서버가 받지 않았습니다(HTTP {c}): {}", s(&r["error"]))
        ]),
        Err(e) => json!([false, e]),
    }
}

fn fingerprint(d: &Value) -> String {
    json!([d["emergency"], d["launcher"], d["bot"]]).to_string()
}

/// 설정을 저장한 뒤 — 자동 보내기가 켜 있고 토큰이 있고 지난번과 다르면 뒤에서 보낸다(파이썬 server_sync.자동보내기)
pub fn auto_send() {
    let p = home::prefs();
    if !p.get("weather_server_sync").map(b).unwrap_or(true)
        || home::key("WEATHER_SERVER_TOKEN").is_empty()
    {
        return;
    }
    if fingerprint(&payload(None)) == *LAST_PRINT.lock().unwrap() {
        return;
    }
    tauri::async_runtime::spawn(async {
        let r = send_settings("", None).await;
        *LAST_SEND.lock().unwrap() = Some((r[0] == json!(true), s(&r[1])));
    });
}

async fn receive_settings(u: &str) -> Value {
    let r = match call_server(
        reqwest::Method::GET,
        &url_or_default(u),
        "/api/settings",
        None,
        10,
    )
    .await
    {
        Ok((200, r)) => r,
        Ok((401, _)) => return json!([false, "토큰이 틀렸습니다"]),
        Ok((c, _)) => return json!([false, format!("HTTP {c}")]),
        Err(e) => return json!([false, e]),
    };
    let em = r["emergency"].as_object().cloned().unwrap_or_default();
    // launcher 는 런처키만 — 서버가 다른 키를 주어도 이 PC 설정을 아무렇게나 바꾸지 않게
    let keys: Vec<String> = SCHEMA["sync_keys"]
        .as_array()
        .into_iter()
        .flatten()
        .map(s)
        .collect();
    let la: Map<String, Value> = r["launcher"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| keys.contains(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if em.is_empty() && la.is_empty() {
        return json!([false, "서버에 받은 설정이 없습니다"]);
    }
    if !em.is_empty()
        && let Err(e) = em_write(em.clone())
    {
        return json!([false, e]);
    }
    let n_la = la.len();
    if let Err(e) = panels::save(la) {
        return json!([false, e]);
    }
    *LAST_PRINT.lock().unwrap() = fingerprint(&payload(None)); // 받은 것을 되돌려 보내지 않게
    json!([
        true,
        format!(
            "받음 · 서버 설정 {} · 긴급보고서 설정 {}개 · 특보 옵션 {n_la}개 덮어씀",
            r["meta"]["updated"].as_str().unwrap_or("(빈 설정)"),
            em.len()
        )
    ])
}

// ── 텔레그램 봇(서버 명령어 설정) ──

fn bot_read() -> Value {
    let bt = home::prefs().get("bot").cloned().unwrap_or(json!({}));
    let allowed: Vec<i64> = bt["allowed_chats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| s(x).parse().ok())
        .collect();
    let cmds = &bt["commands"];
    let list: Vec<Value> = SCHEMA["bot_commands"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let (k, ko0, en0, desc) = (s(&c[0]), s(&c[1]), s(&c[2]), s(&c[4]));
            let mine = &cmds[&k];
            let more = match &mine["more"] {
                Value::Array(a) => a.iter().map(s).collect::<Vec<_>>().join(", "),
                x => s(x),
            };
            json!({"key": k, "on": k == "help" || mine.get("on").map(b).unwrap_or(true),
                   "ko": if s(&mine["ko"]).is_empty() { ko0.clone() } else { s(&mine["ko"]) },
                   "en": if s(&mine["en"]).is_empty() { en0.clone() } else { s(&mine["en"]) },
                   "more": more, "desc": desc, "ko0": ko0, "en0": en0})
        })
        .collect();
    let send_as = s(&bt["send_as"]);
    json!({"allowed": allowed, "names": bt["names"].as_object().cloned().unwrap_or_default(), "commands": list,
           "forecast_hours": if s(&bt["forecast_hours"]).is_empty() { "3".into() } else { s(&bt["forecast_hours"]) },
           "combo_pages": if s(&bt["combo_pages"]).is_empty() { "1".into() } else { s(&bt["combo_pages"]) },
           "combo_theme": s(&bt["combo_theme"]), "alert_wrn": s(&bt["alert_wrn"]),
           "send_as": if matches!(send_as.as_str(), "file" | "preview" | "both") { send_as } else { "file".into() }})
}

async fn bot_status(u: &str) -> Value {
    match call_server(
        reqwest::Method::GET,
        &url_or_default(u),
        "/api/bot",
        None,
        6,
    )
    .await
    {
        Ok((200, r)) => {
            let msg = if s(&r["receiver_mode"]) == "relay" {
                format!(
                    "Hermes 외부 수신 · .명령 → 기상 서버 · {}",
                    if r["relay_ready"] == json!(true) {
                        "명령 전달 준비됨"
                    } else {
                        "토큰·서버 상태 확인 필요"
                    }
                )
            } else if r["on"] == json!(true) {
                format!("봇 켜짐 · @{}", s(&r["username"]))
            } else if r["token_set"] != json!(true) {
                "봇 꺼짐 — 서버에 봇 토큰이 없습니다([도움말] 2번)".into()
            } else {
                format!(
                    "봇 꺼짐 — {}",
                    if s(&r["error"]).is_empty() {
                        "켜는 중".into()
                    } else {
                        s(&r["error"])
                    }
                )
            };
            json!({"ok": true, "msg": msg, "on": r["on"] == json!(true) || r["relay_ready"] == json!(true), "seen": r["seen"].as_array().cloned().unwrap_or_default()})
        }
        Ok((404, _)) => {
            json!({"ok": false, "msg": "서버가 옛 판입니다(봇 없음) — 서버를 갱신하세요", "on": false, "seen": []})
        }
        Ok((c, _)) => {
            json!({"ok": false, "msg": if c == 401 { "토큰이 틀렸습니다".to_string() } else { format!("HTTP {c}") }, "on": false, "seen": []})
        }
        Err(e) => json!({"ok": false, "msg": e, "on": false, "seen": []}),
    }
}

/// 봇 설정 — 서버로 먼저 보내고(이름 규칙 · 겹침은 서버가 본다, 틀리면 까닭이 돌아온다) 받으면 이 PC 에도 저장
async fn bot_save(v: &Value, u: &str) -> Result<Value, String> {
    let allowed: Vec<i64> = v["allowed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| s(x).trim().parse().ok())
        .collect();
    let names: Map<String, Value> = allowed
        .iter()
        .map(|c| (c.to_string(), json!(s(&v["names"][c.to_string()]))))
        .collect();
    let cmds: Map<String, Value> = v["commands"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| (s(&c["key"]), json!({"on": b(&c["on"]), "ko": s(&c["ko"]).trim(), "en": s(&c["en"]).trim(), "more": s(&c["more"]).trim()})))
        .collect();
    let num = |k: &str, d: i64| s(&v[k]).trim().parse::<i64>().unwrap_or(d);
    let theme = s(&v["combo_theme"]);
    let send_as = s(&v["send_as"]);
    let bt = json!({
        "allowed_chats": allowed, "names": names, "commands": cmds,
        "forecast_hours": num("forecast_hours", 3), "combo_pages": num("combo_pages", 1),
        "combo_theme": if matches!(theme.as_str(), "light" | "dark") { theme } else { String::new() },
        "alert_wrn": s(&v["alert_wrn"]).trim(),
        "send_as": if matches!(send_as.as_str(), "file" | "preview" | "both") { send_as } else { "file".into() },
    });
    let r = send_settings(u, Some(&bt)).await;
    if r[0] == json!(true) {
        let mut ch = Map::new();
        ch.insert("bot".into(), bt);
        panels::save(ch)?;
    }
    Ok(r)
}

// ═══ 긴급보고서 ═════════════════════════════════════════════════════════

fn em_path() -> PathBuf {
    home::root().join("emergency_prefs.json")
}
/// 긴급보고서 설정 — **실행 · 요약용**: Rust 판 긴급보고서 · 실측은 스방 다우지점을 못 받으니 기상청으로 읽는다.
/// ⚠️ 판에 보이고 고쳐 쓸 값은 [`home::emergency_prefs`](파일 그대로) — 가린 값을 보이고 저장하면 스방 선택이 영영 바뀐다
///    (파이썬 `emergency.prefs._load_prefs(가리기=False)` 와 같은 까닭, 2026-12-04)
fn em_prefs() -> Map<String, Value> {
    let mut p = home::emergency_prefs();
    if p.get("daw_src").and_then(|v| v.as_str()) == Some("bangjae") {
        p.insert("daw_src".into(), json!("kma"));
    }
    p
}
fn em_write(d: Map<String, Value>) -> Result<(), String> {
    let mut p = home::emergency_prefs();
    p.extend(d);
    let mut buf = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(
        &mut buf,
        serde_json::ser::PrettyFormatter::with_indent(b" "),
    );
    serde::Serialize::serialize(&Value::Object(p), &mut ser).map_err(|e| e.to_string())?;
    let path = em_path();
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &buf).map_err(|e| format!("긴급보고서 설정 저장 실패 — {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("긴급보고서 설정 저장 실패 — {e}"))
}

fn em_read() -> Value {
    let e = &SCHEMA["emergency"];
    let p = home::emergency_prefs(); // 파일 그대로(스방 선택을 가리지 않는다 — em_prefs 설명)
    let mut v = Map::new();
    for src in ["defaults", "combo_defaults", "gif_defaults"] {
        for (k, d) in e[src].as_object().into_iter().flatten() {
            v.insert(k.clone(), p.get(k).cloned().unwrap_or(d.clone()));
        }
    }
    v.insert(
        "hwp_visible".into(),
        p.get("hwp_visible").cloned().unwrap_or(json!(false)),
    );
    let samples: Vec<String> = e["samples"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| s(&x[0]))
        .collect();
    let lbl = s(p.get("sample_label").unwrap_or(&Value::Null));
    v.insert(
        "sample_label".into(),
        json!(if samples.contains(&lbl) {
            lbl
        } else {
            samples.first().cloned().unwrap_or_default()
        }),
    );
    v.insert(
        "gif_qpf_box".into(),
        p.get("gif_qpf_box").cloned().unwrap_or(Value::Null),
    );
    v.insert(
        "gif_vsrt_box".into(),
        p.get("gif_vsrt_box").cloned().unwrap_or(Value::Null),
    );
    json!({
        "v": v, "codes": e["codes"], "pic_sources": e["pic_sources"], "samples": samples,
        "gif_sample": samples.iter().find(|x| x.contains("거제")).or(samples.first()).cloned().unwrap_or_default(),
        "combo": e["combo"], "gif_sources": e["gif_sources"], "default_box": e["default_box"],
        "summary": em_summary(&em_prefs()),
        "warn": {"daw": panels::WARN_EM_DAW},
    })
}

/// 옛 런처 긴급보고서 줄 아래 한 줄과 같은 글
fn em_summary(p: &Map<String, Value>) -> String {
    let g = |k: &str| p.get(k).cloned().unwrap_or(Value::Null);
    let mut parts = vec![];
    if p.get("forecast").map(b).unwrap_or(true) {
        parts.push(format!(
            "예측 {}시간",
            if g("fc_hours").is_null() {
                "1".into()
            } else {
                s(&g("fc_hours"))
            }
        ));
    }
    parts.push(format!(
        "다우지점 {}",
        if s(&g("daw_src")) == "bangjae" {
            "스방"
        } else {
            "기상청"
        }
    ));
    if s(&g("rain_mode")) == "hours" {
        parts.push(format!(
            "강우 최근 {}시간",
            if g("rain_hours").is_null() {
                "3".into()
            } else {
                s(&g("rain_hours"))
            }
        ));
    } else {
        let d = s(&g("rain_days")).parse::<i64>().unwrap_or(2);
        parts.push(format!(
            "강우 {}",
            match d {
                1 => "하루".into(),
                2 => "이틀".into(),
                3 => "3일".into(),
                n => format!("{n}일"),
            }
        ));
    }
    if g("qpf").as_bool().unwrap_or(false) {
        parts.push(format!(
            "QPF {}h",
            if g("qpf_hours").is_null() {
                "6".into()
            } else {
                s(&g("qpf_hours"))
            }
        ));
    }
    if g("alert_one_line").as_bool().unwrap_or(false) {
        parts.push("기타특보 한 줄".into());
    }
    format!("현재 설정 · {}", parts.join("  |  "))
}

fn int_in(v: &Value, d: i64, lo: Option<i64>, hi: Option<i64>) -> i64 {
    let t = s(v).trim().to_string();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit()) {
        return d;
    }
    let n: i64 = t.parse().unwrap_or(d);
    if lo.is_some_and(|l| n < l) || hi.is_some_and(|h| n > h) {
        d
    } else {
        n
    }
}
fn pfloat(v: &Value, d: f64) -> f64 {
    s(v).trim()
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && *x > 0.0)
        .unwrap_or(d)
}
fn boxv(v: &Value) -> Result<Value, String> {
    let Some(a) = v.as_array().filter(|a| !a.is_empty()) else {
        return Ok(Value::Null);
    };
    let n: Vec<i64> = a
        .iter()
        .map(|x| s(x).parse::<f64>().map(|f| f as i64).unwrap_or(0))
        .collect();
    if n.len() != 4 || n[2] - n[0] < 10 || n[3] - n[1] < 10 {
        return Err("크롭 범위가 너무 작습니다. 다시 지정하세요.".into());
    }
    Ok(json!(n))
}

/// 판 값 → 저장할 것(옛 창 _collect · _combo_collect · _gif_collect 와 같은 키 · 같은 고침). 틀리면 Err(글)
fn em_collect(v: &Value) -> Result<Map<String, Value>, String> {
    let e = &SCHEMA["emergency"];
    let dd = &e["defaults"];
    let codes: Vec<Value> = v["codes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c.is_string())
        .cloned()
        .collect();
    if codes.is_empty() {
        return Err("최소 1개 특보종류를 선택하세요.".into());
    }
    let pick = |k: &str, ok: &[&str], d: &str| -> Value {
        let x = s(&v[k]);
        json!(if ok.contains(&x.as_str()) {
            x
        } else {
            d.to_string()
        })
    };
    let pic_ok: Vec<String> = e["pic_sources"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| s(&x[0]))
        .collect();
    let mut d = Map::new();
    let mut put = |k: &str, x: Value| {
        d.insert(k.to_string(), x);
    };
    put("codes", json!(codes));
    for k in [
        "image",
        "compact",
        "alert_one_line",
        "forecast",
        "fc_xlsx",
        "daw_compact",
        "hwp",
        "save_image",
        "qpf",
        "qpf_hwp",
        "qpf_plus10",
        "qpf_as_char",
        "table_as_char",
        "hwp_visible",
    ] {
        put(k, json!(b(&v[k])));
    }
    put("threshold", json!(int_in(&v["threshold"], 5, None, None)));
    put("interval", json!(int_in(&v["interval"], 10, None, None)));
    put("fc_per", json!(int_in(&v["fc_per"], 5, None, None)));
    put("fc_max", json!(int_in(&v["fc_max"], 50, None, None)));
    put("fc_hours", json!(int_in(&v["fc_hours"], 1, None, None)));
    put(
        "rain_mode",
        json!(if s(&v["rain_mode"]) == "hours" {
            "hours"
        } else {
            "days"
        }),
    );
    put(
        "rain_days",
        json!(int_in(&v["rain_days"], 2, Some(1), Some(31))),
    );
    put(
        "rain_hours",
        json!(int_in(&v["rain_hours"], 3, Some(1), Some(72))),
    );
    put(
        "img_dpi",
        json!(int_in(
            &v["img_dpi"],
            dd["img_dpi"].as_i64().unwrap_or(200),
            Some(100),
            Some(600)
        )),
    );
    put(
        "img_fmt",
        pick(
            "img_fmt",
            &["png", "svg", "pdf"],
            dd["img_fmt"].as_str().unwrap_or("png"),
        ),
    );
    put(
        "rain_img_which",
        pick("rain_img_which", &["both", "sigun", "daw"], "both"),
    );
    put(
        "daw_compact_n",
        json!(int_in(&v["daw_compact_n"], 3, Some(1), Some(5))),
    );
    put("per_sigun", json!(int_in(&v["per_sigun"], 3, None, None)));
    put("daw_max", json!(int_in(&v["daw_max"], 20, None, None)));
    if v.get("daw_src").is_some_and(|x| !x.is_null()) {
        // 판이 스방 칸을 숨기면(스방에 못 닿음) daw_src 가 오지 않는다 — 그때는 넣지 않아 파일 값이 그대로 남는다
        put(
            "daw_src",
            json!(if s(&v["daw_src"]) == "bangjae" {
                "bangjae"
            } else {
                "kma"
            }),
        );
    }
    put(
        "pic_source",
        json!(if pic_ok.contains(&s(&v["pic_source"])) {
            s(&v["pic_source"])
        } else {
            s(&dd["pic_source"])
        }),
    );
    put(
        "qpf_interval",
        json!(pfloat(
            &v["qpf_interval"],
            dd["qpf_interval"].as_f64().unwrap_or(10.0)
        ) as i64),
    );
    put(
        "qpf_hours",
        json!(pfloat(
            &v["qpf_hours"],
            dd["qpf_hours"].as_f64().unwrap_or(6.0)
        )),
    );
    put("qpf_box", boxv(&v["qpf_box"])?);
    put("vsrt_box", boxv(&v["vsrt_box"])?);
    put("sample_label", json!(s(&v["sample_label"])));
    // 강수현황 종합
    for (k, dv) in e["combo_defaults"].as_object().into_iter().flatten() {
        let raw = v.get(k).cloned().unwrap_or(dv.clone());
        let x = match dv {
            Value::Bool(_) => json!(b(&raw)),
            Value::Number(n) if n.is_i64() => json!(
                s(&raw)
                    .trim()
                    .parse::<i64>()
                    .map(|x| x.max(0))
                    .unwrap_or(n.as_i64().unwrap())
            ),
            Value::Number(n) => json!(pfloat(&raw, n.as_f64().unwrap())),
            _ => json!(s(&raw).trim()),
        };
        put(k, x);
    }
    let ci = |d: &Map<String, Value>, k: &str| d[k].as_i64().unwrap_or(0);
    let clamp = |x: i64, lo: i64, hi: i64| x.max(lo).min(hi);
    let (h, dy, tn, fc, ps) = (
        ci(&d, "combo_hours"),
        ci(&d, "combo_days"),
        ci(&d, "combo_top_n"),
        ci(&d, "combo_fc_n"),
        ci(&d, "combo_per_sigun"),
    );
    d.insert("combo_hours".into(), json!(clamp(h, 1, 72)));
    d.insert("combo_days".into(), json!(clamp(dy, 1, 31)));
    d.insert("combo_top_n".into(), json!(clamp(tn, 1, 18)));
    d.insert("combo_fc_n".into(), json!(fc.min(18)));
    d.insert("combo_per_sigun".into(), json!(clamp(ps, 1, 5)));
    if b(&v["combo_daw_auto"]) {
        d.insert("combo_daw_n".into(), json!(0));
    } else if ci(&d, "combo_daw_n") < 1 {
        d.insert("combo_daw_n".into(), json!(15));
    }
    d.insert(
        "combo_pages".into(),
        json!(if ci(&d, "combo_pages") == 2 { 2 } else { 1 }),
    );
    d.insert(
        "combo_theme".into(),
        json!(if s(&d["combo_theme"]) == "dark" {
            "dark"
        } else {
            "light"
        }),
    );
    let fh = ci(&d, "combo_fc_hours");
    d.insert(
        "combo_fc_hours".into(),
        json!(if [0, 1, 3, 6].contains(&fh) { fh } else { 6 }),
    );
    if s(&d["combo_period"]) == "since" {
        let t = NaiveDateTime::parse_from_str(&s(&d["combo_since"]), "%Y-%m-%d %H:%M").map_err(
            |_| "[강수현황 종합] 지정 시각을 '2026-07-19 15:00' 처럼 적어 주세요.".to_string(),
        )?;
        if t >= Local::now().naive_local() {
            return Err("[강수현황 종합] 지정 시각이 지금보다 뒤입니다.".into());
        }
    }
    // 움짤
    for (k, dv) in e["gif_defaults"].as_object().into_iter().flatten() {
        let raw = s(v.get(k).unwrap_or(dv)).trim().to_string();
        let x = match dv {
            Value::Number(n) if n.is_i64() => json!(
                raw.parse::<f64>()
                    .map(|f| f as i64)
                    .unwrap_or(n.as_i64().unwrap())
            ),
            Value::Number(n) => json!(pfloat(&json!(raw), n.as_f64().unwrap())),
            _ => json!(if raw.is_empty() { s(dv) } else { raw }),
        };
        d.insert(k.clone(), x);
    }
    let gi = ci(&d, "gif_interval");
    d.insert(
        "gif_interval".into(),
        json!(if [10, 20, 30, 60].contains(&gi) {
            gi
        } else {
            30
        }),
    );
    let gh = ci(&d, "gif_hours");
    d.insert("gif_hours".into(), json!(clamp(gh, 1, 6)));
    let gr = ci(&d, "gif_rows");
    d.insert("gif_rows".into(), json!(clamp(gr, 3, 20)));
    let gs = d["gif_sec"].as_f64().unwrap_or(1.0);
    d.insert("gif_sec".into(), json!(gs.clamp(0.2, 5.0)));
    d.insert(
        "gif_width".into(),
        json!(if ci(&d, "gif_width") == 1080 {
            1080
        } else {
            720
        }),
    );
    d.insert("gif_qpf_box".into(), boxv(&v["gif_qpf_box"])?);
    d.insert("gif_vsrt_box".into(), boxv(&v["gif_vsrt_box"])?);
    Ok(d)
}

/// [저장] — 같은 파일에 남기고 서버에도(자동 보내기가 켜 있으면 — 서버 긴급보고서 · 그림이 이 설정으로 만든다)
async fn em_save(v: &Value) -> Result<String, String> {
    let d = em_collect(v)?;
    em_write(d)?;
    auto_send();
    Ok(em_summary(&em_prefs()))
}

fn gif_count(v: &Value) -> String {
    let h = s(&v["gif_hours"]).parse::<i64>().unwrap_or(6).clamp(1, 6);
    let n = if s(&v["gif_source"]).is_empty() || s(&v["gif_source"]).starts_with("vsrt") {
        h
    } else {
        let iv = s(&v["gif_interval"]).parse::<i64>().unwrap_or(30).max(10);
        (iv..=h * 60).step_by(iv as usize).count() as i64
    };
    let sec = s(&v["gif_sec"]).parse::<f64>().unwrap_or(1.0);
    format!("→ {n}장 · 한 바퀴 약 {:.0}초", sec * (n as f64 + 1.0))
}

// ── 실행 — 서버 작업으로. 판이 `작업(id)` 로 진행을 본다 ──

#[derive(Clone, Default)]
struct EmJob {
    state: String,
    kind: String,
    step: String,
    log: Vec<String>,
    text: String,
    files: Vec<String>,
    err: String,
    t0: Option<std::time::Instant>,
    took: Option<u64>,
}
static JOBS: LazyLock<Mutex<HashMap<String, EmJob>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn sample_dt(label: &str) -> String {
    let samples = SCHEMA["emergency"]["samples"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    samples
        .iter()
        .find(|x| s(&x[0]) == label)
        .or(samples.first())
        .map(|x| s(&x[1]))
        .unwrap_or_default()
}

async fn em_run(app: &AppHandle, kind: &str, v: Value) -> Result<Value, String> {
    const KINDS: [&str; 12] = [
        "report",
        "preset3",
        "preset6",
        "sample",
        "saved",
        "combo_preview",
        "gif_preview",
        "quickfc3",
        "quickfc6",
        "quickrain",
        "quickcombo",
        "quickgif",
    ];
    if !KINDS.contains(&kind) {
        return Err(format!("모르는 실행: {kind}"));
    }
    let mut v = v;
    if matches!(kind, "preset3" | "preset6") {
        let (iv, fh) = if kind == "preset3" { (10, 3) } else { (20, 6) };
        for (k, x) in [
            ("forecast", json!(true)),
            ("interval", json!(iv)),
            ("fc_hours", json!(fh)),
            ("qpf", json!(true)),
            ("qpf_hwp", json!(true)),
            ("qpf_plus10", json!(true)),
            ("qpf_interval", json!(if fh == 3 { 30 } else { 60 })),
            ("qpf_hours", json!(fh)),
        ] {
            v[k] = x;
        }
    }
    if matches!(
        kind,
        "report" | "preset3" | "preset6" | "sample" | "combo_preview" | "gif_preview"
    ) {
        em_collect(&v)?; // 시작 전에 칸 검사
    }
    if matches!(kind, "report" | "preset3" | "preset6" | "sample") {
        em_save(&v).await?; // 옛 ok() — 저장하고 그 값으로(서버에도 보낸다)
    }
    // 서버 작업 · 인자 — 서버 report 는 서버에 보낸 긴급보고서 설정을 읽는다. 여기서는 표 몫 인자를 같이 준다
    let p = em_prefs();
    let mut args = Map::new();
    for k in [
        "codes",
        "rain_mode",
        "rain_days",
        "rain_hours",
        "forecast",
        "interval",
        "fc_hours",
        "fc_per",
        "fc_max",
        "per_sigun",
        "daw_max",
    ] {
        if let Some(x) = p.get(k) {
            args.insert(k.into(), x.clone());
        }
    }
    let job = match kind {
        "report" | "preset3" | "preset6" | "saved" => "report",
        "sample" => {
            args.insert("sample".into(), json!(sample_dt(&s(&v["sample_label"]))));
            "report"
        }
        "combo_preview" => {
            args = Map::new();
            args.insert("sample".into(), json!(sample_dt(&s(&v["sample_label"]))));
            "combo"
        }
        "gif_preview" => {
            args = Map::new();
            args.insert("sample".into(), json!(sample_dt(&s(&v["gif_sample"]))));
            "gif"
        }
        "quickfc3" | "quickfc6" => {
            args = Map::new();
            args.insert(
                "hours".into(),
                json!(if kind == "quickfc3" { "3" } else { "6" }),
            );
            "forecast"
        }
        "quickrain" => {
            args = Map::new();
            "rain"
        }
        "quickcombo" => {
            args = Map::new();
            "combo"
        }
        _ => {
            args = Map::new();
            "gif"
        }
    };
    {
        let g = JOBS.lock().unwrap();
        if g.values().any(|j| j.state == "run") {
            return Err("긴급보고서 작업이 이미 돌고 있습니다 — 끝난 뒤에".into());
        }
    }
    let jid = format!("em{}", Local::now().timestamp_millis());
    // 빠른 단추(예측 · 실측 · 종합 · 움짤)는 이 PC 에서 — 카드 옆 단추(api.rs)와 같은 local::pics
    let here = kind.starts_with("quick");
    JOBS.lock().unwrap().insert(
        jid.clone(),
        EmJob {
            state: "run".into(),
            kind: kind.into(),
            step: (if here {
                "이 PC 에서 만드는 중"
            } else {
                "서버에 맡기는 중"
            })
            .into(),
            t0: Some(std::time::Instant::now()),
            ..Default::default()
        },
    );
    let (jid2, job2, app2) = (jid.clone(), job.to_string(), app.clone());
    tauri::async_runtime::spawn(async move {
        let set = |f: &dyn Fn(&mut EmJob)| {
            if let Some(j) = JOBS.lock().unwrap().get_mut(&jid2) {
                f(j);
            }
        };
        set(&|j| {
            j.log.push(format!(
                "[{}] {job2} {}",
                if here { "이 PC" } else { "서버" },
                Value::Object(args.clone())
            ))
        });
        let result: Result<(Vec<String>, Value), String> = if here {
            let (j, a, tm) = (
                job2.clone(),
                Value::Object(args.clone()),
                Local::now().format("%Y%m%d%H%M").to_string(),
            );
            match tauri::async_runtime::spawn_blocking(move || crate::local::pics(&j, &tm, &a))
                .await
            {
                Ok(Some(Ok((files, lines)))) => Ok((
                    files
                        .iter()
                        .map(|f| f.to_string_lossy().into_owned())
                        .collect(),
                    json!({"log": lines}),
                )),
                Ok(Some(Err(e))) => Err(e),
                Ok(None) => Err(format!("이 PC 에서 못 만드는 작업: {job2}")),
                Err(e) => Err(e.to_string()),
            }
        } else {
            let r = server::run(&job2, &Value::Object(args.clone()), |n| {
                set(&|j| j.step = format!("서버에서 만드는 중 — 다시 묻기 {n}번째"))
            })
            .await;
            async {
                let r = r?;
                let out = home::out_dir();
                std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
                let mut files = vec![];
                let names: Vec<String> =
                    r["names"].as_array().into_iter().flatten().map(s).collect();
                for (i, u) in r["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(s)
                    .enumerate()
                {
                    let bytes = server::download(&u).await?;
                    let name = crate::api::local_name(
                        names.get(i).map(|x| x.as_str()).unwrap_or(""),
                        &job2,
                    );
                    let q = crate::api::unique(&out, &name);
                    std::fs::write(&q, bytes).map_err(|e| e.to_string())?;
                    files.push(q.to_string_lossy().into_owned());
                }
                Ok((files, r))
            }
            .await
        };
        match result {
            Ok((files, r)) => {
                for f in &files {
                    let _ = app2.opener().open_path(f.clone(), None::<&str>); // 옛 창처럼 만든 것을 바로 연다
                }
                set(&|j| {
                    j.log
                        .extend(r["log"].as_array().into_iter().flatten().map(s));
                    j.text = format!(
                        "{}개 받음 — {}",
                        files.len(),
                        files
                            .iter()
                            .map(|f| f.rsplit(['/', '\\']).next().unwrap_or(f))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    j.files = files.clone();
                    j.state = "done".into();
                    j.step = "다 됐다".into();
                });
            }
            Err(e) => set(&|j| {
                j.err = e.clone();
                j.state = "fail".into();
            }),
        }
        set(&|j| j.took = j.t0.map(|t| t.elapsed().as_secs()));
    });
    Ok(json!(jid))
}

fn em_job(jid: &str) -> Result<Value, String> {
    let g = JOBS.lock().unwrap();
    let j = g.get(jid).ok_or("없는 작업")?;
    let n = j.log.len();
    Ok(
        json!({"id": jid, "state": j.state, "kind": j.kind, "step": j.step, "log": j.log[n.saturating_sub(40)..], "text": j.text,
              "files": j.files, "err": j.err, "took": j.took, "sec": j.t0.map(|t| t.elapsed().as_secs()).unwrap_or(0)}),
    )
}

fn em_open(app: &AppHandle, path: &str) -> Result<Value, String> {
    if !JOBS
        .lock()
        .unwrap()
        .values()
        .any(|j| j.files.iter().any(|f| f == path))
    {
        return Err("이 판이 만든 파일이 아닙니다".into());
    }
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| e.to_string())?;
    Ok(json!(true))
}

// ═══ 감시모드 — 보기만 ═══════════════════════════════════════════════════
// 2026-11-26 정함: 판은 서버 감시 상태를 **보여 주기만** 한다(켜고 끄거나 기준을 바꾸면 모두에게 가는 서버 텔레그램 알림이 바뀐다).
// PC 감시(카톡방 보내기 · 경보음 · 팝업 뒤 긴급보고서)는 5단계에서 이 PC 안에서 도는 감시로 다시 만든다.

const WATCH_RO: &str =
    "감시 기준을 바꾸려면 서버 감시 화면(/watch)에서 — 이 판은 켜고 끄기만 합니다";

async fn watch_status() -> Result<Value, String> {
    match call_server(
        reqwest::Method::GET,
        &home::server_url(),
        "/api/watch/status",
        None,
        8,
    )
    .await?
    {
        (200, r) => Ok(r),
        (401, _) => Err("서버 토큰이 없거나 틀렸습니다".into()),
        (404, _) => Err("서버에 감시가 없습니다(옛 판)".into()),
        (c, r) => Err(format!("HTTP {c} {}", s(&r["error"]))),
    }
}

/// 서버 감시 켜기 · 끄기(PUT /api/watch/config {"enabled"})
async fn watch_enable(on: bool) -> Result<(), String> {
    match call_server(
        reqwest::Method::PUT,
        &home::server_url(),
        "/api/watch/config",
        Some(&json!({"enabled": on})),
        8,
    )
    .await?
    {
        (200, _) => Ok(()),
        (401, _) => Err("서버 토큰이 없거나 틀렸습니다".into()),
        (c, r) => Err(format!(
            "감시를 {}지 못함 — HTTP {c} {}",
            if on { "켜" } else { "끄" },
            s(&r["error"])
        )),
    }
}

fn hm(stamp: &Value) -> String {
    stamp
        .as_f64()
        .and_then(|t| chrono::DateTime::from_timestamp(t as i64, 0))
        .map(|d| d.with_timezone(&Local).format("%H:%M").to_string())
        .unwrap_or_else(|| "-".into())
}

/// 서버 감시 상태 → 판 꼴(on · l1 · l2 · color · cells · log · dots)
async fn watch_state() -> (Value, Value) {
    let w = &SCHEMA["watch"];
    let r = match watch_status().await {
        Ok(r) => r,
        Err(e) => {
            return (
                Value::Null,
                json!({"on": false, "l1": "서버 감시 상태를 못 읽음", "l2": e, "color": "#c00", "cells": {}, "log": [], "dots": w["dots"]}),
            );
        }
    };
    let cfg = &r["config"];
    let on = cfg["enabled"] == json!(true) && r["running"] == json!(true);
    let mut cells = Map::new();
    let rain = &r["channels"]["rain"];
    if cfg["rain_on"] == json!(true) {
        let d = &rain["data"];
        let peak = d["peak"].as_f64();
        let dot = peak
            .and_then(|p| {
                w["rain_dots"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|x| p >= x[0].as_f64().unwrap_or(f64::MAX))
                    .map(|x| s(&x[1]))
            })
            .unwrap_or_else(|| "none".into());
        let main = if !s(&rain["error"]).is_empty() {
            s(&rain["error"])
        } else if let Some(p) = peak {
            format!(
                "최대 {p}mm · {} {} · {} ({})",
                s(&d["sigun"]),
                s(&d["emd"]),
                s(&d["at"]),
                s(&d["source"])
            )
        } else {
            "아직 조회 전".into()
        };
        cells.insert("rain".into(), json!({"dot": dot, "main": main, "color": if s(&rain["error"]).is_empty() { "#333" } else { "#c00" }}));
    }
    let wr = &r["channels"]["warnings"];
    if cfg["warnings_on"] == json!(true) {
        let items = wr["data"]["items"].as_object().cloned().unwrap_or_default();
        let main = if !s(&wr["error"]).is_empty() {
            s(&wr["error"])
        } else if items.is_empty() {
            "발효 특보 없음".into()
        } else {
            items.keys().cloned().collect::<Vec<_>>().join(", ")
        };
        cells.insert("wrn".into(), json!({"dot": if items.is_empty() { "green" } else { "red" }, "main": main, "color": if s(&wr["error"]).is_empty() { "#333" } else { "#c00" }}));
    }
    let l1 = if on {
        format!(
            "서버 감시 켜짐 · 기준 {}mm · {}시간 · {}분마다{}",
            s(&cfg["threshold_mm"]),
            s(&cfg["hours"]),
            cfg["interval_sec"].as_i64().unwrap_or(600) / 60,
            if cfg["telegram_on"] == json!(true) {
                " · 텔레그램 알림"
            } else {
                ""
            }
        )
    } else {
        "서버 감시 꺼짐".into()
    };
    let mut l2 = format!(
        "마지막 확인 {} · 다음 {} · 기준은 서버 /watch 화면에서",
        hm(&r["last_check"]),
        hm(&r["next_check"])
    );
    if !s(&r["error"]).is_empty() {
        l2 = format!("{} · {l2}", s(&r["error"]));
    }
    let color = if !s(&r["error"]).is_empty() {
        "#c00"
    } else if on {
        "#2e9b3a"
    } else {
        "gray"
    };
    let st = json!({"on": on, "l1": l1, "l2": l2, "color": color, "cells": cells, "log": [], "dots": w["dots"]});
    (r, st)
}

async fn watch_read() -> Value {
    let w = &SCHEMA["watch"];
    let mut v = w["defaults"].as_object().cloned().unwrap_or_default();
    let (r, st) = watch_state().await;
    let cfg = &r["config"];
    if cfg.is_object() {
        // 서버 감시 설정을 판 칸에 보이게(보기만) — 서버에 없는 PC 칸(카톡 · 경보음 · 발표 대기)은 PC 기본값
        for (pc, sv) in [
            ("watch_on", "enabled"),
            ("watch_rain_on", "rain_on"),
            ("watch_wrn_on", "warnings_on"),
            ("watch_telegram_on", "telegram_on"),
            ("watch_telegram_photo", "image"),
            ("watch_threshold_mm", "threshold_mm"),
            ("watch_repeat_step_mm", "repeat_step_mm"),
            ("watch_hours", "hours"),
        ] {
            if let Some(x) = cfg.get(sv) {
                v.insert(pc.into(), x.clone());
            }
        }
        v.insert(
            "watch_wrn_min".into(),
            json!(cfg["interval_sec"].as_i64().unwrap_or(600) / 60),
        );
        v.insert("watch_kakao_on".into(), json!(false));
    }
    json!({"v": v, "actions": w["actions"], "tg": {"text": "알림은 서버 감시가 보냅니다(보기만)", "ok": true}, "state": st})
}

// ═══ 대시보드 — 늘 서버 대시보드 ════════════════════════════════════════

#[derive(Clone)]
struct DashState {
    on: bool,
    dot: &'static str,
    text: String,
    fg: &'static str,
    msg: String,
}
impl Default for DashState {
    fn default() -> Self {
        Self {
            on: false,
            dot: "none",
            text: "꺼짐".into(),
            fg: "gray",
            msg: String::new(),
        }
    }
}
static DASH: LazyLock<Mutex<DashState>> = LazyLock::new(|| Mutex::new(DashState::default()));

pub(crate) fn dash_url() -> String {
    home::prefs()
        .get("dashboard_server")
        .map(s)
        .map(|x| x.trim().trim_end_matches('/').to_string())
        .filter(|x| !x.is_empty())
        .unwrap_or_else(|| "https://gisang.day".into())
}
fn dash_state() -> Value {
    let d = DASH.lock().unwrap().clone();
    json!({"on": d.on, "dot": d.dot, "text": d.text, "fg": d.fg, "msg": d.msg, "ask": Value::Null, "server": dash_url(),
           "local": crate::dashlocal::state()})
}
/// 런처가 자료를 어디서 받나 — kma(이 PC 가 기상청에서) · server(gisang.day 에서, 기본). 당분간 서버 경유 동안은 늘 server
/// (고른 것은 설정 파일에 그대로 — 풀리면 다시 쓴다)
fn dash_kma() -> String {
    if VIA_SERVER {
        return "server".into();
    }
    match home::prefs().get("dash_kma").map(s).as_deref() {
        Some("kma") => "kma".into(),
        _ => "server".into(),
    }
}
/// 그 주소에 대시보드가 답하나 — /api/status 가 대시보드 모양(collect 가 있다)이면
async fn dash_alive(url: &str) -> bool {
    let u = url.trim().trim_end_matches('/');
    match server::client(5)
        .get(format!("{u}/api/status"))
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r
            .json::<Value>()
            .await
            .map(|j| j.get("collect").is_some())
            .unwrap_or(false),
        _ => false,
    }
}
fn dash_save(
    kma: &str,
    url: &str,
    auto: Option<bool>,
    fallback: Option<bool>,
) -> Result<Value, String> {
    let u = url.trim().trim_end_matches('/');
    if !(u.starts_with("http://") || u.starts_with("https://")) {
        return Err("서버 주소는 https://주소 꼴이어야 합니다".into());
    }
    let mut ch = Map::new();
    for (k, x) in [
        ("dashboard_mode", json!("server")),
        ("dashboard_server", json!(u)),
        ("dash_bangjae", json!(false)),
    ] {
        ch.insert(k.into(), x);
    }
    // 당분간 서버 경유 동안 화면이 보내는 'server' 는 고른 것이 아니다 — 전에 고른 것을 남긴다
    if !VIA_SERVER {
        let k = if kma == "kma" { "kma" } else { "server" };
        ch.insert("dash_kma".into(), json!(k));
    }
    for (k, v) in [("dash_open", auto), ("dash_fallback", fallback)] {
        if let Some(v) = v {
            ch.insert(k.into(), json!(v));
        }
    }
    panels::save(ch)?;
    Ok(dash_state())
}
async fn dash_on() -> Value {
    let u = dash_url();
    let ok = dash_alive(&u).await;
    *DASH.lock().unwrap() = if ok {
        DashState {
            on: true,
            dot: "green",
            text: "서버 대시보드 · 연결됨".into(),
            fg: "#2e9b3a",
            msg: format!("[대시보드] {u} 가 답합니다"),
        }
    } else {
        DashState {
            on: false,
            dot: "red",
            text: "서버 대시보드에 닿지 않음".into(),
            fg: "#c00",
            msg: format!("[대시보드] {u} 가 답하지 않습니다 — 주소 · 인터넷을 확인하세요"),
        }
    };
    dash_state()
}
/// 켜고 끄는 대시보드 설정(없으면 켜짐) — dash_fallback: gisang.day 에서 못 받으면 기상청 API 로
fn dash_flag(k: &str) -> bool {
    dash_flag_or(k, true)
}
/// dash_open: 앱을 켤 때 대시보드(지도)도 띄운다 — 기본 꺼짐(2026-12 사용자: 대부분 보고서 쓰려고 켠다).
/// 예전 키 dash_auto(기본 켜짐)는 저장만 해도 true 로 남아 있어 새 이름으로 바꿔 모두 한 번 끈다
fn dash_flag_or(k: &str, d: bool) -> bool {
    home::prefs().get(k).and_then(Value::as_bool).unwrap_or(d)
}

/// 이 PC 대시보드 자료 폴더를 탐색기로
fn dash_store_dir(app: &AppHandle) -> Result<Value, String> {
    let d = crate::dashlocal::state_dir();
    if !d.is_dir() {
        return Err("아직 모은 자료가 없습니다".into());
    }
    app.opener()
        .open_path(d.to_string_lossy(), None::<&str>)
        .map(|_| Value::Bool(true))
        .map_err(|e| e.to_string())
}

/// 수집 자료 비우기 — 떠 있던 대시보드는 내렸다가 같은 받는 곳으로 다시 띄운다(비우기가 안 됐어도)
async fn dash_clear(app: &AppHandle) -> Result<Value, String> {
    let mode = crate::dashlocal::running_mode();
    let r = crate::dashlocal::clear().await;
    if let Some(m) = mode {
        let fell = FALLBACK.load(Ordering::Relaxed);
        let up = relaunch(app, &m, fell).await;
        if fell {
            mark_fallback(); // 자체 API 로 못 띄워 서버로 되돌렸을 수 있다
        }
        r?; // 비우기가 안 된 까닭이 먼저
        up.map_err(|e| format!("비웠지만 대시보드를 다시 띄우지 못했습니다 — {e}"))?;
        return Ok(dash_state());
    }
    r.map(|_| dash_state())
}

/// [런처 열기] 단추. 당분간 서버 경유 동안 나스가 이미 멈춰 있으면 '서버에서 받기'는 빈 창이 된다(화면 파일부터 나스에서 온다) —
/// 배포로 다시 뜨는 중인지 1분 보고, 그래도 멈춰 있으면 사람이 기다리는 중이라 지킴이의 10분을 채우지 않고 이 PC 가 직접 모은다.
/// 나스가 돌아오면 지킴이가 되돌린다
async fn open_by_hand(app: &AppHandle, mode: &str) -> Result<Value, String> {
    let on_self = crate::dashlocal::running_mode().as_deref() == Some("kma");
    if VIA_SERVER && on_self && FALLBACK.load(Ordering::Relaxed) {
        return launch(app, "kma", true).await; // 나스가 멈춰 이 PC 가 모으는 중 — 그대로 두고 창만
    }
    FALLBACK.store(false, Ordering::Relaxed); // 손으로 고른 받는 곳 — 자동 전환 중이던 것을 풀고
    if !(VIA_SERVER && dash_flag("dash_fallback") && nas_gone().await) {
        return launch(app, mode, false).await;
    }
    can_self().await?;
    let r = launch(app, "kma", true).await;
    mark_fallback();
    r?;
    DASH.lock().unwrap().msg = SELF_NOTE.into();
    Ok(dash_state())
}

/// API 로 바꿔 띄운 뒤 — 정말 그렇게 떠 있으면 표시해 둔다(30초 안에 답하지 않았어도 떠 있으면 돌아올 때 되돌려야 한다)
fn mark_fallback() {
    let on = crate::dashlocal::running_mode().as_deref() == Some("kma");
    FALLBACK.store(on, Ordering::Relaxed);
}

/// 나스가 1분 내내 멈춰 있나(10초마다) — 살아 있으면 바로 false
async fn nas_gone() -> bool {
    for n in 0..7 {
        if n > 0 {
            crate::dashlocal::busy("나스가 답하지 않습니다 — 다시 뜨는 중인지 1분 봅니다…");
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        }
        if nas_alive().await {
            crate::dashlocal::idle();
            return false;
        }
    }
    crate::dashlocal::idle();
    true
}

/// 이 PC 에서 대시보드를 띄우고 앱 창으로 연다(창이 있으면 새로 읽는다). 받는 곳 지킴이도 켠다(한 번)
async fn launch(app: &AppHandle, mode: &str, nas_dead: bool) -> Result<Value, String> {
    let r = relaunch(app, mode, nas_dead).await;
    // 나스가 답하지 않아 창을 못 열었어도 프로그램은 떠 있다 — 그때도 지킴이가 본다
    if crate::dashlocal::running_mode().is_some() && !WATCHING.swap(true, Ordering::Relaxed) {
        let h = app.clone();
        tauri::async_runtime::spawn(async move { watch(h).await });
    }
    r
}

/// 띄우고 창만 연다(지킴이는 건드리지 않는다 — 지킴이가 받는 곳을 바꿀 때도 이것).
/// `nas_dead` = 나스가 멈춘 것을 확인해 바꾸는 것(당분간 서버 경유 동안에도 자체 API 로)
async fn relaunch(app: &AppHandle, mode: &str, nas_dead: bool) -> Result<Value, String> {
    let r = crate::dashlocal::open(mode, &dash_url(), nas_dead).await;
    crate::dashlocal::idle();
    r?;
    let u = crate::dashlocal::url("/map.html");
    if let Err(e) = dash_window(app, &u) {
        // 앱 창을 못 띄우면 예전처럼 브라우저로
        DASH.lock().unwrap().msg = format!("[대시보드] 앱 창을 못 띄워 브라우저로 엽니다 — {e}");
        let _ = app.opener().open_url(u, None::<&str>);
    }
    Ok(dash_state())
}

/// 앱을 켤 때 — 설정(dash_open, 기본 꺼짐)을 켰고 대시보드를 받아 둔 PC 면 저장된 받는 곳으로 띄운다.
/// 띄우지 않는 PC 도 지난번에 남은 것은 본다([`sweep_left`])
pub fn autostart(app: AppHandle) {
    let up = dash_flag_or("dash_open", false) && crate::dashlocal::has_bundle();
    tauri::async_runtime::spawn(async move {
        if up && let Err(e) = launch(&app, &dash_kma(), false).await {
            DASH.lock().unwrap().msg = format!("[대시보드] 켤 때 자동으로 띄우지 못했습니다 — {e}");
        }
        sweep_left().await;
    });
}

/// 앱이 죽거나 강제로 꺼지며 남은 **자체 수집** 지도 프로그램 — 지킴이가 없어 나스가 돌아와도 계속 기상청을 부른다.
/// 나스가 살아 있으면 내리고, 멈춰 있으면 돌아올 때까지 1분마다 본다. 그 사이 [런처 열기]로 새로 띄웠으면 거기서 치웠다
async fn sweep_left() {
    let mut fail = 0;
    while fail < 5 && crate::dashlocal::left_self().await {
        if nas_alive().await {
            let msg = match crate::dashlocal::clear_left().await {
                Ok(true) => "[대시보드] 지난번에 앱이 갑자기 꺼지며 남아 기상청에서 직접 모으던 지도 프로그램을 내렸습니다".into(),
                Ok(false) => return,
                Err(e) => {
                    fail += 1; // 우리 것이 아니거나 못 내렸다
                    format!("[대시보드] {e}")
                }
            };
            DASH.lock().unwrap().msg = msg;
        }
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
    }
}

static WATCHING: AtomicBool = AtomicBool::new(false);
/// gisang.day 가 안 돼 기상청 API 로 바꿔 띄운 중인가(서버가 돌아오면 되돌린다)
static FALLBACK: AtomicBool = AtomicBool::new(false);
/// 서버 쪽이 몇 번 연이어 안 되면 API 로(1분마다 — 3분), 돌아온 뒤 몇 번 연이어 되면 되돌린다(5분)
const DOWN_N: u32 = 3;
const BACK_N: u32 = 5;
/// 당분간 서버 경유 동안 — 나스가 **멈춘 채** 10분 이어질 때만 API 로(배포로 다시 뜨는 것은 보통 1분 안쪽)
const DEAD_N: u32 = 10;
const SELF_NOTE: &str =
    "[대시보드] 나스가 멈춰 이 PC 가 기상청에서 직접 모으는 중 — 나스가 5분 연이어 되면 되돌립니다";
/// 서버 강수 수집(rain)이 이보다 오래 멎었으면 '자료를 못 받는' 것으로 본다
const STALE_MIN: i64 = 30;

/// 그 주소의 /api/status 가 답하고 강수 수집이 STALE_MIN 안이면 true(수집 기록이 없으면 답만으로)
async fn server_fresh(status_url: &str) -> bool {
    let Ok(r) = server::client(10).get(status_url).send().await else {
        return false;
    };
    if !r.status().is_success() {
        return false;
    }
    let Ok(j) = r.json::<Value>().await else {
        return false;
    };
    fresh_at(
        j["collect"]["rain"]["ok_at"].as_str(),
        Local::now().naive_local(),
    )
}

/// 강수 수집 마지막 성공(YYYY-MM-DD HH:MM)이 now 에서 STALE_MIN 안인가. 없으면 true
fn fresh_at(ok_at: Option<&str>, now: NaiveDateTime) -> bool {
    match ok_at.and_then(|t| NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M").ok()) {
        Some(t) => now - t <= chrono::Duration::minutes(STALE_MIN),
        None => ok_at.is_none(),
    }
}

/// 나스(대시보드 서버)가 살아 있나 — `/healthz` 에 5xx 말고 무엇이든 답하면(열쇠 거절도). 꺼지면 Cloudflare 가 502 · 530 을 대신 답한다
async fn nas_alive() -> bool {
    let u = dash_url();
    let mut rb = server::client(10).get(format!("{u}{}", jaenan_core::source::HEALTHZ));
    let k = crate::kma::dash_key(&u);
    if !k.is_empty() {
        rb = rb.header("X-GN-Key", k);
    }
    matches!(rb.send().await, Ok(r) if r.status().as_u16() < 500)
}

/// 나스가 멈춘 동안 이 PC 가 직접 모을 수 있나 — 안 되면 까닭.
/// 기상청에 닿는지도 본다: 이 PC 의 인터넷이 끊긴 것도 '나스가 답하지 않음'으로 보인다(스방이 되는 행망 PC 는 스방만으로도 띄운다)
async fn can_self() -> Result<(), String> {
    if home::key("ORG_API_KEY").is_empty() {
        return Err(
            "나스가 멈췄고 이 PC 에 기상청 키가 없습니다 — 설정 › API 키에 ORG_API_KEY 를 넣으세요"
                .into(),
        );
    }
    let kma = server::client(10)
        .get(format!(
            "{}/",
            jaenan_core::kma::base_for(home::key("ORG_API_KEY").trim())
        )) // 키 없이 첫 화면만 — 호출 한도와 상관없다
        .send()
        .await
        .is_ok();
    if kma
        || tauri::async_runtime::spawn_blocking(crate::bangjae::reachable)
            .await
            .unwrap_or(false)
    {
        return Ok(());
    }
    Err("나스도 기상청도 닿지 않습니다 — 이 PC 의 인터넷을 확인하세요".into())
}

/// 지킴이가 본 서버
#[derive(Clone, Copy, Debug, PartialEq)]
enum Seen {
    Good,
    /// 답은 하는데 자료가 늦음(또는 열쇠 거절)
    Late,
    /// 닿지 않음 · 5xx — 멈춤
    Dead,
}

#[derive(Debug, PartialEq)]
enum Turn {
    Stay,
    ToApi,
    ToServer,
}

/// 지금 서버를 본다. 당분간 서버 경유 동안은 살아 있나만(자료가 늦은 것은 까닭이 되지 않는다)
async fn look(mode: &str) -> Seen {
    if VIA_SERVER {
        return if nas_alive().await {
            Seen::Good
        } else {
            Seen::Dead
        };
    }
    // gisang.day 모드면 이 PC 대시보드를 거쳐(열쇠를 붙여) 묻는다 — 열쇠 · 서버 · 자료 셋 다 본다
    let u = if mode == "server" {
        crate::dashlocal::url("/api/status")
    } else {
        format!("{}/api/status", dash_url())
    };
    if server_fresh(&u).await {
        Seen::Good
    } else {
        Seen::Late
    }
}

/// 이번에 본 것으로 받는 곳을 바꿀지 — `n` = (연이어 안 된 수, 연이어 된 수) → (할 일, 새 n).
/// `fell` = 서버가 안 돼 API 로 바꿔 띄운 중. 당분간 서버 경유(`via`) 동안은 **멈춘 것만** 센다 — 자료가 늦을 때 넘어가면
/// 켜져 있는 PC 마다 기상청에 붙어 하루 만 번 넘게 부르던 자리다
fn turn(via: bool, mode: &str, fell: bool, seen: Seen, n: (u32, u32)) -> (Turn, (u32, u32)) {
    let (bad, limit) = if via {
        (seen == Seen::Dead, DEAD_N)
    } else {
        (seen != Seen::Good, DOWN_N)
    };
    match (mode, fell, bad) {
        ("server", _, true) if n.0 + 1 >= limit => (Turn::ToApi, (0, 0)),
        ("server", _, true) => (Turn::Stay, (n.0 + 1, 0)),
        ("kma", true, false) if n.1 + 1 >= BACK_N => (Turn::ToServer, (0, 0)),
        ("kma", true, false) => (Turn::Stay, (0, n.1 + 1)),
        _ => (Turn::Stay, (0, 0)), // 손으로 고른 API 모드는 건드리지 않는다
    }
}

/// 받는 곳 지킴이 — 1분마다. gisang.day 모드로 떠 있는데 서버가 3번 연이어 안 되면(답 없음 · 자료 멎음) 기상청 API 로 다시 띄우고,
/// 그렇게 바꾼 동안 서버가 5번 연이어 되면 gisang.day 로 되돌린다([`turn`]). 대시보드를 끈 동안 · 설정(dash_fallback)이 꺼진 동안은 쉰다
/// (바꿔 띄운 중이면 설정을 꺼도 돌아오는 것은 본다). 당분간 서버 경유 동안은 나스가 멈춘 채 10분 이어질 때만
async fn watch(app: AppHandle) {
    let mut n = (0u32, 0u32);
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        let fell = FALLBACK.load(Ordering::Relaxed);
        let mode = crate::dashlocal::running_mode()
            .filter(|m| fell || (m == "server" && dash_flag("dash_fallback")));
        let Some(mode) = mode else {
            n = (0, 0);
            continue;
        };
        let was = n.0;
        let todo;
        (todo, n) = turn(VIA_SERVER, &mode, fell, look(&mode).await, n);
        match todo {
            Turn::Stay if VIA_SERVER && mode == "server" => {
                if n.0 > 0 {
                    DASH.lock().unwrap().msg = format!(
                        "[대시보드] 나스가 답하지 않습니다({}분째) — {DEAD_N}분 이어지면 이 PC 가 기상청에서 직접 모읍니다",
                        n.0
                    );
                } else if was > 0 {
                    DASH.lock().unwrap().msg = "[대시보드] 나스가 다시 답합니다".into();
                }
            }
            Turn::Stay => {}
            Turn::ToApi => {
                let ready = if VIA_SERVER {
                    can_self().await
                } else if home::key("ORG_API_KEY").is_empty() {
                    Err("gisang.day 에서 자료를 못 받습니다 — 기상청 키(ORG_API_KEY)가 없어 API 로 바꾸지 못했습니다".into())
                } else {
                    Ok(())
                };
                if let Err(e) = ready {
                    DASH.lock().unwrap().msg = format!("[대시보드] {e}");
                    continue;
                }
                let r = relaunch(&app, "kma", VIA_SERVER).await;
                mark_fallback();
                match r {
                    Ok(_) => {
                        DASH.lock().unwrap().msg = if VIA_SERVER {
                            SELF_NOTE.into()
                        } else {
                            format!(
                                "[대시보드] {} 에서 자료를 못 받아 기상청 API(이 PC 가 직접)로 바꿨습니다 — 서버가 돌아오면 되돌립니다",
                                dash_url()
                            )
                        };
                        reload_dash(&app);
                    }
                    Err(e) => {
                        DASH.lock().unwrap().msg = format!(
                            "[대시보드] gisang.day 가 안 돼 API 로 바꾸려 했으나 못 했습니다 — {e}"
                        );
                    }
                }
            }
            Turn::ToServer => {
                let r = relaunch(&app, "server", false).await;
                mark_fallback(); // 못 띄웠어도 자체 수집은 내려져 있다(dashlocal::open)
                DASH.lock().unwrap().msg = match &r {
                    Ok(_) => format!("[대시보드] {} 가 돌아와 다시 서버에서 받습니다", dash_url()),
                    Err(e) => format!(
                        "[대시보드] {} 가 돌아와 직접 모으기는 멈췄지만 지도를 다시 띄우지 못했습니다 — {e}",
                        dash_url()
                    ),
                };
                if r.is_ok() {
                    reload_dash(&app);
                }
            }
        }
    }
}

/// 받는 곳을 바꿔 대시보드를 다시 띄운 뒤 — 열린 창을 새로 읽는다
fn reload_dash(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(DASH_WIN) {
        let _ = w.eval("location.reload()");
    }
}

/// [런처 열기] 창 이름
const DASH_WIN: &str = "dash";
/// 대시보드 [보고서] 단추가 가는 자리 — 창이 이 주소로 가려 하면 막고 이 앱의 보고서 화면을 앞으로(dash_window on_navigation)
const DASH_REPORT: &str = "/__jaenan/report";
/// 대시보드 창 F11 — 창이 이 주소로 가려 하면 막고 전체화면을 켜고 끈다(dash_window on_navigation)
const DASH_FULL: &str = "/__jaenan/fullscreen";
/// 대시보드 창에 먼저 까는 것 — 오른쪽 위 [보고서](#b-rep)를 이 앱 보고서 화면으로 돌린다(앱에 보고서가 이미 있어 대시보드 안 보고서 창은 겹친다).
/// F11 은 앱 창(WebView2)이 스스로 전체화면을 하지 않아 앱에 알린다
const DASH_JS: &str = r##"(() => {
  if (!/^(127\.0\.0\.1|localhost)$/.test(location.hostname)) return;
  addEventListener("keydown", e => {
    if (e.key !== "F11" || e.repeat) return;
    e.preventDefault(); e.stopImmediatePropagation();
    location.href = "/__jaenan/fullscreen";
  }, true);
  document.addEventListener("click", e => {
    if (!e.target.closest || !e.target.closest("#b-rep")) return;
    e.preventDefault(); e.stopImmediatePropagation();
    location.href = "/__jaenan/report";
  }, true);
  addEventListener("DOMContentLoaded", () => {
    const b = document.getElementById("b-rep");
    if (b) { b.title = "보고서 — 기상재난관리 앱의 보고서 화면으로"; b.removeAttribute("aria-haspopup"); }
  });
})();"##;

/// 대시보드를 주소창 없는 앱 창으로 — 이미 있으면 그 창을 새로 읽고 앞으로
fn dash_window(app: &AppHandle, url: &str) -> Result<(), String> {
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    let u: tauri::Url = url
        .parse()
        .map_err(|e| format!("주소가 이상합니다 — {e}"))?;
    if let Some(w) = app.get_webview_window(DASH_WIN) {
        let _ = w.navigate(u);
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let h = app.clone();
    WebviewWindowBuilder::new(app, DASH_WIN, WebviewUrl::External(u))
        .title("경남 기상 대시보드")
        .inner_size(1440.0, 900.0)
        .min_inner_size(900.0, 600.0)
        .center()
        .maximized(true)
        .initialization_script(DASH_JS)
        .on_navigation(move |u| {
            let h = h.clone();
            match u.path() {
                DASH_REPORT => {
                    tauri::async_runtime::spawn(async move { show_reports(&h) });
                }
                DASH_FULL => {
                    tauri::async_runtime::spawn(async move {
                        if let Some(w) = h.get_webview_window(DASH_WIN) {
                            let on = w.is_fullscreen().unwrap_or(false);
                            let _ = w.set_fullscreen(!on);
                        }
                    });
                }
                _ => return true,
            }
            false
        })
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// 이 앱 창을 앞으로 · 보고서 화면으로(설정 · 위키를 보고 있었으면 닫고)
fn show_reports(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else {
        return;
    };
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
    let _ = w.eval(
        "try{typeof closeSettings==='function'&&document.body.classList.contains('set-on')&&closeSettings()}catch(e){};\
         (()=>{const b=document.getElementById('wback');if(b&&b.offsetParent)b.click();document.querySelector('.nav[data-v=all]')?.click()})()",
    );
}

async fn dash_open(app: &AppHandle, path: &str) -> Value {
    let st = dash_on().await;
    if st["on"] == json!(true) {
        let u = dash_url();
        let p = if path == "DEMO" || path.is_empty() {
            String::new()
        } else {
            path.to_string()
        };
        let _ = app.opener().open_url(format!("{u}{p}"), None::<&str>);
        DASH.lock().unwrap().msg = format!("[대시보드] 창을 엽니다 — {u}{p}");
    }
    dash_state()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_rules() {
        let mut v = em_read()["v"].clone();
        v["codes"] = json!([]);
        assert!(em_collect(&v).is_err());
        v["codes"] = json!(["R"]);
        v["rain_days"] = json!("99");
        v["gif_interval"] = json!("15");
        v["combo_pages"] = json!(3);
        let d = em_collect(&v).unwrap();
        assert_eq!(d["rain_days"], 2);
        assert_eq!(d["gif_interval"], 30);
        assert_eq!(d["combo_pages"], 1);
    }

    #[test]
    fn gif_frames() {
        assert_eq!(
            gif_count(&json!({"gif_source": "vsrt", "gif_hours": 6, "gif_sec": 1})),
            "→ 6장 · 한 바퀴 약 7초"
        );
        assert!(
            gif_count(
                &json!({"gif_source": "qpf_B", "gif_hours": 1, "gif_interval": 30, "gif_sec": 1})
            )
            .starts_with("→ 2장")
        );
    }

    #[test]
    fn empty_pc_sends_nothing() {
        // 이 시험은 앱 폴더 설정을 읽는다 — 긴급보고서 설정 파일이 없는 PC 에서는 emergency 를 싣지 않아야 한다
        let d = payload(None);
        if home::emergency_prefs().is_empty() {
            assert!(
                d.get("emergency").is_none(),
                "빈 긴급보고서 설정을 서버로 보내면 서버 설정이 지워진다"
            );
        }
        assert!(
            d["launcher"]
                .as_object()
                .is_none_or(|la| la.keys().all(|k| home::prefs().contains_key(k)))
        );
    }

    #[test]
    fn summary_text() {
        let mut p = Map::new();
        p.insert("rain_days".into(), json!(1));
        assert_eq!(
            em_summary(&p),
            "현재 설정 · 예측 1시간  |  다우지점 기상청  |  강우 하루"
        );
    }

    /// 긴급보고서 판이 스방 칸을 숨기면(스방에 못 닿음) daw_src 가 오지 않는다 — 저장할 것에 넣지 않아 파일 값(스방)이 남는다
    #[test]
    fn em_collect_keeps_hidden_daw_src() {
        let d = em_collect(&json!({"codes": ["R"]})).unwrap();
        assert!(!d.contains_key("daw_src"));
        let d = em_collect(&json!({"codes": ["R"], "daw_src": "bangjae"})).unwrap();
        assert_eq!(d["daw_src"], "bangjae");
        let d = em_collect(&json!({"codes": ["R"], "daw_src": "x"})).unwrap();
        assert_eq!(d["daw_src"], "kma");
    }
}

#[cfg(test)]
mod dash_watch_tests {
    use super::{Seen, Turn, fresh_at, turn};
    use chrono::NaiveDateTime;

    fn t(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn 서버_강수_수집이_30분_넘게_멎으면_못_받는_것() {
        let now = t("2026-12-12 06:30");
        assert!(fresh_at(Some("2026-12-12 06:02"), now));
        assert!(fresh_at(Some("2026-12-12 06:00"), now), "딱 30분");
        assert!(!fresh_at(Some("2026-12-12 05:59"), now));
        assert!(fresh_at(None, now), "수집 기록이 없으면 답만으로");
        assert!(!fresh_at(Some("엉뚱"), now), "읽을 수 없는 시각");
    }

    /// 본 것을 차례로 넣어 처음 바꾸는 때(몇 번째, 무엇으로) — 안 바꾸면 None
    fn first(via: bool, mode: &str, fell: bool, seen: &[Seen]) -> Option<(usize, Turn)> {
        let mut n = (0, 0);
        for (i, s) in seen.iter().enumerate() {
            let (t, m) = turn(via, mode, fell, *s, n);
            if t != Turn::Stay {
                return Some((i + 1, t));
            }
            n = m;
        }
        None
    }

    #[test]
    fn 서버_경유_동안은_나스가_멈춘_채_10분일_때만() {
        use Seen::{Dead, Good, Late};
        assert_eq!(
            first(true, "server", false, &[Dead; 20]),
            Some((10, Turn::ToApi))
        );
        // 자료가 늦은 것 · 열쇠 거절로는 하루가 지나도 넘어가지 않는다
        assert_eq!(first(true, "server", false, &[Late; 1440]), None);
        // 9분 멈췄다 돌아오면 처음부터 다시 센다(배포 · 잠깐 끊김)
        let mut v = vec![Dead; 9];
        v.push(Good);
        v.extend([Dead; 9]);
        assert_eq!(first(true, "server", false, &v), None);
        // 바꿔 띄운 뒤 — 나스가 5번 연이어 되면 되돌린다. 자료가 아직 늦어도 살아 있으면 되돌린다
        assert_eq!(
            first(true, "kma", true, &[Good; 9]),
            Some((5, Turn::ToServer))
        );
        assert_eq!(
            first(true, "kma", true, &[Late; 9]),
            Some((5, Turn::ToServer))
        );
        assert_eq!(
            first(
                true,
                "kma",
                true,
                &[Good, Good, Good, Good, Dead, Good, Good, Good, Good]
            ),
            None
        );
        assert_eq!(first(true, "kma", true, &[Dead; 60]), None);
    }

    #[test]
    fn 풀린_뒤에는_예전처럼_늦은_것도_3분이면() {
        use Seen::{Good, Late};
        assert_eq!(
            first(false, "server", false, &[Late; 5]),
            Some((3, Turn::ToApi))
        );
        assert_eq!(
            first(false, "kma", true, &[Good; 9]),
            Some((5, Turn::ToServer))
        );
        assert_eq!(first(false, "kma", true, &[Late; 9]), None);
        assert_eq!(
            first(false, "kma", false, &[Good; 9]),
            None,
            "손으로 고른 API 모드"
        );
    }
}
