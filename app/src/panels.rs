//! 설정 판 — 화면 `call(함수, ...인자)` → `p(판, 함수, 인자)`. 파이썬 `webui/panels/<판>.py` 와 같은 이름 · 같은 답.
//!
//! 판 화면(webui/static/panels/<판>.js)은 그대로 쓴다. 여기 없는 판은 `목록()` 에 넣지 않아 화면에 안 뜬다.
//! 설정은 파이썬 판과 **같은 파일**(main_prefs.json · api_keys.txt). 기본값 · 키 표는 `schema.json`
//! (tools/rust_schema.py 가 파이썬에서 뽑는다 — `ui/src/schema.json`, 보고서 서버 웹 창과 같이 쓴다).
//!
//! 연결 프로그램 · 긴급보고서 · 대시보드 · 감시모드(보기만)는 `panels2.rs`.
//! 버리기로 한 것(tk 전용 기능 정리, 2026-11-26): 바깥 프로그램 · 플러그인 파일 · 켤 때 업데이트 확인 · 콘솔 숨기기.
//! 설정 › 기능(플러그인) 판도 뺐다(2026-12-05) — 옛 런처 몫. Rust 판은 `plugins_off` 를 보지 않고 카드를 다 보인다(api.rs init).

use crate::home;
use jaenan_core::source;
use jaenan_ui::opts::{self, SCHEMA, merged};
#[cfg(test)]
use jaenan_ui::opts::{KEYS_DAILY, opt_collect, pick};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::PathBuf;

/// 화면이 불러 등록할 판 화면 파일들(도우미 _kit · opt_kit · opt_hwp 포함)
pub fn list() -> Vec<&'static str> {
    vec![
        "_kit",
        "opt_kit",
        "opt_hwp",
        "opt_alertimg",
        "opt_daily",
        "opt_dashboard",
        "opt_emergency",
        "opt_kakao",
        "opt_nature",
        "opt_watch",
        "opt_weather",
        "set_connect",
        "set_general",
        "set_keys",
        "set_source",
        "set_update",
    ]
    .into_iter()
    .chain(crate::hwpjob::available().then_some("set_hwpauto")) // 한글이 설치된 PC 에서만
    .collect()
}

/// 버리기로 한 전역 옵션(Rust 판에 뜻이 없다)
const DROPPED_OPTS: [&str; 2] = ["hide_console", "check_update_on_start"];

/// 그날 원자료 파일 — 찾기만(`get` 거짓) 또는 없으면 받기. 받은 것은 `받은자료/`
async fn daily_src(
    app: &tauri::AppHandle,
    src: jaenan_reports::web::Src,
    pref: &str,
    day: chrono::NaiveDate,
    get: bool,
) -> Result<Value, String> {
    use tauri::Manager;
    let pr = app.path();
    let extra: Vec<PathBuf> = [pr.download_dir(), pr.desktop_dir(), pr.document_dir()]
        .into_iter()
        .flatten()
        .collect();
    let last = prefs().get(pref).and_then(|v| v.as_str()).map(String::from);
    let dirs = crate::dailysrc::dirs(last.as_deref(), extra);
    if let Some(f) = crate::dailysrc::find(src, &dirs, day) {
        return Ok(json!(f.to_string_lossy()));
    }
    if !get {
        return Ok(json!(""));
    }
    crate::dailysrc::download(src, day)
        .await
        .map(|f| json!(f.to_string_lossy()))
}

pub async fn call(app: &tauri::AppHandle, ns: &str, f: &str, a: &[Value]) -> Result<Value, String> {
    if let Some(r) = crate::panels2::call(app, ns, f, a).await {
        return r;
    }
    if ns == "set_hwpauto" {
        return crate::hwpjob::panel(f, a).await; // 한글 조판 확장(src/hwpjob.rs)
    }
    let arg = |i: usize| a.get(i).cloned().unwrap_or(Value::Null);
    match (ns, f) {
        ("set_general", "읽기") => Ok(general_read()),
        ("set_general", "저장") => general_save(&arg(0)),
        ("set_general", "로고추가") => logo_add(&s(&arg(0))),
        ("set_keys", "읽기") => Ok(keys_read()),
        ("set_keys", "저장") => keys_save(&arg(0)),
        ("set_keys", "확인") => Ok(keys_check(&s(&arg(0))).await),
        ("set_keys", "자리") => Ok(keys_place()),
        ("set_keys", "자리바꾸기") => keys_move(&s(&arg(0))),
        ("set_keys", "폴더열기") => keys_open(app),
        ("set_source", "읽기") => Ok(source_read()),
        // 일일상황보고 2쪽 — 고른 행안부 일일상황 파일의 대처상황 묶음 · 주요 사고(옵션 창 고르기 목록)
        // 행안부 — 인자는 보고일 'yymmdd'(옛 꼴) 또는 'yyyymmdd'
        ("opt_daily", f @ ("행안부찾기" | "행안부받기")) => {
            let a = s(&arg(0));
            let day = chrono::NaiveDate::parse_from_str(&a, "%Y%m%d")
                .or_else(|_| chrono::NaiveDate::parse_from_str(&format!("20{a}"), "%Y%m%d"))
                .map_err(|_| "날짜는 yyyymmdd".to_string())?;
            daily_src(
                app,
                jaenan_reports::web::Src::Mois,
                "p2_mois",
                day,
                f.ends_with("받기"),
            )
            .await
        }
        // 고르기 창 오른쪽 미리보기 — 고른 파일 · 항목(인자 0, 저장 전 값)으로 서식 1쪽 표 · 2쪽을 채워 쪽마다 SVG
        ("opt_daily", "미리보기") => {
            let mut p = prefs();
            if let Some(o) = arg(0).as_object() {
                for (k, v) in o {
                    p.insert(k.clone(), v.clone());
                }
            }
            let tm12 = s(&arg(1));
            tauri::async_runtime::spawn_blocking(move || {
                let mut log = vec![];
                let p1 = crate::local::page1(&p, &tm12, &mut log, false);
                let p2 = crate::local::page2(&p, &tm12, &mut log, false);
                let tpl =
                    crate::home::root().join("template/서버/재난상황과/02_일일상황보고.template");
                let rows = jaenan_core::rain::rows_opt(
                    p.get("rain1").and_then(|v| v.as_str()),
                    p.get("rain2").and_then(|v| v.as_str()),
                );
                jaenan_reports::daily_preview(&tpl, p1.as_ref(), p2.as_ref(), rows.as_deref())
                    .map(|pages| json!({"pages": pages, "log": log}))
            })
            .await
            .map_err(|e| e.to_string())?
        }
        // 일일상황보고 원자료 찾기 · 받기 — 이 PC(지난번 폴더 · 받은자료 · 내려받기 · 바탕화면 · 문서)에서 그날 파일, 없으면 ""
        // 받기는 홈페이지 직접 → 안 되면 보고서 서버(dailysrc)
        ("opt_daily", f @ ("소방찾기" | "소방받기")) => {
            let day = chrono::NaiveDate::parse_from_str(&s(&arg(0)), "%Y%m%d")
                .map_err(|_| "날짜는 yyyymmdd".to_string())?;
            daily_src(
                app,
                jaenan_reports::web::Src::Fire,
                "p1_fire",
                day,
                f.ends_with("받기"),
            )
            .await
        }
        // ▶ 바로 만들기 앞 — 그날 소방 · 행안부 일일상황이 있나(이 PC 에서 찾고 없으면 게시판에서 받기). 서버판(dailyweb.rs '원자료')과 같은 답 꼴.
        // 못 받은 것은 dailysrc 가 1분 기억하므로 1분마다 물어도 게시판은 1분에 한 번
        ("opt_daily", "원자료") => {
            let d = chrono::NaiveDate::parse_from_str(&s(&arg(0)), "%Y%m%d")
                .map_err(|_| "날짜는 yyyymmdd".to_string())?;
            let p = prefs();
            let last = |k: &str| p.get(k).and_then(|v| v.as_str()).map(String::from);
            let (lf, lm) = (last("p1_fire"), last("p2_mois"));
            tauri::async_runtime::spawn_blocking(move || {
                use jaenan_reports::web::Src;
                let one = |src: Src, last: Option<String>| {
                    let mut log = vec![];
                    match crate::dailysrc::find_or_get(src, last.as_deref(), d, &mut log) {
                        Some(f) => json!({"ok": true, "path": f.to_string_lossy(),
                            "name": f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()}),
                        None => json!({"ok": false, "wait": log.last().cloned().unwrap_or_else(|| "아직 올라오지 않았습니다".into())}),
                    }
                };
                json!({"fire": one(Src::Fire, lf), "mois": one(Src::Mois, lm),
                       "at": chrono::Local::now().format("%H:%M").to_string()})
            })
            .await
            .map_err(|e| e.to_string())
        }
        // 소방 파일 읽기 — 상황처리 합계(창원 더함)와 사건 · 사고(고르기 목록)
        ("opt_daily", "소방") => jaenan_reports::daily_fire_json(&PathBuf::from(s(&arg(0)))),
        // 🤖 AI 고르기 · 다듬기 — 고른 소방 파일을 보고서 서버로 보내 서버 열쇠로(이 PC 에는 AI 열쇠를 두지 않는다, 사용자 2026-12-13)
        ("opt_daily", "AI고르기") => {
            use base64::Engine;
            let f = PathBuf::from(s(&arg(0)));
            let b = std::fs::read(&f).map_err(|e| format!("파일을 못 읽음 — {e}"))?;
            let name = f
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let body =
                json!({"name": name, "b64": base64::engine::general_purpose::STANDARD.encode(&b)});
            crate::server::post_json("/api/daily-ai", &crate::panels::with_model(body), 180).await
        }
        // 🤖 2쪽 다듬기 — 고른 행안부 파일을 서버로
        ("opt_daily", "AI다듬기") => {
            use base64::Engine;
            let f = PathBuf::from(s(&arg(0)));
            let b = std::fs::read(&f).map_err(|e| format!("파일을 못 읽음 — {e}"))?;
            let name = f
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let body = json!({"kind": "mois", "name": name, "b64": base64::engine::general_purpose::STANDARD.encode(&b)});
            crate::server::post_json("/api/daily-ai", &crate::panels::with_model(body), 180).await
        }
        // ✨ 기상상황 다듬기 — 원문 · 프롬프트를 서버 AI 로(열쇠는 서버에만)
        ("opt_daily" | "opt_weather" | "opt_kakao", "기상다듬기") => {
            let a = arg(0);
            let body = json!({"kind": "wx", "texts": a["texts"], "prompt": a["prompt"], "prev": a["prev"], "ask": a["ask"]});
            crate::server::post_json("/api/daily-ai", &crate::panels::with_model(body), 180).await
        }
        // 기상 다듬기에 쌓인 '고친 말'(서버) — 인자 0 {op: list|del, at, text}
        ("opt_daily" | "opt_weather" | "opt_kakao", "고친말") => {
            let a = arg(0);
            let body =
                json!({"kind": "wx_lessons", "op": a["op"], "at": a["at"], "text": a["text"]});
            crate::server::post_json("/api/daily-ai", &crate::panels::with_model(body), 30).await
        }
        // 카톡보고 창 실시간 미리보기 — 받은 자료를 기억해 두고 옵션 · 글만 바뀌면 다시 그린다. 인자 0 옵션 · 1 기준 일시 · 2 새로 받기
        ("opt_kakao", "실시간") => {
            let (over, tm, fresh) = (arg(0), s(&arg(1)), arg(2).as_bool().unwrap_or(false));
            if fresh {
                crate::kma::SHARED.clear(); // [새로 받기] — 2분 안에 받아 둔 답도 다시 쓰지 않는다
            }
            tauri::async_runtime::spawn_blocking(move || {
                crate::local::kakao_live(&tm, &over, fresh)
            })
            .await
            .map_err(|e| e.to_string())?
        }
        ("opt_daily", "행안부") => jaenan_reports::daily_mois_json(&PathBuf::from(s(&arg(0)))),
        ("set_source", "저장") => source_save(&arg(0)),
        ("set_source", "확인") => Ok(source_check(&arg(0)).await),
        ("set_update", "상태") => Ok(json!({"available": false})),
        // 설치판(Velopack)이면 켤 때 받기 · [지금 확인] · [다시 켜서 바꾸기](src/update.rs). 직접 빌드한 exe(개발판)는 받을 길이 없다 — 다시 빌드
        ("set_update", "설치판") => Ok(json!({
            "installed": crate::update::installed(),
            "here": crate::update::current_version().unwrap_or_else(|| format!("Rust {} (개발판)", env!("CARGO_PKG_VERSION"))),
            "held": false,
            "dev": true,
        })),
        ("set_update", "새판확인") => Ok(tauri::async_runtime::spawn_blocking(
            crate::update::check_and_download,
        )
        .await
        .unwrap_or_else(|_| json!({"state": "error"}))),
        ("set_update", "다시켜기") => Ok(json!(crate::update::apply())),
        // 받는 곳 — NAS(보고서 서버 배포 거울, 기본) · GitHub. 앱 업데이트와 [런처 열기] 대시보드 묶음이 같이 따른다(relsrc.rs)
        ("set_update", "출처읽기") => Ok(json!({
            "v": crate::relsrc::pref(),
            "nas": crate::relsrc::nas_base(),
            "test": crate::update::test_on(),
            "channel": crate::update::channel(false),
        })),
        // 테스트판 미리 받기 — 켜면 정식판과 테스트판(프리릴리즈 test) 중 더 새 것을 받는다(update.rs)
        ("set_update", "테스트판") => {
            let on = arg(0).as_bool().unwrap_or(false);
            let mut ch = Map::new();
            ch.insert("update_test".into(), json!(on));
            save(ch)?;
            Ok(json!({"test": on}))
        }
        ("set_update", "출처") => {
            let v = if s(&arg(0)) == "github" {
                "github"
            } else {
                "nas"
            };
            let mut ch = Map::new();
            ch.insert("update_source".into(), json!(v));
            save(ch)?;
            Ok(json!({"v": v}))
        }
        // 실시간 미리보기 — 받아 둔 자료로 지금 옵션(인자 0, 저장 전)대로 채운 쪽 그림. 인자 1 기준 일시 · 2 새로 받기
        // 대처상황 보고 실시간 창(사용자 2026-12-16) — 인자 0 고른 것 · 1 기준 일시 · 2 새로 받기
        ("opt_respond", "실시간") => {
            let (over, tm, fresh) = (arg(0), s(&arg(1)), arg(2).as_bool().unwrap_or(false));
            if fresh {
                crate::kma::SHARED.clear(); // [새로 받기] — 2분 안에 받아 둔 답도 다시 쓰지 않는다
            }
            tauri::async_runtime::spawn_blocking(move || {
                crate::local::respond_live(&tm, &over, fresh)
            })
            .await
            .map_err(|e| e.to_string())?
        }
        // 고른 것 기억 — main_prefs.json `respond`
        ("opt_respond", "읽기") => {
            Ok(json!({"v": prefs().get("respond").cloned().unwrap_or(json!({}))}))
        }
        ("opt_respond", "저장") => {
            let v = arg(0);
            if !v.is_object() {
                return Err("고른 것이 객체가 아니다".into());
            }
            let mut ch = Map::new();
            ch.insert("respond".into(), v);
            save(ch)?;
            Ok(json!(true))
        }
        (ns, "실시간") if crate::live::kind_of(ns).is_some() => {
            let kind = crate::live::kind_of(ns).expect("위에서 봄");
            let (over, tm, fresh) = (arg(0), s(&arg(1)), arg(2).as_bool().unwrap_or(false));
            if fresh {
                crate::kma::SHARED.clear(); // [새로 받기] — 2분 안에 받아 둔 답도 다시 쓰지 않는다
            }
            tauri::async_runtime::spawn_blocking(move || {
                crate::live::render(kind, &tm, &over, fresh)
            })
            .await
            .map_err(|e| e.to_string())?
        }
        // 보고서 옵션 서랍(기상상황보고 · 일일상황보고 · 카톡 · 특보 그림 · 자연재난) — 보고서 서버 웹 창과 같은 코드(jaenan_ui::opts)
        (ns, "읽기") if opts::PANELS.contains(&ns) => {
            Ok(opts::read(ns, &prefs()).unwrap_or_default())
        }
        (ns, "저장") if opts::PANELS.contains(&ns) => {
            let out = opts::form(ns, &arg(0)).unwrap_or_default();
            save(out.clone())?;
            if ns == "opt_alertimg" {
                crate::panels2::auto_send(); // 특보 옵션은 서버 그림에도 쓰인다(server_sync.런처키)
            }
            Ok(Value::Object(out))
        }
        (_, _) => Err(format!(
            "Rust 판 1단계에는 아직 없습니다 — 설정 판 {ns}.{f}"
        )),
    }
}

/// 긴급보고서 실측 다우지점 '스방(265)' — Rust 판 긴급보고서 · 실측은 기상청 AWS 만
pub const WARN_EM_DAW: &str = "Rust 판 긴급보고서 · 실측은 아직 스방 다우지점을 쓰지 않습니다 — 스방(265)을 골라도 기상청 AWS(53)로 만듭니다.";

// ── 설정 읽기 · 쓰기 ──

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

fn prefs_path() -> PathBuf {
    home::root().join("main_prefs.json")
}

fn raw_prefs() -> Map<String, Value> {
    home::prefs()
}

/// 런처가 보는 설정 — 런처 기본값 + 파일 + 기능 기본값(없는 키만). 파이썬 `_opt_common.prefs(가리기=False)` 와 같다.
/// **판에 보이고 고쳐 쓸 값은 이것**(파일 그대로) — 스방 선택도 가리지 않는다. 실행에 쓸 값은 [`run_prefs`].
///
/// ⚠️ 2026-12-04 까지는 여기서 스방 선택('강우/강풍 보고서 기준' · 평균강수량 · 다우지점 스방)을 늘 기상청 쪽으로 가렸다 —
///    판이 가린 값을 보이고 [저장]이 그 값을 파일에 써서, 켜 둔 '강우/강풍 보고서 기준'이 저장할 때마다 풀렸다
///    (파이썬 판 6875789 과 같은 꼴).
pub fn prefs() -> Map<String, Value> {
    merged(raw_prefs())
}

/// 스방에 못 닿는 PC 에서 **이번 실행에 쓸** 값 — 스방 선택을 기상청 쪽으로 읽는다(파이썬 `launcher.스방끄기`). 바꾼 키를 돌려준다.
/// ⚠️ 실행용 사본에만 쓴다. 이 값을 판에 보이거나 [`save`] 하면 사용자의 설정이 바뀐다(위 [`prefs`] 설명)
pub fn mask_bangjae(p: &mut Map<String, Value>) -> Vec<&'static str> {
    let mut changed = vec![];
    let mut set = |p: &mut Map<String, Value>, k: &'static str, v: Value| {
        if p.get(k) != Some(&v) {
            p.insert(k.into(), v);
            changed.push(k);
        }
    };
    if crate::daily::rain_basis(p) {
        // 스방 강우/강풍(기본) — 못 닿으면 기상청 AWS(켜 두면 스방을 못 받을 때 강수량을 일부러 비운다)
        set(p, "rain_report_basis", json!(false));
        p.insert("daily_rain_src".into(), json!("kma"));
    }
    if matches!(
        p.get("precip_src").and_then(|v| v.as_str()),
        Some("avg" | "both")
    ) {
        set(p, "precip_src", json!("aws"));
    }
    if p.get("daw_src").and_then(|v| v.as_str()) == Some("bangjae") {
        set(p, "daw_src", json!("kma"));
    }
    set(p, "nature_rain_src", json!("aws")); // 기본값(report)이 스방이라 늘 정한다
    set(p, "nature_wind_src", json!("aws"));
    set(p, "dash_bangjae", json!(false));
    changed
}

/// 실행에 쓸 설정 — [`prefs`] 에 스방에 못 닿으면(5분마다 다시 보는 TCP 확인, `bangjae::reachable`) [`mask_bangjae`].
/// → (설정, 가린 키). 가린 값은 이번 실행에만 — 파일 · 판은 그대로
/// 주어진 설정으로(저장 전 옵션 — 실시간 미리보기도 같은 길)
pub fn run_prefs_from(mut p: Map<String, Value>) -> (Map<String, Value>, Vec<&'static str>) {
    let masked = if crate::bangjae::reachable() {
        vec![]
    } else {
        mask_bangjae(&mut p)
    };
    (p, masked)
}

/// 바뀐 키만 파일에 얹어 저장 — 임시 파일에 다 쓴 뒤 바꿔 넣는다(파이썬 config.안전쓰기). 기본값은 파일에 넣지 않는다
pub fn save(changed: Map<String, Value>) -> Result<Map<String, Value>, String> {
    save_to(&prefs_path(), changed)
}

fn save_to(
    path: &std::path::Path,
    changed: Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    let mut p = std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    p.extend(changed);
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    serde::Serialize::serialize(&Value::Object(p.clone()), &mut ser).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &buf).map_err(|e| format!("설정 저장 실패 — {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("설정 저장 실패 — {e}"))?;
    Ok(p)
}

// ── 설정 › 일반 ──

fn logo_dirs() -> [PathBuf; 2] {
    [
        home::root().join("template").join("logos"),
        home::root().join("logos"),
    ]
}

pub fn logos() -> Vec<String> {
    let mut names: Vec<String> = logo_dirs()
        .iter()
        .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
        .filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_suffix(".png")
                .map(String::from)
        })
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let def = s(&SCHEMA["logo_default"]);
    names.sort_by_key(|n| (*n != def, n.clone()));
    names
}

fn general_read() -> Value {
    let p = prefs();
    let off: HashSet<String> = SCHEMA["global_off"]
        .as_array()
        .into_iter()
        .flatten()
        .map(s)
        .collect();
    let opts: Vec<Value> = SCHEMA["global_opts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|o| !DROPPED_OPTS.contains(&s(&o[0]).as_str()))
        .map(|o| {
            let k = s(&o[0]);
            let on = p
                .get(&k)
                .and_then(|v| v.as_bool())
                .unwrap_or(!off.contains(&k));
            json!({"key": k, "label": o[1], "desc": o[2], "on": on})
        })
        .collect();
    let fit = jaenan_reports::fit_from(&p);
    json!({"opts": opts, "soon_hours": p.get("alert_soon_hours").cloned().unwrap_or(json!(0)),
           "fit_ratio": fit.0, "fit_spacing": fit.1,
           "logo": p.get("logo").filter(|v| !s(v).is_empty()).cloned().unwrap_or(SCHEMA["logo_default"].clone()),
           "logos": logos(), "logo_h": SCHEMA["logo_h"]})
}

fn general_save(v: &Value) -> Result<Value, String> {
    let keys: HashSet<String> = SCHEMA["global_opts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|o| s(&o[0]))
        .collect();
    let mut ch = Map::new();
    for (k, x) in v["opts"].as_object().into_iter().flatten() {
        if keys.contains(k) {
            ch.insert(k.clone(), json!(x.as_bool().unwrap_or(false)));
        }
    }
    let soon = s(&v["soon_hours"])
        .trim()
        .parse::<f64>()
        .map(|x| x.max(0.0) as i64)
        .unwrap_or(0);
    ch.insert("alert_soon_hours".into(), json!(soon));
    // 조판 한도 — 장평 50~100 · 자간 -50~0
    let mut fv = Map::new();
    fv.insert("fit_min_ratio".into(), v["fit_ratio"].clone());
    fv.insert("fit_min_spacing".into(), v["fit_spacing"].clone());
    let fit = jaenan_reports::fit_from(&fv);
    ch.insert("fit_min_ratio".into(), json!(fit.0));
    ch.insert("fit_min_spacing".into(), json!(fit.1));
    if !s(&v["logo"]).is_empty() {
        ch.insert("logo".into(), json!(s(&v["logo"])));
    }
    save(ch)?;
    crate::panels2::auto_send(); // 특보 표기(유효만 · 곧 발효 · 개소)는 서버 그림에도 쓰인다
    Ok(json!(true))
}

/// 그림 → 설정 폴더 logos/ 에. 1단계는 PNG 만(파이썬은 JPG · WEBP 를 PNG 로 바꿨다 — 그림 처리는 4단계에서)
fn logo_add(path: &str) -> Result<Value, String> {
    let p = PathBuf::from(path);
    let b = std::fs::read(&p).map_err(|e| e.to_string())?;
    if b.len() > 2 * 1024 * 1024 {
        return Err("그림이 너무 큽니다(2MB 까지)".into());
    }
    if b.len() < 8 || &b[1..4] != b"PNG" {
        return Err("PNG 그림만 더할 수 있습니다(Rust 판 1단계)".into());
    }
    let stem = p
        .file_stem()
        .map(|x| x.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name: String = stem
        .chars()
        .filter(|c| !c.is_control() && !r#"/\:*?"<>|"#.contains(*c))
        .take(60)
        .collect::<String>()
        .trim_matches([' ', '.'])
        .to_string();
    let name = if name.is_empty() {
        "로고".to_string()
    } else {
        name
    };
    let d = home::root().join("logos");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    std::fs::write(d.join(format!("{name}.png")), b).map_err(|e| e.to_string())?;
    Ok(json!({"name": name, "logos": logos()}))
}

// ── 설정 › API 키 ──

/// 당분간 서버 경유 안내는 그때 쓰는 열쇠(GN_SERVER_KEY) 칸에 실어 보낸다 — 화면이 카드 맨 위에 보인다(평소엔 null)
fn keys_read() -> Value {
    let one = |k: &Value| {
        let name = s(&k[0]);
        let via =
            (source::VIA_SERVER && name == "GN_SERVER_KEY").then_some(source::VIA_SERVER_NOTE);
        json!({"name": k[0], "label": k[1], "desc": k[2], "value": home::key(&name), "via": via})
    };
    json!(
        SCHEMA["keys"]
            .as_array()
            .into_iter()
            .flatten()
            .map(one)
            .collect::<Vec<_>>()
    )
}

/// 키 파일 자리 — {path 저장할 파일, exists, chosen 고른 자리인가, reading 고른 자리에 아직 없어 대신 읽는 파일, fresh 기본 자리, is_fresh}
fn keys_place() -> Value {
    let p = home::key_place();
    let fresh = home::keys_dir().join("api_keys.txt");
    let exists = p.write.is_file();
    let reading = (p.chosen && !exists)
        .then(|| p.now().map(|x| x.to_string_lossy().into_owned()))
        .flatten();
    json!({
        "path": p.write.to_string_lossy(),
        "exists": exists,
        "chosen": p.chosen,
        "reading": reading,
        "fresh": fresh.to_string_lossy(),
        "is_fresh": p.write == fresh,
    })
}

/// 키 파일 자리 바꾸기 — 빈 글이면 고른 것을 풀어 찾는 차례대로. 파일은 만들거나 옮기지 않는다([키 저장]이 만든다)
fn keys_move(raw: &str) -> Result<Value, String> {
    let to = if raw.trim().is_empty() {
        String::new()
    } else {
        let fresh = home::keys_dir();
        if std::path::Path::new(raw.trim()).starts_with(&fresh) {
            let _ = std::fs::create_dir_all(&fresh); // 기본 위치는 폴더가 없으면 만들어 준다
        }
        home::check_key_path(raw)?.to_string_lossy().into_owned()
    };
    let mut ch = Map::new();
    ch.insert(home::KEYS_PREF.into(), json!(to));
    save(ch)?;
    Ok(keys_place())
}

/// 키 파일이 있는(있을) 폴더를 탐색기로
fn keys_open(app: &tauri::AppHandle) -> Result<Value, String> {
    use tauri_plugin_opener::OpenerExt;
    let f = home::key_file();
    let d = f.parent().ok_or("폴더를 모르겠습니다")?;
    if d == home::keys_dir() {
        std::fs::create_dir_all(d).map_err(|e| format!("폴더를 못 만들었습니다 — {e}"))?;
    }
    if !d.is_dir() {
        return Err("그 폴더가 지금 없습니다".into());
    }
    app.opener()
        .open_path(d.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())?;
    Ok(json!(true))
}

fn keys_save(v: &Value) -> Result<Value, String> {
    let names: Vec<String> = SCHEMA["keys"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|k| s(&k[0]))
        .collect();
    let mut vals: Vec<(String, String)> = vec![];
    for n in &names {
        if let Some(x) = v.get(n) {
            vals.push((n.clone(), s(x).trim().to_string()));
        }
    }
    let has = |n: &str| vals.iter().any(|(k, x)| k == n && !x.is_empty());
    // 당분간 서버 경유 동안은 기상청 키 없이 서버 열쇠만으로도 쓴다
    if !has("ORG_API_KEY") && !(source::VIA_SERVER && has("GN_SERVER_KEY")) {
        return Err("기상청 키가 비었습니다".into());
    }
    write_keys(&vals)
}

/// api_keys.txt 에 `이름=값` 줄을 바꿔 넣는다(없으면 끝에 더하고, 다른 줄 · 주석은 그대로) — 임시 파일에 다 쓴 뒤 바꿔 넣는다.
/// 저장할 자리에 아직 없으면(새로 고른 자리) 지금 읽던 파일을 바탕으로 만든다 — 화면에 없는 키도 따라온다. 읽던 파일은 그대로 둔다
fn write_keys(vals: &[(String, String)]) -> Result<Value, String> {
    let place = home::key_place();
    let path = place.write.clone();
    let from = if path.is_file() {
        Some(path.clone())
    } else {
        place.now().cloned()
    };
    let text = match from {
        None => "# 기상청 API 키 설정 파일".to_string(),
        Some(f) => {
            let b = std::fs::read(&f).map_err(|e| {
                format!(
                    "키 파일을 읽지 못해 저장하지 않았습니다 — {} ({e})",
                    f.display()
                )
            })?;
            // 못 읽는 글자를 버리고 덮어쓰면 주석이 깨진다
            String::from_utf8(b).map_err(|_| {
                format!(
                    "키 파일이 UTF-8 이 아니라 저장하지 않았습니다 — 메모장에서 {} 을(를) 열어 '다른 이름으로 저장 › 인코딩 UTF-8' 로 바꿔 주세요",
                    f.display()
                )
            })?
        }
    };
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("폴더를 못 만들었습니다 — {e}"))?;
    }
    let text = text.trim_start_matches('\u{feff}');
    let mut left: Vec<(String, String)> = vals.to_vec();
    let mut out = vec![];
    for ln in text.lines() {
        let st = ln.trim();
        if !st.is_empty() && !st.starts_with('#') && st.contains('=') {
            let k = st.split('=').next().unwrap_or("").trim();
            if let Some(i) = left.iter().position(|(n, _)| n == k) {
                let (n, x) = left.remove(i);
                out.push(format!("{n}={x}"));
                continue;
            }
        }
        out.push(ln.to_string());
    }
    for (n, x) in left {
        out.push(format!("{n}={x}"));
    }
    let tmp = path.with_extension("txt.tmp");
    std::fs::write(&tmp, out.join("\n").trim_end().to_string() + "\n")
        .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(json!(format!("저장됨 ({})", path.display())))
}

// ── 설정 › 자료 받는 곳 ──

/// 고른 곳 · 지도 서버 주소와 열쇠(판에서 고치는 값 — 가려 보인다) · 지금 상태(마지막 갈래 · 서버 갈래 건강)
fn source_read() -> Value {
    use jaenan_core::source::{DataSource, Transport};
    let p = prefs();
    let mode = DataSource::from_prefs(&p);
    let net = crate::kma::AppNet::load();
    let mut health = crate::kma::HEALTH.json(
        mode,
        if p.contains_key(jaenan_core::source::PREF_KEY) {
            "file"
        } else {
            "default"
        },
        net.server_ready(),
    );
    health["server"]["relay"] = json!(net.gn_key.is_empty() && net.server_ready()); // 지도 서버 열쇠 없이 기상 서버 중계로
    json!({
        "mode": mode.as_str(),
        "modes": DataSource::ALL.iter().map(|m| json!({"v": m.as_str(), "label": m.label()})).collect::<Vec<_>>(),
        "gn_url": home::key("GN_URL"),
        "gn_url_default": crate::kma::DEFAULT_GN,
        "gn_key": home::key("GN_API_KEY"),
        "kma_key_set": !home::key("ORG_API_KEY").is_empty(),
        "status": health,
        "editable": true,
        "parallel": parallel_json(),
    })
}

/// 동시에 만들기 — `{value, effective, from, mem_cap, max}`(기본 1 = 하나씩)
fn parallel_json() -> Value {
    let (n, from, eff, cap) = crate::api::parallel_now();
    json!({"value": n, "effective": eff, "from": from, "mem_cap": cap, "max": jaenan_core::parallel::MAX})
}

/// {mode, gn_url, gn_key, parallel} — 고른 곳은 main_prefs.json(data_source + 옛 kma_first), 주소 · 열쇠는 api_keys.txt
fn source_save(v: &Value) -> Result<Value, String> {
    use jaenan_core::source::{DataSource, Transport};
    let m =
        DataSource::parse(&s(&v["mode"])).ok_or("자료 받는 곳은 auto · server · kma 중 하나")?;
    let url = s(&v["gn_url"]).trim().trim_end_matches('/').to_string();
    if !url.is_empty() && !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("서버 주소는 http:// 또는 https:// 로 시작해야 합니다".into());
    }
    let key = s(&v["gn_key"]).trim().to_string();
    if m == DataSource::ServerOnly && !crate::kma::AppNet::with(&url, &key).server_ready() {
        return Err("'서버만'은 지도 서버 열쇠(GN_API_KEY)가 있어야 합니다".into());
    }
    if v.get("gn_url").is_some() || v.get("gn_key").is_some() {
        write_keys(&[("GN_URL".into(), url), ("GN_API_KEY".into(), key)])?;
    }
    let mut ch = m.to_prefs();
    let mut more = String::new();
    if let Some(n) = v.get("parallel").and_then(jaenan_core::parallel::parse) {
        ch.insert(jaenan_core::parallel::PREF_KEY.into(), json!(n));
        more = if n == 1 {
            " · 하나씩 만들기".into()
        } else {
            format!(" · 동시에 {n}개까지")
        };
    }
    save(ch)?;
    let what = if source::VIA_SERVER {
        "당분간 gisang.day 서버 경유"
    } else {
        m.label()
    };
    Ok(json!(format!("저장됨 — {what}{more}")))
}

/// [연결 확인] — 화면에 적힌 지도 서버 주소 · 열쇠(저장 전에도)와 저장된 기상청 키로 두 갈래를 다 본다
async fn source_check(v: &Value) -> Value {
    let net = crate::kma::AppNet::with(&s(&v["gn_url"]), &s(&v["gn_key"]));
    jaenan_core::source::check(&net).await
}

/// 적힌 기상청 키로 실제로 불러 본다(저장 전에도) → [맞나, 말].
/// 당분간 서버 경유 동안은 기상청을 부르지 않고, 자료가 오는 길(gisang.day — 저장된 열쇠)을 본다. 나스가 멈췄으면 저장된 기상청 키도 본다
async fn keys_check(key: &str) -> Value {
    if source::VIA_SERVER {
        let r = source::check(&crate::kma::AppNet::load()).await;
        if !r["kma"]["ok"].is_null() {
            return json!([
                r["kma"]["ok"],
                format!(
                    "gisang.day 서버: {} · 기상청 직접: {}",
                    s(&r["server"]["msg"]),
                    s(&r["kma"]["msg"])
                )
            ]);
        }
        return json!([
            r["server"]["ok"],
            format!(
                "gisang.day 서버: {} · 기상청 키는 확인하지 않았습니다(나스가 멈췄을 때만 씀)",
                s(&r["server"]["msg"])
            )
        ]);
    }
    let key = key.trim();
    if key.is_empty() {
        return json!([false, "기상청 키를 입력하세요"]);
    }
    let r = crate::server::client(20)
        .get("https://apihub-pub.kma.go.kr/api/typ01/url/wrn_now_data.php")
        .query(&[
            ("fe", "f"),
            ("tm", ""),
            ("disp", "0"),
            ("help", "0"),
            ("authKey", key),
        ])
        .send()
        .await;
    match r {
        Ok(r) if r.status().is_success() => match r.bytes().await {
            Ok(b) if b.len() > 100 => json!([true, "정상 — 기상청 응답 확인"]),
            _ => json!([false, "실패 — 응답이 비었습니다(기관용 키인지 확인)"]),
        },
        Ok(r) => json!([
            false,
            format!("실패 HTTP {} (기관용 키인지 확인)", r.status().as_u16())
        ]),
        Err(e) => json!([
            false,
            format!(
                "연결 실패: {}",
                if e.is_timeout() {
                    "시간 초과"
                } else if e.is_connect() {
                    "연결 안 됨"
                } else {
                    "요청 오류"
                }
            )
        ]),
    }
}

/// 보고서 서버 AI 에 보낼 모델 — 설정 › 일반 「AI 다듬기에 Opus」(끄면 Sonnet, 기본 Sonnet — 빠르다, 사용자 2026-12-16)
pub fn with_model(mut body: serde_json::Value) -> serde_json::Value {
    let opus = prefs()
        .get("ai_opus")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    body["model"] = serde_json::json!(if opus { "opus" } else { "sonnet" });
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_loads() {
        assert!(SCHEMA["features"]["weather"]["ints"].as_array().is_some());
        assert!(
            general_read()["opts"]
                .as_array()
                .unwrap()
                .iter()
                .all(|o| o["key"] != "hide_console")
        );
    }

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    /// 새 자리를 고르면 [키 저장]이 거기 만들고, 화면에 없는 키 · 주석도 따라온다. 읽던 파일은 그대로 남는다
    #[test]
    fn 고른_자리에_키_파일을_만든다() {
        let d = std::env::temp_dir().join(format!("jaenan_keys_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (app, other) = (d.join("app"), d.join("다른 곳"));
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        home::set_test_root(Some(app.clone()));
        // 기본 위치(앱 폴더 .gisang)에 두고 쓰던 파일 — 이 시험 PC 의 ~/.gisang 보다 앞이라 다른 파일은 안 본다
        let old = home::keys_dir().join("api_keys.txt");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        let before = "\u{feff}# 내 키\nORG_API_KEY=aaa\nGN_URL=http://x\n";
        std::fs::write(&old, before).unwrap();
        assert_eq!(home::key("ORG_API_KEY"), "aaa");
        let at = keys_place();
        assert_eq!(
            (&at["exists"], &at["chosen"], &at["is_fresh"]),
            (&json!(true), &json!(false), &json!(true))
        );

        // 폴더를 고르면 그 안의 api_keys.txt — 아직 없으니 쓰던 것을 읽는다
        let at = keys_move(other.to_str().unwrap()).unwrap();
        let new = other.join("api_keys.txt");
        assert_eq!(at["path"], json!(new.to_string_lossy()));
        assert_eq!(
            (&at["exists"], &at["chosen"]),
            (&json!(false), &json!(true))
        );
        assert_eq!(at["reading"], json!(old.to_string_lossy()));
        assert_eq!(home::key("ORG_API_KEY"), "aaa");
        keys_save(&json!({"ORG_API_KEY": "bbb", "HRFCO_KEY": "ccc"})).unwrap();
        assert_eq!(
            std::fs::read_to_string(&new).unwrap(),
            "# 내 키\nORG_API_KEY=bbb\nGN_URL=http://x\nHRFCO_KEY=ccc\n"
        );
        assert_eq!(
            std::fs::read_to_string(&old).unwrap(),
            before,
            "읽던 파일은 그대로"
        );
        assert_eq!(home::key("ORG_API_KEY"), "bbb");
        assert_eq!(home::key_file_now(), new);

        // 풀면 쓰던 자리로
        let at = keys_move("").unwrap();
        assert_eq!(at["path"], json!(old.to_string_lossy()));
        assert_eq!(home::key("ORG_API_KEY"), "aaa");

        // 엉뚱한 파일은 고를 수 없고, UTF-8 이 아닌 키 파일은 덮어쓰지 않는다
        let doc = other.join("메모.txt");
        std::fs::write(&doc, "오늘 할 일 = 보고서").unwrap();
        assert!(
            keys_move(doc.to_str().unwrap())
                .unwrap_err()
                .contains("키 파일이 아닌")
        );
        assert!(!home::key_place().chosen, "거절하면 그대로");
        let ansi = other.join("옛 메모장.txt");
        let raw = b"# \xb1\xe2\xbb\xf3\r\nORG_API_KEY=ddd\r\n"; // CP949 '기상'
        std::fs::write(&ansi, raw).unwrap();
        keys_move(&format!("\"{}\"", ansi.display())).unwrap(); // 탐색기 '경로로 복사'의 따옴표
        assert_eq!(home::key("ORG_API_KEY"), "ddd");
        assert!(
            keys_save(&json!({"ORG_API_KEY": "eee"}))
                .unwrap_err()
                .contains("UTF-8")
        );
        assert_eq!(std::fs::read(&ansi).unwrap(), raw);
        home::set_test_root(None);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 2026-12-04 — 판은 파일 그대로(스방 선택을 가리지 않는다), 가린 값은 실행용 사본에만
    #[test]
    fn panel_view_is_file_not_masked() {
        let file =
            obj(json!({"rain_report_basis": true, "precip_src": "avg", "daw_src": "bangjae"}));
        let view = merged(file.clone());
        let v = pick(&view, KEYS_DAILY);
        assert_eq!(
            (
                v["rain_report_basis"].clone(),
                v["precip_src"].clone(),
                v["daw_src"].clone()
            ),
            (json!(true), json!("avg"), json!("bangjae"))
        );
        let mut run = view.clone();
        let masked = mask_bangjae(&mut run);
        assert!(
            masked.contains(&"rain_report_basis")
                && masked.contains(&"precip_src")
                && masked.contains(&"daw_src"),
            "{masked:?}"
        );
        assert_eq!(
            (
                run["rain_report_basis"].clone(),
                run["precip_src"].clone(),
                run["daw_src"].clone()
            ),
            (json!(false), json!("aws"), json!("kma"))
        );
        // 꺼 둔 보고서 기준은 '가렸다'고 치지 않는다(알림이 뜨지 않게)
        let mut off = merged(obj(json!({"rain_report_basis": false})));
        assert!(!mask_bangjae(&mut off).contains(&"rain_report_basis"));
    }

    /// 옛 버그 재현: 판 읽기 → (사용자가 다른 칸만 고침) → 저장 이 켜 둔 '강우/강풍 보고서 기준'을 끄지 않는다.
    /// 판이 스방 칸을 숨겨(스방에 못 닿음) 그 키를 안 보내도 파일 값이 남는다
    #[test]
    fn save_round_trip_keeps_bangjae_choices() {
        let d = std::env::temp_dir().join(format!("jaenan_prefs_t_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("main_prefs.json");
        std::fs::write(&path, r#"{"rain_report_basis": true, "precip_src": "both", "daw_src": "bangjae", "logo": "x"}"#).unwrap();
        let read =
            |p: &std::path::Path| obj(serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap());
        // 1) 스방 칸이 보이는 판(window.BJ) — 읽은 값 그대로 돌려보내며 아이콘 높이만 고침
        let mut form = pick(&merged(read(&path)), KEYS_DAILY);
        form["wicon_mm"] = json!("9");
        save_to(&path, opt_collect("daily", &form, KEYS_DAILY)).unwrap();
        let f = read(&path);
        assert_eq!(
            (
                f["rain_report_basis"].clone(),
                f["precip_src"].clone(),
                f["daw_src"].clone(),
                f["wicon_mm"].clone(),
                f["logo"].clone()
            ),
            (
                json!(true),
                json!("both"),
                json!("bangjae"),
                json!(9),
                json!("x")
            )
        );
        // 2) 스방 칸이 숨은 판 — 그 키가 오지 않는다
        let form = json!({"wicon_mm": "8", "do_precip": true});
        save_to(&path, opt_collect("daily", &form, KEYS_DAILY)).unwrap();
        let f = read(&path);
        assert_eq!(
            (
                f["rain_report_basis"].clone(),
                f["daw_src"].clone(),
                f["wicon_mm"].clone()
            ),
            (json!(true), json!("bangjae"), json!(8))
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
