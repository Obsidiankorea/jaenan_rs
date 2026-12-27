//! 화면(webui/static/app.js)이 부르는 것 — 파이썬 `webui/app.py` 의 `Api` 메서드와 같은 이름 · 같은 답 꼴.
//!
//! 1단계(서버에 맡기는 얇은 앱): 보고서는 모두 서버 `/api/run` 으로. 이 PC 에서 하던 것(한글 · 스방 · 카톡보고 ·
//! 06시 입력)과 설정 판(`panels` · `p`)은 아직 없다 — 부르면 까닭을 글로 돌려준다(화면은 그대로 뜬다).

use crate::{home, server};
use chrono::Local;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

const EXT: [&str; 6] = ["hwp", "hwpx", "png", "gif", "zip", "html"];
const URL_OK: [&str; 4] = [
    "www.weather.go.kr",
    "weather.go.kr",
    "gisang.day",
    "report.gisang.day",
];
const JOBLOG_KEEP: usize = 100;
const NOT_YET: &str = "Rust 판 1단계에는 아직 없습니다";

#[derive(Default)]
pub struct State {
    inner: Mutex<Inner>,
}

/// 동시에 만들기 문(`jaenan_core::parallel`) — 설정 › 자료 받는 곳 '동시에 만들기'(`report_parallel`, 기본 1 = 예전처럼 하나씩).
/// 작업을 시작할 때마다 설정을 다시 읽어 한도를 맞춘다(환경변수 `GN_REPORT_PARALLEL` 이 이긴다, 메모리 한도로 막는다)
static GATE: std::sync::LazyLock<jaenan_core::parallel::Gate> =
    std::sync::LazyLock::new(|| jaenan_core::parallel::Gate::new(1));

/// 지금 쓸 동시 수 — (고른 수, 어디서, 쓰는 수, 메모리로 막는 수)
pub fn parallel_now() -> (usize, &'static str, usize, usize) {
    use jaenan_core::parallel as par;
    let env = std::env::var(par::ENV_KEY).ok();
    let (n, from) = par::resolve(env.as_deref(), &home::prefs(), 1);
    let cap = par::mem_cap();
    (n, from, par::effective(n, cap), cap)
}

#[derive(Default)]
struct Inner {
    n: u64,
    made: HashSet<PathBuf>,
    stopped: HashSet<u64>,
    running: HashMap<u64, tauri::async_runtime::JoinHandle<()>>,
    maximized: bool,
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

/// 화면 하나가 부르는 문 — `invoke('api', {name, args})`
#[tauri::command]
pub async fn api(
    app: AppHandle,
    window: WebviewWindow,
    name: String,
    args: Vec<Value>,
) -> Result<Value, String> {
    let st = app.state::<State>();
    let a = &args[..];
    Ok(match name.as_str() {
        // ── 창 ──
        "minimize" => {
            let _ = window.minimize();
            Value::Null
        }
        "maximize" => {
            let mut g = st.inner.lock().unwrap();
            let on = a.first().and_then(|v| v.as_bool()).unwrap_or(!g.maximized);
            let _ = if on {
                window.maximize()
            } else {
                window.unmaximize()
            };
            g.maximized = on;
            json!(on)
        }
        "close" => {
            let _ = window.close();
            Value::Null
        }
        "drag" => {
            let _ = window.start_dragging();
            Value::Null
        }
        "pick_folder" => {
            let f = app.dialog().file().blocking_pick_folder();
            json!(f.map(|p| p.to_string()).unwrap_or_default())
        }
        "pick_file" => {
            // (시작 폴더, ["이름 (*.a;*.b)", …]) — 둘 다 없어도 된다
            let mut d = app.dialog().file();
            let dir = s(arg(a, 0));
            if !dir.is_empty() && std::path::Path::new(&dir).is_dir() {
                d = d.set_directory(dir);
            }
            for f in arg(a, 1)
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f.as_str())
            {
                let (name, pat) = f.split_once('(').unwrap_or((f, ""));
                let exts: Vec<&str> = pat
                    .trim_end_matches(')')
                    .split(';')
                    .filter_map(|x| x.trim().strip_prefix("*."))
                    .filter(|x| *x != "*")
                    .collect();
                if !exts.is_empty() {
                    d = d.add_filter(name.trim(), &exts);
                }
            }
            let f = d.blocking_pick_file();
            json!(f.map(|p| p.to_string()).unwrap_or_default())
        }
        "copy_text" => json!(app.clipboard().write_text(s(arg(a, 0))).is_ok()),

        // ── 처음 ──
        "init" => init(),
        // 보고서 엔진은 rhwp 하나(Rust 판 — 판에서 고르기 뺌). 누르면 그대로 rhwp 를 돌려준다
        "engine" => {
            json!({"engine": "rhwp", "want": "rhwp", "rhwp": [true, "이 PC 에서 한글 없이(Rust · rhwp)"], "pc": crate::local::LOCAL_JOBS})
        }
        "servers" => {
            let (ok, sec) = server::health().await;
            let url = home::server_url();
            let host = url.split("://").nth(1).unwrap_or(&url).to_string();
            json!([{"host": host, "url": url, "use": "보고서 서버(이 앱의 보고서는 모두 여기서)", "ok": ok, "sec": sec}])
        }
        "app_update" => tauri::async_runtime::spawn_blocking(crate::update::check_and_download)
            .await
            .unwrap_or_else(|_| json!({"state": "error"})),
        "update_apply" => json!(crate::update::apply()),
        "legacy" => json!(false),
        // 판 — 설치판은 Velopack 판(v2026.11.27.1500 꼴), 개발 빌드는 '개발판'
        "app_version" => json!(crate::update::current_version().unwrap_or_else(|| "개발판".into())),
        // 기능개선요청 게시판 — 기상 서버 /api/requests(모두가 같은 목록)
        // 실제 사례 샘플 목록(기능 키) — samples/index.json
        "samples" => json!(crate::sample::list(&s(arg(a, 0)))),
        "req_list" => match server::get_json("/api/requests", 10).await {
            Ok(v) => v,
            Err(e) => json!({"ok": false, "error": e}),
        },
        "req_post" => {
            let mut b = arg(a, 0).clone();
            if b.get("who")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .is_empty()
            {
                b["who"] = json!(
                    std::env::var("COMPUTERNAME")
                        .or_else(|_| std::env::var("USER"))
                        .unwrap_or_default()
                );
            }
            match server::post_json("/api/requests", &b, 10).await {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        // ── 자료 ──
        "alerts" => crate::alerts::list(&s(arg(a, 0))).await,
        "phrases" => match server::get_json("/api/phrases/meeting", 20).await {
            Ok(v) => {
                json!({"유의사항": v.get("유의사항").cloned().unwrap_or(json!([])), "조치계획": v.get("조치계획").cloned().unwrap_or(json!([]))})
            }
            Err(_) => json!({"유의사항": [], "조치계획": []}),
        },
        "typhoon_now" => json!({"ok": false, "list": []}),
        // 그림 칸 범위 — 미리보기(자르기 전) · 저장
        // 하천 주요지점별 수위 — 상황판단회의 표와 같은 지점 · 값(지도 서버가 10분마다 받아 둔 것)
        "river_now" => tauri::async_runtime::spawn_blocking(|| {
            let mut f = crate::kma::JobFetch::default();
            let mut ctx = jaenan_core::Ctx {
                tm: jaenan_ui::tm12(""),
                now: crate::sample::now(),
                kind: jaenan_core::Kind::Weather,
                fetch: &mut f,
            };
            let url = format!(
                "{}/api/river",
                crate::home::server_url().trim_end_matches('/')
            );
            jaenan_ui::river(&mut ctx, Some(&url))
        })
        .await
        .unwrap_or_else(|_| json!({"ok": false, "err": "수위를 못 받았습니다"})),
        "slot_preview" | "pic_box" if !jaenan_ui::pic_kind_ok(&s(arg(a, 0))) => {
            json!({"ok": false, "err": "모르는 그림 종류"})
        }
        "slot_preview" => {
            let (kind, dt) = (s(arg(a, 0)), s(arg(a, 1)));
            tauri::async_runtime::spawn_blocking(move || crate::local::slot_preview(&kind, &dt))
                .await
                .unwrap_or_else(|_| json!({}))
        }
        "pic_box" => {
            let b: Option<[f64; 4]> = arg(a, 1)
                .as_array()
                .map(|v| v.iter().filter_map(|x| x.as_f64()).collect::<Vec<_>>())
                .filter(|v| v.len() == 4)
                .map(|v| [v[0], v[1], v[2], v[3]]);
            match crate::local::set_pic_box(&s(arg(a, 0)), b) {
                Ok(()) => json!({"ok": true}),
                Err(e) => json!({"ok": false, "err": e}),
            }
        }
        // 옵션 창 미리 채우기 — 제목 · 기간(key, 기준 YYYYMMDDHHMM, {kinds, typ})
        "defaults" => {
            let (key, dt, o) = (s(arg(a, 0)), s(arg(a, 1)), arg(a, 2).clone());
            tauri::async_runtime::spawn_blocking(move || crate::local::defaults(&key, &dt, &o))
                .await
                .unwrap_or_else(|_| json!({}))
        }
        // [서식 변경] — 보고서 서식을 내 서식 사본으로 베껴 한글(기본 앱)로 연다(src/tpl.rs)
        "templates" => {
            let key = s(arg(a, 0));
            tauri::async_runtime::spawn_blocking(move || crate::tpl::list(&key))
                .await
                .unwrap_or_else(|_| json!([]))
        }
        "open_template" => match crate::tpl::ensure(&s(arg(a, 0))) {
            Ok((p, made)) => match app.opener().open_path(p.to_string_lossy(), None::<&str>) {
                Ok(_) => json!({"ok": true, "made": made, "path": p}),
                Err(e) => {
                    json!({"ok": false, "err": format!("서식을 열 프로그램이 없습니다(한글) — {e}"), "path": p})
                }
            },
            Err(e) => json!({"ok": false, "err": e}),
        },
        "reset_template" => match crate::tpl::reset(&s(arg(a, 0))) {
            Ok(p) => json!({"ok": true, "moved": p}),
            Err(e) => json!({"ok": false, "err": e}),
        },
        "template_dir" => {
            let d = crate::tpl::dir();
            let _ = std::fs::create_dir_all(&d);
            json!(
                app.opener()
                    .open_path(d.to_string_lossy(), None::<&str>)
                    .is_ok()
            )
        }
        "brief_sample" => {
            let save = args.first().and_then(|v| v.as_bool()).unwrap_or(false);
            match tauri::async_runtime::spawn_blocking(move || crate::local::brief_sample(save))
                .await
                .map_err(|e| e.to_string())?
            {
                Ok(p) => {
                    let target = if save {
                        p.parent().map(|d| d.to_path_buf()).unwrap_or(p.clone())
                    } else {
                        p.clone()
                    };
                    let _ = app
                        .opener()
                        .open_path(target.to_string_lossy(), None::<&str>);
                    json!({"ok": true, "path": p, "name": p.file_name().map(|x| x.to_string_lossy()).unwrap_or_default()})
                }
                Err(e) => json!({"ok": false, "err": e}),
            }
        }

        // ── 설정 판 ──
        "panels" => json!(crate::panels::list()),
        "p" => {
            let rest = a
                .get(2)
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            match crate::panels::call(&app, &s(arg(a, 0)), &s(arg(a, 1)), &rest).await {
                Ok(v) => json!({"ok": true, "v": v}),
                Err(e) => json!({"ok": false, "err": e}),
            }
        }

        // ── 위키(src/wiki.rs) ──
        "wiki" => crate::wiki::read().await,
        "wiki_status" => {
            let mut st = crate::wiki::status(true).await;
            st["ok"] = json!(true);
            st
        }
        "wiki_update" => match crate::wiki::update().await {
            Ok(mut st) => {
                st["ok"] = json!(true);
                st
            }
            Err(e) => json!({"ok": false, "err": e}),
        },
        // 볼트 고르기 · 위키 설정 창(src/wiki.rs settings · set_vault)
        "wiki_settings" => crate::wiki::settings(),
        "wiki_set_vault" => crate::wiki::set_vault(&s(arg(a, 0)), &s(arg(a, 1)))
            .unwrap_or_else(|e| json!({"err": e})),
        "wiki_forget_vault" => {
            crate::wiki::forget_vault(&s(arg(a, 0))).unwrap_or_else(|e| json!({"err": e}))
        }
        "wiki_dir_check" => crate::wiki::dir_check(&s(arg(a, 0))),
        "wiki_pull" => crate::wiki::pull_now().await,
        "wiki_ai_pack" => {
            let out =
                home::out_dir().join(Local::now().format("위키_AI용_%Y%m%d_%H%M").to_string());
            match crate::wiki::ai_pack(&out) {
                Ok(r) => {
                    let _ = app.opener().open_path(out.to_string_lossy(), None::<&str>);
                    json!({"ok": true, "dir": r["dir"], "files": r["files"], "pages": r["pages"]})
                }
                Err(e) => json!({"ok": false, "err": e}),
            }
        }
        "wiki_ai_prompt" => crate::wiki::ai_prompt(),
        // [AI 편집] — 말로 적은 고치기를 서버 AI 가 위키 근거로 고친 안으로(src/wiki.rs ai_*). 저장은 wiki_save 그대로
        "wiki_ai_ready" => crate::wiki::ai_ready().await,
        "wiki_ai_edit" => crate::wiki::ai_edit(&s(arg(a, 0)), &s(arg(a, 1))).await,
        // 고치기(src/wiki.rs) — 글 원문 · 저장 · 고친 글 올리기 · 진짜 옵시디언으로 열기
        "wiki_note" => crate::wiki::get(&s(arg(a, 0))),
        "wiki_save" => crate::wiki::save(&s(arg(a, 0)), &s(arg(a, 1)), &s(arg(a, 2))).await,
        "wiki_pending" => json!({"ok": true, "list": crate::wiki::pending()}),
        "wiki_push" => crate::wiki::push().await,
        // 관리자 — 로그인하면 고친 글이 검토 없이 원본 · git 에(src/wiki.rs admin_*)
        "wiki_admin" => crate::wiki::admin(),
        "wiki_admin_login" => crate::wiki::admin_login(&s(arg(a, 0)), &s(arg(a, 1))).await,
        "wiki_admin_passwd" => {
            crate::wiki::admin_passwd(&s(arg(a, 0)), &s(arg(a, 1)), &s(arg(a, 2))).await
        }
        "wiki_admin_logout" => crate::wiki::admin_logout(),
        "wiki_obsidian" => match crate::wiki::obsidian_uri(&s(arg(a, 0))) {
            Ok(u) => match app.opener().open_url(&u, None::<&str>) {
                Ok(_) => json!({"ok": true}),
                Err(e) => json!({"ok": false, "err": format!("옵시디언을 열지 못했습니다 — {e}")}),
            },
            Err(e) => json!({"ok": false, "err": e}),
        },
        "wiki_open_vault" => {
            let v = crate::wiki::vault_dir();
            json!(
                v.is_dir()
                    && app
                        .opener()
                        .open_path(v.to_string_lossy(), None::<&str>)
                        .is_ok()
            )
        }

        // ── 파일 · 기록 ──
        "recent" => {
            let fs = recent_files(&save_dirs(), 8, 2);
            let mut g = st.inner.lock().unwrap();
            for f in &fs {
                g.made.insert(PathBuf::from(s(&f["path"])));
            }
            json!(fs)
        }
        "open_file" => {
            let p = PathBuf::from(s(arg(a, 0)));
            // 만든 파일, 또는 받은 원문서(소방 · 행안부 한글 파일) — 한글 파일만 연다(실행 파일은 열지 않게)
            let hwp = p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("hwp") || e.eq_ignore_ascii_case("hwpx"));
            let ok = (st.inner.lock().unwrap().made.contains(&p) || hwp) && p.is_file();
            json!(
                ok && app
                    .opener()
                    .open_path(p.to_string_lossy(), None::<&str>)
                    .is_ok()
            )
        }
        // [저장폴더로 이동] — 기상 · 일일상황보고를 공통 폴더의 그 달 자리로(shelf.rs). 만든 파일만
        "shelf_info" | "shelf_put" => {
            let p = PathBuf::from(s(arg(a, 0)));
            if !st.inner.lock().unwrap().made.contains(&p) {
                json!({"ok": false, "err": "이 앱에서 만든 파일만 옮깁니다"})
            } else if name == "shelf_info" {
                crate::shelf::info(&p)
            } else {
                let r = crate::shelf::put(&p, &s(arg(a, 1)));
                if r["ok"] == json!(true) {
                    let mut g = st.inner.lock().unwrap();
                    g.made.insert(PathBuf::from(s(&r["path"])));
                }
                r
            }
        }
        "shelf_root" => {
            let f = app.dialog().file().blocking_pick_folder();
            crate::shelf::set_root(&s(arg(a, 0)), &f.map(|p| p.to_string()).unwrap_or_default())
        }
        "open_url" => {
            let u = s(arg(a, 0));
            let host = u
                .strip_prefix("https://")
                .and_then(|r| r.split(['/', '?', '#']).next())
                .unwrap_or("");
            json!(URL_OK.contains(&host) && app.opener().open_url(&u, None::<&str>).is_ok())
        }
        // 통보문(부울경) PDF — 링크만(받지 않는다, notice.rs). 최신 발표 시각 / 그 주소를 브라우저로. 종류 "day"(단기) · "week"(중기)
        "notice_info" => {
            use crate::notice::{Kind, latest};
            json!({"day": latest(Kind::Day).0, "week": latest(Kind::Week).0})
        }
        "notice_open" => {
            let (tm, url) = crate::notice::latest(crate::notice::Kind::parse(&s(arg(a, 0))));
            json!({"ok": app.opener().open_url(&url, None::<&str>).is_ok(), "tm": tm, "url": url})
        }
        "open_folder" => open_dir(&app, home::out_dir()),
        "open_logs" => open_dir(&app, home::joblog_dir()),
        "job_logs" => json!(job_logs(50)),
        "job_log" => job_log(&s(arg(a, 0))),

        // ── 실행 ──
        "run" => json!(start_run(
            &app,
            s(arg(a, 0)),
            s(arg(a, 1)),
            s(arg(a, 2)),
            arg(a, 3).clone()
        )),
        "stop" => {
            let jid = arg(a, 0).as_u64().unwrap_or(0);
            let mut g = st.inner.lock().unwrap();
            g.stopped.insert(jid);
            if let Some(h) = g.running.remove(&jid) {
                h.abort(); // 서버는 마저 만들지만 받지 않는다(서버 캐시에 남아 다시 누르면 바로 온다)
                let _ = app.emit("ev", json!({"t": "job", "id": jid, "state": "stop"}));
            }
            json!(true)
        }
        other => return Err(format!("{NOT_YET}: {other}")),
    })
}

fn open_dir(app: &AppHandle, d: PathBuf) -> Value {
    let _ = std::fs::create_dir_all(&d);
    json!(
        app.opener()
            .open_path(d.to_string_lossy(), None::<&str>)
            .is_ok()
    )
}

// ── 카드 ────────────────────────────────────────────────────────────
// 카드 목록 · 작업 이름 · 기억한 옵션은 jaenan-ui(웹 입구와 같은 한 벌). 여기는 이 PC 설정 파일을 읽고 쓰는 것만

use jaenan_ui::cards::{card_name, job_of};

fn init() -> Value {
    let (features, server) = jaenan_ui::cards::cards(&home::prefs(), &crate::local::LOCAL_JOBS);
    json!({
        "now": Local::now().format("%Y%m%d%H%M").to_string(),
        "features": features,
        "server": server,
        "version": crate::update::current_version().map(|v| format!("v{v}")).unwrap_or_else(|| format!("Rust {}", env!("CARGO_PKG_VERSION"))),
        "bangjae": crate::bangjae::reachable(), // 행망 — 스방 서버에 닿나(왼쪽 위 '행망' 점)
    })
}

/// 고른 옵션(choice · multi)을 main_prefs.json `card_opts` 에 기억
fn remember_opts(key: &str, args: &Map<String, Value>) {
    if let Some(all) = jaenan_ui::cards::remember(&home::prefs(), key, args) {
        let _ = crate::panels::save(Map::from_iter([(
            "card_opts".to_string(),
            Value::Object(all),
        )]));
    }
}

fn prefs_args(key: &str, tm: &str) -> Map<String, Value> {
    jaenan_ui::cards::prefs_args(&home::prefs(), &home::emergency_prefs(), key, tm)
}

// ── 실행 ────────────────────────────────────────────────────────────

fn start_run(app: &AppHandle, key: String, task: String, dt: String, opts: Value) -> u64 {
    let st = app.state::<State>();
    let jid = {
        let mut g = st.inner.lock().unwrap();
        g.n += 1;
        g.n
    };
    let task = if task.is_empty() { key.clone() } else { task };
    let mut dt: String = dt.chars().filter(|c| c.is_ascii_digit()).take(12).collect();
    if dt.is_empty() {
        dt = Local::now().format("%Y%m%d%H%M").to_string();
    }
    let app2 = app.clone();
    let h = tauri::async_runtime::spawn(async move {
        run_job(app2, jid, key, task, dt, opts).await;
    });
    st.inner.lock().unwrap().running.insert(jid, h);
    jid
}

/// 발표 대기(`jaenan_core::wait`) — 그 시각까지 기다렸다가 30초마다 묻는다. 벽시계로 본다(PC 가 잠들었다 깨도 맞게).
/// `say(글, 기록에도)` → 다 올라왔나
async fn wait_issue(w: &mut jaenan_core::wait::Wait, mut say: impl FnMut(String, bool)) -> bool {
    /// 나눠 받기(2분 기억)를 거치지 않고 늘 새로 묻는다
    struct Fresh;
    impl jaenan_core::Fetch for Fresh {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            tauri::async_runtime::block_on(crate::kma::get(url))
        }
    }
    let now = || Local::now().naive_local();
    let mut first = true;
    while w.left(now()) > 0 {
        say(w.before_text(now()), first);
        first = false;
        let s = w.left(now()).clamp(1, jaenan_core::wait::EVERY_S);
        tokio::time::sleep(std::time::Duration::from_secs(s as u64)).await;
    }
    let mut seen = String::new();
    loop {
        let mut one = w.clone();
        let Ok((ok, back)) =
            tauri::async_runtime::spawn_blocking(move || (one.check(&mut Fresh, now()), one)).await
        else {
            return false;
        };
        *w = back;
        if ok {
            say(w.ready_text(), true);
            return true;
        }
        if now() >= w.deadline {
            return false;
        }
        say(w.waiting_text(), seen != w.text()); // 기록에는 바뀐 때만
        seen = w.text();
        tokio::time::sleep(std::time::Duration::from_secs(
            jaenan_core::wait::EVERY_S as u64,
        ))
        .await;
    }
}

/// 이 PC 에서 만드는 보고서의 단계(`jaenan_core::steps`) — 진행 칸 글로 바로 보이고, 끝나면 단계별 시간 한 줄
#[derive(Clone, Default)]
struct StepLog(std::sync::Arc<Mutex<Vec<(String, std::time::Instant)>>>);

impl StepLog {
    /// 일꾼 스레드에 걸 함수 — 단계를 적고 화면 진행 칸(step)에 보낸다
    fn hook(&self, app: &AppHandle, jid: u64) -> impl FnMut(&str) + 'static {
        let (me, app) = (self.clone(), app.clone());
        move |s: &str| {
            if let Ok(mut v) = me.0.lock() {
                v.push((s.to_string(), std::time::Instant::now()));
            }
            let _ = app.emit("ev", json!({"t": "job", "id": jid, "step": s}));
        }
    }

    /// '[단계] 특보 이력 12.3초 · 강수 표 40.1초' — 1초 못 되는 단계는 뺀다. 단계가 없으면 None
    fn line(&self) -> Option<String> {
        let v = self.0.lock().ok()?;
        jaenan_ui::step_line(&v, std::time::Instant::now())
    }
}

async fn run_job(app: AppHandle, jid: u64, key: String, task: String, dt: String, opts: Value) {
    let what = jaenan_core::wait::of(&task);
    let name = match what {
        Some(jaenan_core::wait::What::Eve17) => format!("{}(17시 대기)", card_name(&key, &key)),
        Some(jaenan_core::wait::What::Dawn05) => format!("{}(05시 대기)", card_name(&key, &key)),
        None => card_name(&key, &task),
    };
    let ev = |d: Value| {
        let _ = app.emit("ev", d);
    };
    ev(json!({"t": "job", "id": jid, "name": name, "state": "wait"}));
    let mut log = JobLog::new(
        if key == task {
            key.clone()
        } else {
            format!("{key}-{task}")
        },
        &name,
    );
    // 발표 대기 — 기다리는 동안은 다른 보고서를 막지 않는다(차례 자물쇠 앞에서 기다림)
    let (task, dt) = match what {
        None => (task, dt),
        Some(k) => match jaenan_core::wait::Wait::new(k, Local::now().naive_local()) {
            None => {
                log.add("[05시 대기] 06시가 지나 기다리지 않고 바로 만든다");
                (key.clone(), dt)
            }
            Some(mut w) => {
                let ok = wait_issue(&mut w, |m, keep| {
                    ev(json!({"t": "job", "id": jid, "step": m.clone()}));
                    if keep {
                        ev(json!({"t": "log", "id": jid, "text": m.clone()}));
                        log.add(&m);
                        // 기다리는 중에 앱을 닫거나 멈춰도 어디까지 봤는지 남는다
                        log.save(json!({"state": "stop", "text": format!("기다리다 멈춤 — {m}")}));
                    }
                })
                .await;
                if !ok {
                    let m = w.fail_text();
                    let _ = app.emit("ev", json!({"t": "notice", "kind": "warn", "title": name.clone(), "text": m.clone(), "sticky": true}));
                    log.add(&m);
                    let file = log.save(json!({"state": "fail", "text": m}));
                    ev(
                        json!({"t": "job", "id": jid, "state": "fail", "took": 0.0, "text": m, "log": file}),
                    );
                    app.state::<State>()
                        .inner
                        .lock()
                        .unwrap()
                        .running
                        .remove(&jid);
                    return;
                }
                crate::kma::SHARED.clear(); // 발표 앞에 받아 둔 옛 답으로 만들지 않게
                log.save(json!({"state": "run", "text": ""}));
                (key.clone(), w.base_for(&dt))
            }
        },
    };
    let st = app.state::<State>();
    GATE.set_limit(parallel_now().2);
    let _turn = GATE.enter().await; // 동시에 만들기 — 한도가 차면 앞 작업이 끝나기를 기다린다(화면 '대기')
    if st.inner.lock().unwrap().stopped.remove(&jid) {
        ev(json!({"t": "job", "id": jid, "state": "stop"}));
        return;
    }
    log.t0 = std::time::Instant::now(); // 걸린 시간은 만들기부터(기다린 시간 빼고)
    let t0 = std::time::Instant::now();
    ev(json!({"t": "job", "id": jid, "state": "run", "est": 60.0}));
    // '📢 ' 로 시작하는 줄은 로그와 함께 팝업으로도(특보 없음 · 현재기온 대신 채움 등 — 사람이 꼭 봐야 할 것)
    let push = |log: &mut JobLog, m: String| {
        log.add(&m);
        if let Some(t) = m.strip_prefix("📢 ") {
            let _ = app.emit("ev", json!({"t": "notice", "kind": "warn", "title": name.clone(), "text": t, "sticky": true}));
        }
        let _ = app.emit("ev", json!({"t": "log", "id": jid, "text": m}));
    };

    // 실제 사례 샘플 — 옵션의 _sample(파일 이름)이면 그 녹화를 재생해 만든다(src/sample.rs). 기준 시각은 녹화 때
    let smp: Option<String> = opts
        .get("_sample")
        .and_then(|v| v.as_str())
        .map(String::from);
    let opts = {
        let mut o = opts.clone();
        if let Some(m) = o.as_object_mut() {
            m.remove("_sample");
        }
        o
    };
    // 샘플이면 녹화를 켜고, 아니면 그대로 — 결과에 '녹화에 없던 자료' 수를 로그로
    fn wrap<T>(
        smp: &Option<String>,
        tm: &str,
        steps: impl FnMut(&str) + 'static,
        f: impl FnOnce(&str) -> T,
    ) -> Result<(T, usize), String> {
        let _w = jaenan_core::steps::watch(steps); // 보고서 단계 → 진행 칸 글 · 단계별 시간
        match smp {
            Some(file) => crate::sample::run(file, f),
            None => Ok((f(tm), 0)),
        }
    }
    if let Some(f) = &smp {
        push(
            &mut log,
            format!("[샘플] {f} — 지난 사례를 녹화한 자료로 만든다(기상청에 묻지 않음)"),
        );
        match crate::sample::ensure(f).await {
            Ok(Some(kb)) => push(
                &mut log,
                format!("[샘플] 처음이라 클라우드에서 받음 {kb}KB — 다음부터는 바로"),
            ),
            Ok(None) => {}
            Err(e) => push(&mut log, format!("[샘플] {e}")),
        }
    }

    let steps = StepLog::default(); // 이 PC 에서 만드는 보고서의 단계 · 시간(서버 길은 서버 로그)
    let result: Result<(Vec<PathBuf>, Value), String> = async {
        let (job, extra) = job_of(&key, &task)
            .ok_or_else(|| format!("{NOT_YET} — '{name}' 은 이 PC 길(한글 · 스방)만 있습니다"))?;
        // 3단계 — 옮긴 보고서는 이 PC 에서(Rust core · reports). 나머지는 서버
        if task == key && matches!(job, "weather" | "daily") {
            let kind = if job == "weather" {
                jaenan_core::Kind::Weather
            } else {
                jaenan_core::Kind::Daily
            };
            let (tm, sm) = (dt.clone(), smp.clone());
            let hook = steps.hook(&app, jid);
            let (r, missed) = tauri::async_runtime::spawn_blocking(move || {
                wrap(&sm, &tm, hook, |t| crate::local::situation(kind, t))
            })
            .await
            .map_err(|e| e.to_string())??;
            if missed > 0 {
                push(
                    &mut log,
                    format!("[샘플] 녹화에 없던 자료 {missed}개 — 그 칸은 비어 있을 수 있음"),
                );
            }
            let (file, lines) = r?;
            let meta = meta_of(&lines, &dt);
            for l in lines {
                push(&mut log, l);
            }
            push(&mut log, format!("만듦 {}", file.display()));
            return Ok((vec![file], meta));
        }
        // 옵션 판(⚙)에 저장된 것 위에 옵션 창 칸을 얹는다 — 호우 대처상황 보고처럼 판(기간 · 이름)과 창(제목)이 같이 있는 카드
        let mut args = prefs_args(&key, &dt);
        if let Some(o) = opts.as_object().filter(|o| !o.is_empty()) {
            if smp.is_none() {
                remember_opts(&key, o); // 샘플 인자(지난 태풍 번호 등)는 기억하지 않는다
            }
            args.extend(o.clone());
        }
        if let Some(e) = extra.as_object() {
            args.extend(e.clone());
        }
        if task == key || matches!(job, "forecast" | "rain" | "combo" | "gif") {
            let (job2, tm, a) = (job.to_string(), dt.clone(), Value::Object(args.clone()));
            let hook = steps.hook(&app, jid);
            let (pr, missed) = tauri::async_runtime::spawn_blocking({
                let (j, t, a, sm) = (job2.clone(), tm.clone(), a.clone(), smp.clone());
                move || wrap(&sm, &t, hook, |t| crate::local::pics(&j, t, &a))
            })
            .await
            .map_err(|e| e.to_string())??;
            if pr.is_some() && missed > 0 {
                push(
                    &mut log,
                    format!("[샘플] 녹화에 없던 자료 {missed}개 — 그 칸은 비어 있을 수 있음"),
                );
            }
            if let Some(r) = pr {
                let (files, lines) = r?;
                let meta = meta_of(&lines, &dt);
                for l in lines {
                    push(&mut log, l);
                }
                for f in &files {
                    push(&mut log, format!("만듦 {}", f.display()));
                }
                // 카톡보고 — 글(txt)을 바로 연다(메모장 등에서 고쳐 카톡에 붙여 넣기)
                if job == "kakao"
                    && let Some(t) = files
                        .iter()
                        .find(|p| p.extension().is_some_and(|x| x == "txt"))
                {
                    let _ = app.opener().open_path(t.to_string_lossy(), None::<&str>);
                }
                return Ok((files, meta));
            }
            let sm = smp.clone();
            let hook = steps.hook(&app, jid);
            let (cr, missed) = tauri::async_runtime::spawn_blocking(move || {
                wrap(&sm, &tm, hook, |t| crate::local::climate(&job2, t, &a))
            })
            .await
            .map_err(|e| e.to_string())??;
            if cr.is_some() && missed > 0 {
                push(
                    &mut log,
                    format!("[샘플] 녹화에 없던 자료 {missed}개 — 그 칸은 비어 있을 수 있음"),
                );
            }
            if let Some(r) = cr {
                let (file, lines) = r?;
                let meta = meta_of(&lines, &dt);
                for l in lines {
                    push(&mut log, l);
                }
                push(&mut log, format!("만듦 {}", file.display()));
                return Ok((vec![file], meta));
            }
        }
        if smp.is_some() {
            return Err("이 보고서는 샘플로 만들 수 없습니다(이 PC 에서 만드는 보고서만)".into());
        }
        args.insert("tm".into(), json!(dt));
        push(
            &mut log,
            format!(
                "[서버] {} 에 맡김 — {job} {}",
                home::server_url(),
                Value::Object(args.clone())
            ),
        );
        let r = server::run(job, &Value::Object(args), |n| {
            let m =
                format!("[서버] 아직 만드는 중 — 다시 묻기 {n}번째(바깥 주소는 100초마다 끊긴다)");
            log.add(&m);
            let _ = app.emit("ev", json!({"t": "log", "id": jid, "text": m}));
        })
        .await?;
        for l in r["log"].as_array().into_iter().flatten() {
            push(&mut log, format!("[서버] {}", s(l)));
        }
        let mut files = vec![];
        let out = home::out_dir();
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let names: Vec<String> = r["names"].as_array().into_iter().flatten().map(s).collect();
        for (i, u) in r["files"]
            .as_array()
            .into_iter()
            .flatten()
            .map(s)
            .enumerate()
        {
            let bytes = server::download(&u).await?;
            let q = unique(
                &out,
                &local_name(names.get(i).map(|x| x.as_str()).unwrap_or(""), job),
            );
            std::fs::write(&q, bytes).map_err(|e| format!("저장 못 함 — {e}"))?;
            push(&mut log, format!("받음 {}", q.display()));
            files.push(q);
        }
        // 카톡보고 — 받은 글(txt)을 바로 연다(메모장 등에서 고쳐 카톡에 붙여 넣기). 파이썬 판 파일로두기 와 같다
        if job == "kakao"
            && let Some(t) = files
                .iter()
                .find(|p| p.extension().is_some_and(|x| x == "txt"))
        {
            let _ = app.opener().open_path(t.to_string_lossy(), None::<&str>);
        }
        Ok((files, r))
    }
    .await;

    if let Some(l) = steps.line() {
        push(&mut log, l); // '[단계] 특보 이력 12.3초 · …' — 무엇이 오래 걸렸나
    }
    let took = t0.elapsed().as_secs();
    match result {
        Ok((files, r)) => {
            // 내보내기 전 점검 — 사람이 채우거나 확인할 칸이 남았나(세어 알리기만, 못 세면 0)
            let left = {
                let job = job_of(&key, &task).map_or("", |j| j.0);
                let docs = files.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    jaenan_reports::check::leftovers_in(&home::root(), job, &docs)
                })
                .await
                .unwrap_or_default()
            };
            if let Some(l) = jaenan_reports::check::line(&left) {
                push(&mut log, l);
            }
            // 한글 조판 확장(설정 › 한글 조판 확장) — 켜져 있으면 한글로 다시 조판해 hwp 로. 실패하면 rhwp 결과 그대로
            if crate::hwpjob::enabled() {
                ev(json!({"t": "job", "id": jid, "step": "한글로 다시 조판"}));
            }
            let (files, hl) = crate::hwpjob::after_report(files).await;
            for l in hl {
                push(&mut log, l);
            }
            let warn = r["warn"].clone();
            let n_warn = warn.as_array().map(|a| a.len()).unwrap_or(0);
            // 이 PC 에서 만든 것은 자료마다 이미 한 줄씩 적었다(⚠️ 기상청 못 받음)
            if n_warn > 0 && r["names"].is_array() {
                push(
                    &mut log,
                    format!("⚠️ 기상청 조회 실패 — 칸이 비었거나 지난 값일 수 있다: {warn}"),
                );
            }
            st.inner.lock().unwrap().made.extend(files.iter().cloned());
            let fl: Vec<String> = files
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            let file = log.save(json!({"state": "done", "files": fl, "basis": r["basis"], "warn": warn, "base": r["base"]}));
            // 쓴 원문(소방 · 행안부) — 화면이 만든 뒤 「원문을 여시겠습니까?」 로 묻는다(AI · 규칙이 사고를 잘못 나눌 수 있어, 사용자 2026-12-16)
            let src: Vec<Value> = log
                .lines
                .iter()
                .filter_map(|l| src_line(l))
                .map(|(n, p)| json!({"name": n, "path": p}))
                .collect();
            // 원문에서 바뀐 글(AI · 규칙) — 확인 창 표
            let changes: Vec<Value> = log.lines.iter().filter_map(|l| change_of(l)).collect();
            // 완성된 문서 바로 열기(설정 › 일반, 기본 켬)
            let open = home::prefs()
                .get("open_after_make")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            if open && key != "kakao" {
                for p in files
                    .iter()
                    .filter(|p| p.extension().is_some_and(|x| x == "hwp" || x == "hwpx"))
                {
                    let _ = app.opener().open_path(p.to_string_lossy(), None::<&str>);
                }
            }
            ev(
                json!({"t": "job", "id": jid, "key": key, "src": src, "changes": changes, "state": "done", "took": took, "log": file, "warn": n_warn,
                      "lost": jaenan_ui::lost(&r["warn"]), "left": left.len(),
                      "files": files.iter().map(|p| json!({"path": p, "name": p.file_name().map(|x| x.to_string_lossy()).unwrap_or_default()})).collect::<Vec<_>>()}),
            );
        }
        Err(e) => {
            push(&mut log, e.clone());
            let file = log.save(json!({"state": "fail", "text": e}));
            ev(
                json!({"t": "job", "id": jid, "state": "fail", "took": took, "text": e, "log": file}),
            );
        }
    }
    st.inner.lock().unwrap().running.remove(&jid);
}

/// 이 PC 에서 만든 보고서의 로그 줄(local.rs) → {basis, warn, base} — 보고서 서버 답과 같은 꼴.
/// '[기준] 이름 — 시각' 은 [자료 기준] 창, '⚠️ 기상청 못 받음 — 통보문 2/3(까닭)' 은 못 받은 자료
fn meta_of(lines: &[String], base: &str) -> Value {
    let basis: Vec<Value> = lines
        .iter()
        .filter_map(|l| l.strip_prefix("[기준] ")?.split_once(" — "))
        .map(|(n, a)| json!({"name": n, "at": a}))
        .collect();
    let warn: Vec<Value> = lines
        .iter()
        .filter_map(|l| crate::kma::warn_of(l))
        .collect();
    json!({"basis": basis, "warn": warn, "base": base})
}

/// 「원문 [소방] 경로」 줄 → (소방, 경로). 같은 원문이 두 번 찍혀도 화면이 한 번만 연다
fn src_line(l: &str) -> Option<(String, String)> {
    let r = l.trim().strip_prefix("원문 [")?;
    let (n, p) = r.split_once("] ")?;
    (!p.trim().is_empty()).then(|| (n.to_string(), p.trim().to_string()))
}

/// 「바뀜 [자리] {from, to}」 줄 → {at, from, to}
fn change_of(l: &str) -> Option<Value> {
    let r = l.trim().strip_prefix("바뀜 [")?;
    let (at, j) = r.split_once("] ")?;
    let mut v: Value = serde_json::from_str(j).ok()?;
    v["at"] = json!(at);
    Some(v)
}

/// 서버 출력 이름 → 원래 이름 — jaenan-ui(웹 입구와 같은 것)
pub use jaenan_ui::local_name;

/// 같은 이름이 있으면 (2) — 덮어쓰지 않는다
pub fn unique(dir: &Path, name: &str) -> PathBuf {
    // 같이 도는 보고서가 같은 이름을 고르지 않게 — 고른 이름은 쓰기 전에 잡아 둔다(이 프로그램이 켜져 있는 동안)
    static TAKEN: std::sync::LazyLock<Mutex<HashSet<PathBuf>>> =
        std::sync::LazyLock::new(Mutex::default);
    let mut taken = TAKEN.lock().unwrap_or_else(|e| e.into_inner());
    let free = |q: &PathBuf| !q.exists() && !taken.contains(q);
    let p = dir.join(name);
    let p = if free(&p) {
        p
    } else {
        let (stem, ext) = match name.rsplit_once('.') {
            Some((a, b)) => (a.to_string(), format!(".{b}")),
            None => (name.to_string(), String::new()),
        };
        (2..)
            .map(|k| dir.join(format!("{stem}({k}){ext}")))
            .find(|q| free(q))
            .unwrap()
    };
    taken.insert(p.clone());
    p
}

// ── 작업 기록(logs/jobs/*.json — 파이썬 판과 같은 꼴, 오른쪽 칸 [로그] · [자료 기준]) ──────

struct JobLog {
    t0: std::time::Instant,
    meta: Map<String, Value>,
    lines: Vec<String>,
    file: String,
}

impl JobLog {
    fn new(key: String, name: &str) -> Self {
        let now = Local::now();
        let mut meta = Map::new();
        for (k, v) in [
            ("key", json!(key)),
            ("name", json!(name)),
            ("start", json!(now.format("%Y-%m-%d %H:%M:%S").to_string())),
            ("state", json!("run")),
            ("took", Value::Null),
            ("files", json!([])),
            ("basis", json!([])),
            ("warn", json!([])),
            ("base", Value::Null),
            ("text", json!("")),
        ] {
            meta.insert(k.into(), v);
        }
        Self {
            t0: std::time::Instant::now(),
            meta,
            lines: vec![],
            file: unique(
                &home::joblog_dir(),
                &format!("{}_{key}.json", now.format("%Y%m%d_%H%M%S")),
            )
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default(),
        }
    }
    fn add(&mut self, line: &str) {
        if self.lines.len() < 5000 {
            self.lines
                .push(format!("{} {line}", Local::now().format("%H:%M:%S")));
        }
    }
    fn save(&mut self, kw: Value) -> String {
        if let Some(o) = kw.as_object() {
            for (k, v) in o {
                if !v.is_null() || k == "base" {
                    self.meta.insert(k.clone(), v.clone());
                }
            }
        }
        self.meta
            .insert("took".into(), json!(self.t0.elapsed().as_secs()));
        let d = home::joblog_dir();
        let _ = std::fs::create_dir_all(&d);
        let mut all = self.meta.clone();
        all.insert("log".into(), json!(self.lines));
        let _ = std::fs::write(
            d.join(&self.file),
            serde_json::to_vec(&Value::Object(all)).unwrap_or_default(),
        );
        let mut names: Vec<_> = std::fs::read_dir(&d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".json"))
            .collect();
        names.sort();
        if names.len() > JOBLOG_KEEP {
            for n in &names[..names.len() - JOBLOG_KEEP] {
                let _ = std::fs::remove_file(d.join(n));
            }
        }
        self.file.clone()
    }
}

fn job_logs(n: usize) -> Vec<Value> {
    let d = home::joblog_dir();
    let mut names: Vec<_> = std::fs::read_dir(&d)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort_by(|a, b| b.cmp(a));
    names
        .into_iter()
        .take(n)
        .filter_map(|x| {
            let mut v: Value = serde_json::from_slice(&std::fs::read(d.join(&x)).ok()?).ok()?;
            let o = v.as_object_mut()?;
            o.remove("log");
            o.insert("file".into(), json!(x));
            Some(v)
        })
        .collect()
}

/// 기록 하나의 로그 줄 — 이름은 목록 꼴만(화면이 보낸 아무 경로나 읽지 않는다)
fn job_log(name: &str) -> Value {
    let ok = regex::Regex::new(r"^\d{8}_\d{6}_[\w.\-]+\.json$")
        .unwrap()
        .is_match(name);
    if !ok {
        return Value::Null;
    }
    std::fs::read(home::joblog_dir().join(name))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .map(|v| {
            json!(
                v["log"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(s)
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        })
        .unwrap_or(Value::Null)
}

// ── 최근 파일 ────────────────────────────────────────────────────────

/// save_config.json 의 templates → 훑을 폴더들(있는 것만) + output/
fn save_dirs() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = home::save_config()
        .get("templates")
        .and_then(|t| t.as_object())
        .into_iter()
        .flat_map(|t| t.values())
        .filter_map(|t| {
            t.get("base_path")
                .and_then(|b| b.as_str())
                .map(PathBuf::from)
        })
        .filter(|p| p.is_dir())
        .collect();
    out.push(home::out_dir());
    out
}

fn recent_files(dirs: &[PathBuf], n: usize, depth: usize) -> Vec<Value> {
    fn walk(d: &Path, depth: usize, got: &mut Vec<(f64, PathBuf)>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth > 1 {
                    walk(&p, depth - 1, got);
                }
                continue;
            }
            let fname = e.file_name().to_string_lossy().into_owned();
            let ext = p
                .extension()
                .map(|x| x.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let ok = (EXT.contains(&ext.as_str())
                || (fname.starts_with("카톡보고") && ext == "txt"))
                && !fname.starts_with("~$");
            if ok && let Ok(m) = e.metadata().and_then(|m| m.modified()) {
                let t = m
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                got.push((t, p));
            }
        }
    }
    let mut got = vec![];
    for d in dirs.iter().filter(|d| d.is_dir()) {
        walk(d, depth + 1, &mut got);
    }
    got.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut seen = HashSet::new();
    got.into_iter()
        .filter(|(_, p)| seen.insert(p.clone()))
        .take(n)
        .map(|(m, p)| {
            json!({"path": p, "name": p.file_name().map(|x| x.to_string_lossy()).unwrap_or_default(),
                   "ext": p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default(), "mtime": m})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 같이 도는 보고서가 같은 이름을 동시에 골라도 겹치지 않는다
    #[test]
    fn unique_names_under_parallel_jobs() {
        let d = std::env::temp_dir().join(format!("jaenan-uniq-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let hs: Vec<_> = (0..8)
            .map(|_| {
                let d = d.clone();
                std::thread::spawn(move || unique(&d, "기상상황보고_2026120700.hwp"))
            })
            .collect();
        let mut v: Vec<PathBuf> = hs.into_iter().map(|h| h.join().unwrap()).collect();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), 8);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 이 PC 에서 만든 보고서도 못 받은 자료 · 기준 시각이 화면까지 간다 — 정상인 날에는 못 받은 것이 빈 목록
    #[test]
    fn 못_받은_자료와_기준이_화면까지_간다() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let m = meta_of(
            &l(&[
                "[기준 일시] 일일상황보고는 06시 자료 — 17:00 → 1227 06:00",
                "[기준] 기상특보 — 12.27. 06:43 기준",
                "[기준] 스방 강우/강풍 — 못 씀(스방에 닿지 않음) — 기상청 AWS 로 대신",
                "⚠️ 기상청 못 받음 — 통보문 2/2(HTTP 502)",
                "⚠️ 기상청 못 받음 — 기상특보 1/8(응답 없음(시간 초과))",
            ]),
            "202612270600",
        );
        assert_eq!(
            m["basis"],
            json!([{"name": "기상특보", "at": "12.27. 06:43 기준"},
                   {"name": "스방 강우/강풍", "at": "못 씀(스방에 닿지 않음) — 기상청 AWS 로 대신"}])
        );
        assert_eq!(m["warn"].as_array().unwrap().len(), 2);
        assert_eq!(
            jaenan_ui::lost(&m["warn"]),
            ["통보문"],
            "일부만 못 받은 것은 이름을 띄우지 않는다"
        );
        let ok = meta_of(&l(&["[기준] 기상특보 — 12.27. 06:43 기준"]), "202612270600");
        assert_eq!(ok["warn"], json!([]));
    }

    #[test]
    fn server_names_back_to_local() {
        assert_eq!(
            local_name(
                "20261126_091200_weather_기상상황보고_202611260900.hwp",
                "weather"
            ),
            "기상상황보고_202611260900.hwp"
        );
        assert_eq!(
            local_name("20261126_091200_2_report_긴급상황보고_x.hwp", "report"),
            "긴급상황보고_x.hwp"
        );
    }
}
