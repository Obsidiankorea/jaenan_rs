//! 웹 입구 — PC 앱 화면(`webui/static`)을 브라우저에서 그대로 쓴다(gisang.day 보고서 창 · `/ui/index.html`).
//!
//! 화면은 PC 와 한 벌이다. PC 는 `window.pywebview.api.X(…)` 를 Tauri 로(`app/src/api.rs`),
//! 웹은 `webui/static/web.js` 가 같은 이름을 `POST /api/ui/{X}`(본문 = 인자 배열)로 부르고, 진행은 `GET /api/ui/ev` 로 받는다.
//! 카드 · 작업 이름 · 기억한 옵션 · 특보 목록 · 옵션 미리 채우기는 `jaenan_ui`(PC 와 같은 코드), 만들기는 이 서버 차례(`queue`).
//! 창 · 폴더 · 서식 파일 · 위키 보관함처럼 PC 에만 있는 것은 까닭을 글로 돌려준다(화면은 웹에서 그 단추를 숨긴다).

use crate::App;
use crate::queue::RunError;
use jaenan_ui::cards::{card_name, job_of};
use serde_json::{Map, Value, json};
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex};

/// 웹에 없는 것 — 화면 알림 글
const PC_ONLY: &str = "PC 앱에서만 됩니다(웹 보고서 창에는 없음)";
/// 진행 소식 기억 개수(가장 오래된 것부터 버린다 — 화면은 1초마다 가져간다)
const EV_KEEP: usize = 2000;

#[derive(Default)]
pub struct Ui {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    n: u64,
    seq: u64,
    ev: VecDeque<(u64, Value)>,
    stopped: HashSet<u64>,
    /// 웹에서 만든 파일 — 최근 목록(새것이 앞)
    made: VecDeque<Value>,
}

impl Ui {
    fn emit(&self, v: Value) {
        let mut g = self.inner.lock().unwrap();
        g.seq += 1;
        let n = g.seq;
        g.ev.push_back((n, v));
        while g.ev.len() > EV_KEEP {
            g.ev.pop_front();
        }
    }

    /// `after` 다음 소식들 — {n: 마지막 번호, ev: [...]}. 처음(after 없음)이면 지금 번호만
    pub fn events(&self, after: Option<u64>) -> Value {
        let g = self.inner.lock().unwrap();
        let ev: Vec<Value> = match after {
            Some(a) => {
                g.ev.iter()
                    .filter(|(n, _)| *n > a)
                    .map(|(_, v)| v.clone())
                    .collect()
            }
            None => vec![],
        };
        json!({"ok": true, "n": g.seq, "ev": ev})
    }
}

fn arg(a: &[Value], i: usize) -> &Value {
    a.get(i).unwrap_or(&Value::Null)
}
fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

/// 웹 화면 설정(카드마다 기억한 옵션 `card_opts`) — PC 의 main_prefs.json 자리. 서버 하나에 한 벌(웹 사용자 모두 같이)
fn prefs_path(app: &App) -> std::path::PathBuf {
    app.conf.launcher_prefs.with_file_name("ui_prefs.json")
}
/// 웹 옵션(ui_prefs.json) — 다른 모듈에서(dailyweb)
pub fn prefs_pub(app: &App) -> Map<String, Value> {
    prefs(app)
}

fn prefs(app: &App) -> Map<String, Value> {
    crate::store::read_json(&prefs_path(app))
}

/// 그림 범위(ui_prefs.json `pic_box`)를 보고서 엔진에 — 서버가 켤 때 · 범위를 저장할 때
pub fn load_boxes(app: &App) {
    let b: jaenan_reports::climate::Boxes = prefs(app)
        .get("pic_box")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), jaenan_ui::pic_box_arg(v)?)))
        .collect();
    jaenan_reports::climate::set_boxes(&b);
}
/// [범위] 창 견본 자리 — 설정 폴더 pic_ref/<종류>.png
fn ref_path(app: &App, kind: &str) -> std::path::PathBuf {
    app.conf
        .launcher_prefs
        .with_file_name("pic_ref")
        .join(format!("{kind}.png"))
}
fn save_ref(app: &App, kind: &str, png: &[u8]) {
    if !jaenan_ui::pic_kind_ok(kind) {
        return;
    }
    let p = ref_path(app, kind);
    let _ = std::fs::create_dir_all(p.parent().unwrap()).and_then(|_| std::fs::write(&p, png));
}
/// 범위 고르기 창 — 견본 그림(자르기 전) data URL + 지금 범위 + 견본 시각(PC `local::slot_preview` 와 같은 꼴)
fn slot_preview(app: &Arc<App>, kind: &str, tm: &str) -> Value {
    use base64::Engine;
    let p = ref_path(app, kind);
    let png = std::fs::read(&p).ok().or_else(|| {
        let mut f = job_fetch(app, "ui-pic");
        let tm12 = jaenan_ui::tm12(tm);
        let now = chrono::Local::now().naive_local();
        let mut ctx = jaenan_core::Ctx {
            tm: tm12.clone(),
            now,
            kind: jaenan_core::Kind::Weather,
            fetch: &mut f,
        };
        let t = chrono::NaiveDateTime::parse_from_str(&format!("{tm12:0<12}"), "%Y%m%d%H%M")
            .unwrap_or(now);
        let b = jaenan_reports::climate::slot_png(&mut ctx, t, kind)?;
        save_ref(app, kind, &b);
        Some(b)
    });
    let at = std::fs::metadata(&p)
        .and_then(|m| m.modified())
        .ok()
        .map(|m| {
            chrono::DateTime::<chrono::Local>::from(m)
                .format("%m.%d. %H:%M")
                .to_string()
        });
    json!({
        "img": png.map(|p| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(p))),
        "box": jaenan_reports::climate::box_of(kind),
        "at": at,
    })
}

/// 서식 변경 열쇠 — 'pin:<핀번호>'(tpl.rs check_pin) 또는 관리자 열쇠. 누가 했는지(로그) 아니면 까닭
fn tpl_who(app: &App, key: &Value) -> Result<String, String> {
    let k = s(key);
    if let Some(pin) = k.strip_prefix("pin:") {
        return crate::tpl::check_pin(&app.conf.config, pin).map(|_| "핀번호".to_string());
    }
    match admin(app, key) {
        w if w.is_empty() => Err("핀번호를 넣어 주세요".into()),
        w => Ok(format!("관리자 {w}")),
    }
}

/// 관리자 열쇠 → 아이디(아니면 '')
fn admin(app: &App, key: &Value) -> String {
    let k = s(key);
    if k.trim().is_empty() {
        String::new()
    } else {
        app.wiki.who(&k)
    }
}

/// 옵션 서랍 판 — 읽기는 기본값을 얹은 서버 설정, 저장은 바뀐 키만 ui_prefs.json 에(PC 는 main_prefs.json — app/src/panels.rs)
fn panel(app: &App, ns: &str, f: &str, rest: &[Value]) -> Result<Value, String> {
    use jaenan_ui::opts;
    if !opts::PANELS.contains(&ns) {
        return Err(PC_ONLY.into());
    }
    match f {
        "읽기" => Ok(opts::read(ns, &opts::merged(prefs(app))).unwrap_or_default()),
        "저장" => {
            let out = opts::form(ns, rest.first().unwrap_or(&Value::Null)).unwrap_or_default();
            let mut p = prefs(app);
            p.extend(out.clone());
            crate::store::write_json(&prefs_path(app), &Value::Object(p))
                .map_err(|e| format!("설정 저장 실패 — {e}"))?;
            Ok(Value::Object(out))
        }
        _ => Err(PC_ONLY.into()),
    }
}

fn job_fetch(app: &Arc<App>, name: &str) -> crate::fetch::JobFetch {
    crate::fetch::JobFetch::new(
        app.net.clone(),
        Arc::new(Mutex::new(crate::fetch::Progress::new(name))),
    )
}

/// 화면 하나가 부르는 문 — PC `api` 와 같은 이름 · 같은 답 꼴
pub async fn call(app: &Arc<App>, name: &str, a: &[Value]) -> Result<Value, String> {
    Ok(match name {
        // ── 창 — 브라우저라 할 일이 없다 ──
        "minimize" | "maximize" | "close" | "drag" => json!(false),
        "pick_folder" | "pick_file" => json!(""),

        // ── 처음 ──
        "init" => {
            let (features, mut server) = jaenan_ui::cards::cards(&prefs(app), &[]);
            // 이 서버가 못 만드는 카드는 뺀다(PC 앱만 — 강우/결빙 대처상황 보고, 2026-12-16)
            if let Some(ss) = server.as_array_mut() {
                ss.retain(|f| {
                    let k = f["key"].as_str().unwrap_or("");
                    crate::jobs::JOBS.iter().any(|j| j.0 == k)
                });
            }
            json!({
                "now": chrono::Local::now().format("%Y%m%d%H%M").to_string(),
                "features": features,
                "server": server,
                "version": format!("웹 · {}", app.conf.version),
                "bangjae": false,
                "web": true,
            })
        }
        "engine" => {
            json!({"engine": "rhwp", "want": "rhwp", "rhwp": [true, "보고서 서버에서(Rust · rhwp)"], "pc": []})
        }
        "servers" => {
            json!([{"host": "보고서 서버", "url": "", "use": "보고서 서버(이 화면의 보고서는 모두 여기서)", "ok": true, "sec": 0}])
        }
        "app_update" => json!({"state": "none"}),
        "update_apply" | "legacy" => json!(false),
        "app_version" => json!(format!("웹 · {}", app.conf.version)),
        "samples" => json!([]), // 실제 사례 녹화 재생은 PC 앱에서만(이 PC 에서 만드는 길)
        "req_list" => json!({"ok": true, "items": crate::store::requests(&app.conf)}),
        "req_post" => {
            let mut b = arg(a, 0).clone();
            if s(&b["who"]).trim().is_empty() {
                b["who"] = json!("웹");
            }
            match crate::store::post_request(&app.conf, &b, "web") {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        // ── 자료 ──
        "alerts" => {
            let (app2, tm) = (app.clone(), s(arg(a, 0)));
            jaenan_ui::alerts(&tm, |url| {
                let app3 = app2.clone();
                async move {
                    tokio::task::spawn_blocking(move || {
                        use jaenan_core::Fetch;
                        job_fetch(&app3, "ui-alerts")
                            .get(&url)
                            .map(|b| jaenan_core::kma::text(&b))
                    })
                    .await
                    .map_err(|e| e.to_string())?
                }
            })
            .await
        }
        "phrases" => match crate::jobs::phrases(&app.conf.root) {
            Ok(v) => {
                json!({"유의사항": v.get("유의사항").cloned().unwrap_or(json!([])), "조치계획": v.get("조치계획").cloned().unwrap_or(json!([]))})
            }
            Err(_) => json!({"유의사항": [], "조치계획": []}),
        },
        "typhoon_now" => json!({"ok": false, "list": []}),
        "defaults" => {
            let (key, dt, o) = (s(arg(a, 0)), s(arg(a, 1)), arg(a, 2).clone());
            let app2 = app.clone();
            tokio::task::spawn_blocking(move || {
                let mut f = job_fetch(&app2, "ui-defaults");
                let mut ctx = jaenan_core::Ctx {
                    tm: jaenan_ui::tm12(&dt),
                    now: chrono::Local::now().naive_local(),
                    kind: jaenan_core::Kind::Weather,
                    fetch: &mut f,
                };
                jaenan_ui::defaults(&mut ctx, &key, &o)
            })
            .await
            .unwrap_or_else(|_| json!({}))
        }
        // ── 관리자(위키 관리자 계정 — wiki_admins.json) — 열쇠는 화면이 들고 있다가 관리자 일에 인자로 넘긴다(web.js) ──
        "rep_admin" => json!({"login": admin(app, arg(a, 0))}),
        "rep_admin_login" | "rep_admin_passwd" => {
            let (w, name) = (app.wiki.clone(), name.to_string());
            let (id, x, y) = (s(arg(a, 0)), s(arg(a, 1)), s(arg(a, 2)));
            let r = tokio::task::spawn_blocking(move || {
                if name == "rep_admin_login" {
                    w.login(&id, &x).map_err(|e| e.1)
                } else {
                    w.change_password(&id, &x, &y)
                }
            })
            .await
            .map_err(|e| e.to_string())?;
            match r {
                Ok(mut d) => {
                    tracing::info!("[보고서 창] 관리자 로그인 {}", s(&d["login"]));
                    d["ok"] = json!(true);
                    d
                }
                Err(e) => json!({"ok": false, "err": e.chars().take(200).collect::<String>()}),
            }
        }

        // ── 옵션 서랍 판(PC 와 같은 판 화면 · 같은 jaenan_ui::opts) — 서버 한 벌(ui_prefs.json) ──
        "panels" => json!([
            "_kit",
            "opt_kit",
            "opt_hwp",
            "opt_weather",
            "opt_daily",
            "opt_kakao",
            "opt_alertimg",
            "opt_nature"
        ]),
        "p" => {
            let (ns, f) = (s(arg(a, 0)), s(arg(a, 1)));
            let rest = arg(a, 2).as_array().cloned().unwrap_or_default();
            // 일일상황보고 원자료 고르기(웹) — 찾기 · 받기 · 올리기 · 목록 · 미리보기(dailyweb.rs)
            let daily = if ns == "opt_daily" {
                crate::dailyweb::verb(app, &f, &rest).await
            } else {
                None
            };
            match daily.unwrap_or_else(|| panel(app, &ns, &f, &rest)) {
                Ok(v) => json!({"ok": true, "v": v}),
                Err(e) => json!({"ok": false, "err": e}),
            }
        }

        // ── 서식 변경 — 핀번호(또는 관리자)로(서버가 만드는 모든 보고서에 쓰인다). 내려받아 PC 한글에서 고쳐 올린다(tpl.rs) ──
        // 목록(버튼)은 누구나 본다 — 내려받기 · 올리기 · 되돌리기만 핀번호
        "templates" => crate::tpl::list(&app.conf.root, &s(arg(a, 0))),
        "tpl_pin" => match tpl_who(app, arg(a, 0)) {
            Ok(_) => json!({"ok": true}),
            Err(e) => json!({"ok": false, "err": e}),
        },
        "tpl_get" | "tpl_put" | "reset_template" => {
            let who = tpl_who(app, arg(a, 1))?;
            let root = &app.conf.root;
            let key = s(arg(a, 0));
            let r = match name {
                "tpl_get" => crate::tpl::get(root, &key),
                "reset_template" => crate::tpl::reset(root, &key),
                _ => crate::tpl::put(
                    root,
                    &key,
                    arg(a, 2).as_u64().unwrap_or(0) as usize,
                    arg(a, 3).as_u64().unwrap_or(0) as usize,
                    &s(arg(a, 4)),
                ),
            };
            if name != "tpl_get" && r.as_ref().is_ok_and(|v| v["done"] != false) {
                tracing::info!("[보고서 창] 서식 {name} {key} — {who}");
            }
            r?
        }
        // 하천 주요지점별 수위 — 회의 보고서와 같은 지점 · 값(지도 서버 /api/river)
        "river_now" => {
            let app2 = app.clone();
            tokio::task::spawn_blocking(move || {
                let mut f = job_fetch(&app2, "ui-river");
                let mut ctx = jaenan_core::Ctx {
                    tm: jaenan_ui::tm12(""),
                    now: chrono::Local::now().naive_local(),
                    kind: jaenan_core::Kind::Weather,
                    fetch: &mut f,
                };
                let url = app2
                    .net
                    .has_gn()
                    .then(|| format!("{}/api/river", app2.net.gn_url));
                jaenan_ui::river(&mut ctx, url.as_deref())
            })
            .await
            .unwrap_or_else(|_| json!({"ok": false, "err": "수위를 못 받았습니다"}))
        }
        // 그림 범위 — 서버 한 벌(ui_prefs.json pic_box). 견본은 마지막에 받은 그림(없으면 한 번 받아 둔다)
        "slot_preview" | "pic_box" if !jaenan_ui::pic_kind_ok(&s(arg(a, 0))) => {
            json!({"ok": false, "err": "모르는 그림 종류"})
        }
        "slot_preview" => {
            let (app2, kind, dt) = (app.clone(), s(arg(a, 0)), s(arg(a, 1)));
            tokio::task::spawn_blocking(move || slot_preview(&app2, &kind, &dt))
                .await
                .unwrap_or_else(|_| json!({}))
        }
        "pic_box" => {
            let kind = s(arg(a, 0));
            let mut p = prefs(app);
            let mut m = p
                .get("pic_box")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            match jaenan_ui::pic_box_arg(arg(a, 1)) {
                Some(b) => m.insert(kind, json!(b)),
                None => m.remove(&kind),
            };
            p.insert("pic_box".into(), Value::Object(m));
            match crate::store::write_json(&prefs_path(app), &Value::Object(p)) {
                Ok(_) => {
                    load_boxes(app);
                    json!({"ok": true})
                }
                Err(e) => json!({"ok": false, "err": e.to_string()}),
            }
        }
        "notice_info" => json!({"day": null, "week": null}),

        // ── 파일 · 기록 ──
        "recent" => json!(
            app.ui
                .inner
                .lock()
                .unwrap()
                .made
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
        ),
        "job_logs" => json!([]),
        "job_log" => json!({}),

        // ── 실행 ──
        "run" => json!(start_run(
            app,
            s(arg(a, 0)),
            s(arg(a, 1)),
            s(arg(a, 2)),
            arg(a, 3).clone()
        )),
        "stop" => {
            let jid = arg(a, 0).as_u64().unwrap_or(0);
            app.ui.inner.lock().unwrap().stopped.insert(jid);
            app.ui.emit(json!({"t": "job", "id": jid, "state": "stop"}));
            json!(true)
        }
        // 위키 · 설정 판 · 폴더 · 서식 파일 · 카톡 붙이기 등
        _ => return Err(PC_ONLY.into()),
    })
}

/// 다 됐다는 소식 — PC 앱(app/src/api.rs)과 같은 꼴에 `warns`(못 받은 자료 목록 — 웹은 기록 파일이 없어 web.js 가 [자료 기준] 창에 쓴다)
fn done_ev(jid: u64, took: u64, r: &Value, files: Vec<Value>, dt: &str) -> Value {
    json!({"t": "job", "id": jid, "state": "done", "took": took, "files": files, "basis": r["basis"], "base": dt,
           "warn": r["warn"].as_array().map_or(0, |a| a.len()), "warns": r["warn"],
           "lost": jaenan_ui::lost(&r["warn"]), "left": r["left"].as_u64().unwrap_or(0)})
}

fn start_run(app: &Arc<App>, key: String, task: String, dt: String, opts: Value) -> u64 {
    let jid = {
        let mut g = app.ui.inner.lock().unwrap();
        g.n += 1;
        g.n
    };
    let task = if task.is_empty() { key.clone() } else { task };
    let app2 = app.clone();
    tokio::spawn(async move { run_job(app2, jid, key, task, jaenan_ui::tm12(&dt), opts).await });
    jid
}

/// 발표 대기 — PC 앱(api.rs wait_issue)과 같은 규칙(`jaenan_core::wait`). None = 멈춤, Some(다 올라왔나)
async fn wait_issue(
    app: &Arc<App>,
    jid: u64,
    w: &mut jaenan_core::wait::Wait,
    say: impl Fn(String),
) -> Option<bool> {
    let now = || chrono::Local::now().naive_local();
    let stopped = || app.ui.inner.lock().unwrap().stopped.remove(&jid);
    let (mut said, mut ask_at) = (String::new(), w.start);
    loop {
        if stopped() {
            return None;
        }
        let t = now();
        let m = if w.left(t) > 0 {
            w.before_text(t)
        } else if t < ask_at {
            said.clone()
        } else {
            let (net, mut one) = (app.net.clone(), w.clone());
            let (ok, back) = tokio::task::spawn_blocking(move || {
                let p = Arc::new(Mutex::new(crate::fetch::Progress::new("발표 대기")));
                let mut f = crate::fetch::JobFetch::new(net, p);
                f.share = false; // 늘 새로 묻는다
                (one.check(&mut f, t), one)
            })
            .await
            .ok()?;
            *w = back;
            if ok {
                say(w.ready_text());
                return Some(true);
            }
            if t >= w.deadline {
                return Some(false);
            }
            ask_at = now() + chrono::Duration::seconds(jaenan_core::wait::EVERY_S);
            w.waiting_text()
        };
        if m != said {
            say(m.clone());
            said = m;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await; // [멈춤]을 바로 알게
    }
}

/// 팝업으로 띄울 줄 — 로그의 '📢 ' 줄과 답의 notice(못 받은 자료 알림). 겹치면 하나만
fn popups(r: &Value) -> Vec<String> {
    let list = |k: &str| r[k].as_array().into_iter().flatten().map(s);
    let mut out: Vec<String> = vec![];
    for t in list("log")
        .filter_map(|t| t.strip_prefix("📢 ").map(String::from))
        .chain(list("notice").map(|t| t.trim_start_matches("📢 ").to_string()))
    {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

async fn run_job(
    app: Arc<App>,
    jid: u64,
    key: String,
    mut task: String,
    mut dt: String,
    opts: Value,
) {
    let ui = &app.ui;
    let what = jaenan_core::wait::of(&task);
    let name = match what {
        Some(jaenan_core::wait::What::Eve17) => format!("{}(17시 대기)", card_name(&key, &key)),
        Some(jaenan_core::wait::What::Dawn05) => format!("{}(05시 대기)", card_name(&key, &key)),
        None => card_name(&key, &task),
    };
    ui.emit(json!({"t": "job", "id": jid, "name": name, "state": "wait"}));
    let t0 = std::time::Instant::now();
    let fail = |e: String| {
        ui.emit(json!({"t": "log", "id": jid, "text": e.clone()}));
        ui.emit(json!({"t": "job", "id": jid, "state": "fail", "took": t0.elapsed().as_secs(), "text": e}));
    };
    if let Some(k) = what {
        task = key.clone();
        if let Some(mut w) = jaenan_core::wait::Wait::new(k, chrono::Local::now().naive_local()) {
            let say = |m: String| {
                ui.emit(json!({"t": "job", "id": jid, "step": m.clone()}));
            };
            match wait_issue(&app, jid, &mut w, say).await {
                None => return,
                Some(false) => return fail(w.fail_text()),
                Some(true) => {}
            }
            app.net.shared.clear(); // 발표 앞에 받아 둔 옛 답으로 만들지 않게
            app.queue.clear_cache();
            dt = w.base_for(&dt);
        }
    }
    let Some((job, extra)) = job_of(&key, &task) else {
        return fail(format!("'{name}' 은 PC 앱에서만 만듭니다(한글 · 스방 길)"));
    };
    if opts.get("_sample").is_some() {
        return fail("실제 사례 샘플은 PC 앱에서만 만듭니다".into());
    }
    let p = prefs(&app);
    // 옵션 판에 저장된 것(ui_prefs.json) 위에 옵션 창 칸을 얹는다(PC app/src/api.rs 와 같다)
    let mut args = jaenan_ui::cards::prefs_args(
        &p,
        &crate::store::read_json(&app.conf.emergency_prefs),
        &key,
        &dt,
    );
    if let Some(o) = opts.as_object().filter(|o| !o.is_empty()) {
        if let Some(all) = jaenan_ui::cards::remember(&p, &key, o) {
            let mut np = p.clone();
            np.insert("card_opts".into(), Value::Object(all));
            let _ = crate::store::write_json(&prefs_path(&app), &Value::Object(np));
        }
        args.extend(o.clone());
    }
    if let Some(e) = extra.as_object() {
        args.extend(e.clone());
    }
    args.insert("tm".into(), json!(dt));
    if job == "daily" {
        // 1 · 2쪽 원자료 — 그날 고른 것(옵션), 없으면 받아 둔 파일(dailyweb.rs)
        let said = crate::dailyweb::args(&app.conf.config, &p, &dt, &mut args);
        if !said.is_empty() {
            ui.emit(json!({"t": "log", "id": jid, "text": format!("[서버] {said}")}));
        }
    }
    if ui.inner.lock().unwrap().stopped.remove(&jid) {
        return;
    }
    ui.emit(json!({"t": "job", "id": jid, "state": "run", "est": 60.0}));
    ui.emit(json!({"t": "log", "id": jid, "text": format!("[서버] {job} 만들기 — 기준 {dt}")}));
    let r = app.queue.make(job, args).await;
    for (k, p) in jaenan_reports::climate::take_raw() {
        save_ref(&app, &k, &p); // [범위] 창 견본 — 이번에 받은 그림(자르기 전)
    }
    if ui.inner.lock().unwrap().stopped.remove(&jid) {
        return; // 멈춘 것 — 서버는 마저 만들어 캐시에 둔다(다시 누르면 바로)
    }
    let took = t0.elapsed().as_secs();
    match r {
        Ok(r) => {
            for n in popups(&r) {
                ui.emit(json!({"t": "notice", "id": jid, "kind": "warn", "title": name.clone(), "text": n, "sticky": true}));
            }
            for l in r["log"].as_array().into_iter().flatten() {
                ui.emit(json!({"t": "log", "id": jid, "text": format!("[서버] {}", s(l))}));
            }
            if !r["ok"].as_bool().unwrap_or(false) {
                return fail(app.mask(&s(&r["error"])));
            }
            let files: Vec<Value> = r["names"]
                .as_array()
                .into_iter()
                .flatten()
                .map(s)
                .map(|n| {
                    let shown = jaenan_ui::local_name(&n, job);
                    let ext = n.rsplit('.').next().unwrap_or("").to_lowercase();
                    json!({"path": format!("files/{}", crate::routes::pct(&n)), "name": shown, "ext": ext,
                           "mtime": chrono::Local::now().timestamp()})
                })
                .collect();
            {
                let mut g = ui.inner.lock().unwrap();
                for f in files.iter().rev() {
                    g.made.push_front(f.clone());
                }
                g.made.truncate(30);
            }
            ui.emit(done_ev(jid, took, &r, files, &dt));
        }
        Err(RunError::Waiting(st)) => fail(format!("17시 발표를 기다리는 중 — {st}")),
        Err(RunError::NotPorted(w)) => fail(format!("아직 Rust 서버에 없는 기능 — {w}")),
        Err(RunError::Failed(e)) => fail(app.mask(&e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 못 받은 자료 알림은 웹에서도 팝업 — 📢 줄과 겹치면 한 번만, 정상이면 없다
    #[test]
    fn 알림은_웹에서도_팝업() {
        let r = json!({"log": ["[서버] x", "📢 특보 없음", "움짤 6장 중 1장"], "notice": ["움짤 6장 중 1장", "📢 특보 없음"]});
        assert_eq!(popups(&r), ["특보 없음", "움짤 6장 중 1장"]);
        assert!(popups(&json!({"log": ["[서버] x"], "notice": []})).is_empty());
    }

    /// 통째로 못 받은 자료는 이름까지, 일부만 못 받은 것은 수만(빨간 점) — 정상인 날에는 둘 다 빈다
    #[test]
    fn 완료_소식에_못_받은_자료가_실린다() {
        let r = json!({"basis": [{"name": "기상특보", "at": "12.27. 06:43 기준"}], "left": 2, "warn": [
            {"label": "통보문", "fail": 3, "total": 3, "why": "HTTP 502"},
            {"label": "기상특보", "fail": 1, "total": 9, "why": "HTTP 504"}]});
        let e = done_ev(7, 12, &r, vec![], "202612270600");
        assert_eq!(e["lost"], json!(["통보문"]));
        assert_eq!((e["warn"].as_u64(), e["left"].as_u64()), (Some(2), Some(2)));
        assert_eq!(e["warns"].as_array().unwrap().len(), 2);
        assert_eq!(e["basis"][0]["at"], "12.27. 06:43 기준");
        let ok = done_ev(
            8,
            12,
            &json!({"basis": [], "warn": [], "left": 0}),
            vec![],
            "202612270600",
        );
        assert_eq!(
            (&ok["lost"], ok["warn"].as_u64(), ok["left"].as_u64()),
            (&json!([]), Some(0), Some(0))
        );
    }
}
