//! 설정 판 — 화면 `call(함수, ...인자)` → `p(판, 함수, 인자)`. 파이썬 `webui/panels/<판>.py` 와 같은 이름 · 같은 답.
//!
//! 판 화면(webui/static/panels/<판>.js)은 그대로 쓴다. 여기 없는 판은 `목록()` 에 넣지 않아 화면에 안 뜬다.
//! 설정은 파이썬 판과 **같은 파일**(main_prefs.json · api_keys.txt). 기본값 · 키 표는 `schema.json`
//! (tools/rust_schema.py 가 파이썬에서 뽑는다).
//!
//! 연결 프로그램 · 긴급보고서 · 대시보드 · 감시모드(보기만)는 `panels2.rs`.
//! 버리기로 한 것(tk 전용 기능 정리, 2026-11-26): 바깥 프로그램 · 플러그인 파일 · 켤 때 업데이트 확인 · 콘솔 숨기기.
//! 설정 › 기능(플러그인) 판도 뺐다(2026-12-05) — 옛 런처 몫. Rust 판은 `plugins_off` 를 보지 않고 카드를 다 보인다(api.rs init).

use crate::home;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::LazyLock;

const SCHEMA_SRC: &str = include_str!("schema.json");
static SCHEMA: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(SCHEMA_SRC).expect("schema.json"));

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
}

/// 버리기로 한 전역 옵션(Rust 판에 뜻이 없다)
const DROPPED_OPTS: [&str; 2] = ["hide_console", "check_update_on_start"];

pub async fn call(app: &tauri::AppHandle, ns: &str, f: &str, a: &[Value]) -> Result<Value, String> {
    if let Some(r) = crate::panels2::call(app, ns, f, a).await {
        return r;
    }
    let arg = |i: usize| a.get(i).cloned().unwrap_or(Value::Null);
    match (ns, f) {
        ("set_general", "읽기") => Ok(general_read()),
        ("set_general", "저장") => general_save(&arg(0)),
        ("set_general", "로고추가") => logo_add(&s(&arg(0))),
        ("set_keys", "읽기") => Ok(keys_read()),
        ("set_keys", "저장") => keys_save(&arg(0)),
        ("set_keys", "확인") => Ok(keys_check(&s(&arg(0))).await),
        ("set_source", "읽기") => Ok(source_read()),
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
        })),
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
        ("opt_weather", "읽기") => {
            let p = prefs();
            Ok(json!({"v": pick(&p, KEYS_WEATHER), "wait1700": part_on(&p, "weather", "wait1700")}))
        }
        ("opt_weather", "저장") => opt_save("weather", &arg(0), KEYS_WEATHER),
        ("opt_daily", "읽기") => Ok(
            json!({"v": pick(&prefs(), KEYS_DAILY), "warn": {"daw": WARN_DAW_265, "basis": WARN_BASIS_CHECK}}),
        ),
        ("opt_daily", "저장") => opt_save("daily", &arg(0), KEYS_DAILY),
        ("opt_kakao", "읽기") => {
            let p = prefs();
            Ok(
                json!({"v": pick(&p, KEYS_KAKAO), "wait0500": part_on(&p, "kakao", "wait0500"), "bangjae": false, "warn": {"precip": WARN_KAKAO_AVG}}),
            )
        }
        ("opt_kakao", "저장") => opt_save("kakao", &arg(0), KEYS_KAKAO),
        ("opt_alertimg", "읽기") => {
            let p = prefs();
            Ok(
                json!({"v": pick(&p, KEYS_ALERT), "codes": SCHEMA["alert_codes"],
                      "valid_only": p.get("alert_valid_only").and_then(|v| v.as_bool()).unwrap_or(true),
                      "soon": p.get("alert_soon_hours").and_then(|v| v.as_i64()).unwrap_or(0),
                      "quick": part_on(&p, "alertimg", "quick")}),
            )
        }
        ("opt_alertimg", "저장") => {
            let mut v = arg(0);
            if let Some(w) = v.get("alert_image_wrn").cloned() {
                // 고른 코드를 'W,R,…' 로(정의 차례, 모르는 코드는 버린다) — 파이썬 opt_alertimg.저장 과 같다
                let got: HashSet<String> = list_or_csv(&w);
                let codes: Vec<String> = SCHEMA["alert_codes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|c| s(&c[0]))
                    .filter(|c| got.contains(c))
                    .collect();
                v["alert_image_wrn"] = json!(codes.join(","));
            }
            let r = opt_save("alertimg", &v, KEYS_ALERT);
            crate::panels2::auto_send(); // 특보 옵션은 서버 그림에도 쓰인다(server_sync.런처키)
            r
        }
        ("opt_nature", "읽기") => {
            let p = prefs();
            let mut v = pick(&p, KEYS_NATURE);
            if s(&v["nature_wind_src"]).is_empty() {
                let old = p
                    .get("nature_wind")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false);
                v["nature_wind_src"] = json!(if old { "bangjae" } else { "aws" });
            }
            for (k, d) in [
                ("nature_acc_view", "127.8,35.9,2"),
                ("nature_radar_view", "2,43,32"),
            ] {
                if s(&v[k]).is_empty() {
                    v[k] = json!(d);
                }
            }
            Ok(
                json!({"v": v, "특보": NATURE_WRN, "데모": SCHEMA["nature_demos"], "demo_on": part_on(&p, "nature", "demo")}),
            )
        }
        ("opt_nature", "저장") => {
            let mut v = arg(0);
            if let Some(w) = v.get("nature_wrn").cloned() {
                let got = list_or_csv(&w);
                let j: Vec<&str> = NATURE_WRN
                    .iter()
                    .copied()
                    .filter(|x| got.contains(*x))
                    .collect();
                v["nature_wrn"] = json!(if j.is_empty() {
                    "호우".to_string()
                } else {
                    j.join(",")
                });
            }
            if let Some(d) = v.get("nature_demo").cloned() {
                let names: Vec<String> = SCHEMA["nature_demos"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(s)
                    .collect();
                let n = s(&d);
                let i = names
                    .iter()
                    .position(|x| *x == n)
                    .or_else(|| n.parse::<usize>().ok().filter(|i| *i < names.len()))
                    .unwrap_or(0);
                v["nature_demo"] = json!(i);
            }
            opt_save("nature", &v, KEYS_NATURE)
        }
        (_, _) => Err(format!(
            "Rust 판 1단계에는 아직 없습니다 — 설정 판 {ns}.{f}"
        )),
    }
}

// ── Rust 판이 아직 따르지 않는 스방 선택 — 판에 빨간 글로(화면 webui/static/panels/opt_hwp.js · opt_kakao.js · opt_emergency.js 의 d.warn,
//    파이썬 판 읽기는 warn 을 주지 않아 그쪽 화면은 그대로). 옮기면 여기서 뺀다 ──

/// 일일상황보고 다우지점 '스방 데이터(265개소)' — 스방 프로그램(bangjae) 안 코드라 옮기지 않았다(docs/개발 기록.md 2026-12-04)
pub const WARN_DAW_265: &str = "Rust 판은 아직 스방 265개소 다우지점을 받지 못합니다 — 골라도 [다우지점] 칸은 기상청 AWS 지점으로 들어가고, 만든 뒤 알려 드립니다.";
/// '강우/강풍 보고서 기준' — 화면 값으로 넣기는 따르지만, 기상청 지점인데 스방 값이 다른 곳 알림(대조)은 아직 없다
pub const WARN_BASIS_CHECK: &str = "Rust 판: 강우/강풍 보고서 기준은 따르지만, '기상청 지점인데 스방 값이 기상청과 다른 곳' 알림(대조)은 아직 하지 않습니다.";
/// 카톡보고 강수량 기준(평균 · 병기) — Rust 판 카톡보고는 기상청 AWS 만
pub const WARN_KAKAO_AVG: &str = "Rust 판 카톡보고는 아직 스방 평균강수량을 쓰지 않습니다 — 평균 · 병기를 골라도 기상청 AWS 대표지점으로 넣습니다.";
/// 긴급보고서 실측 다우지점 '스방(265)' — Rust 판 긴급보고서 · 실측은 기상청 AWS 만
pub const WARN_EM_DAW: &str = "Rust 판 긴급보고서 · 실측은 아직 스방 다우지점을 쓰지 않습니다 — 스방(265)을 골라도 기상청 AWS(53)로 만듭니다.";

// ── 키 표(파이썬 판 모듈의 키들 그대로) ──

const KEYS_WEATHER: &[&str] = &[
    "hwp_open_mode",
    "wicon_weather",
    "wicon_mm",
    "daw_src",
    "daw_per_sigun",
    "daw_total",
    "hwp_alert_compact",
    "hwp_alert_compact_threshold",
    "alert_pre_weather",
    "wait_1700",
];
const KEYS_DAILY: &[&str] = &[
    "hwp_open_mode",
    "wicon_daily",
    "wicon_mm",
    "do_precip",
    "precip_start",
    "precip_days",
    "rain_report_basis",
    "precip_src",
    "daw_src",
    "daw_per_sigun",
    "daw_total",
    "hwp_alert_compact",
    "hwp_alert_compact_threshold",
    "alert_pre_daily",
];
const KEYS_KAKAO: &[&str] = &["do_precip", "precip_start", "precip_src", "wait_0500"];
const KEYS_ALERT: &[&str] = &[
    "alert_image_wrn",
    "alert_only_active",
    "alert_show_pending",
    "alert_image_prelim",
    "temp_table",
    "temp_extra_n",
    "alert_compact",
    "alert_compact_threshold",
];
const KEYS_NATURE: &[&str] = &[
    "nature_start",
    "nature_end",
    "nature_kind",
    "nature_tail",
    "nature_wrn",
    "nature_stage",
    "nature_rain_src",
    "nature_wind_src",
    "nature_daw_mode",
    "nature_dist_days",
    "nature_acc_view",
    "nature_radar_view",
    "nature_demo",
    "nature_step",
    "nature_template",
];
const NATURE_WRN: [&str; 5] = ["호우", "태풍", "강풍", "풍랑", "대설"];

// ── 설정 읽기 · 쓰기 ──

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

fn list_or_csv(v: &Value) -> HashSet<String> {
    match v {
        Value::Array(a) => a.iter().map(s).collect(),
        x => s(x)
            .split(',')
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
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

fn merged(raw: Map<String, Value>) -> Map<String, Value> {
    let mut p: Map<String, Value> = SCHEMA["defaults"].as_object().cloned().unwrap_or_default();
    p.extend(raw);
    for f in SCHEMA["features"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
    {
        for (k, v) in f["defaults"].as_object().into_iter().flatten() {
            p.entry(k.clone()).or_insert(v.clone());
        }
    }
    p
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
    if p.get("rain_report_basis").and_then(|v| v.as_bool()) == Some(true) {
        set(p, "rain_report_basis", json!(false)); // 켜 두면 스방을 못 받을 때 강수량을 일부러 비운다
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
pub fn run_prefs() -> (Map<String, Value>, Vec<&'static str>) {
    let mut p = prefs();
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

fn pick(p: &Map<String, Value>, keys: &[&str]) -> Value {
    Value::Object(
        keys.iter()
            .map(|k| (k.to_string(), p.get(*k).cloned().unwrap_or(Value::Null)))
            .collect(),
    )
}

fn part_on(p: &Map<String, Value>, feat: &str, part: &str) -> bool {
    let k = format!("{feat}.{part}");
    !p.get("parts_off")
        .and_then(|v| v.as_array())
        .is_some_and(|a| a.iter().any(|x| s(x) == k))
}

/// 옵션 서랍 저장 — 허락된 키만 · 숫자칸은 정수(잘못 적으면 기본값). 파이썬 `_opt_common.저장` 과 같다
fn opt_save(feat: &str, v: &Value, keys: &[&str]) -> Result<Value, String> {
    let out = opt_collect(feat, v, keys);
    save(out.clone())?;
    Ok(Value::Object(out))
}

/// 판 값 → 저장할 키들. **판이 보내지 않은 키는 넣지 않는다** — 스방에 못 닿아 판이 스방 칸을 숨기면(window.BJ false)
/// 그 키가 오지 않으니 파일 값이 그대로 남는다
fn opt_collect(feat: &str, v: &Value, keys: &[&str]) -> Map<String, Value> {
    let f = &SCHEMA["features"][feat];
    let ints: HashSet<String> = f["ints"].as_array().into_iter().flatten().map(s).collect();
    let mut out = Map::new();
    for k in keys {
        let Some(x) = v.get(*k) else { continue };
        let x = if ints.contains(*k) {
            match s(x).trim().parse::<i64>() {
                Ok(n) => json!(n),
                Err(_) => f["defaults"]
                    .get(*k)
                    .or_else(|| SCHEMA["defaults"].get(*k))
                    .cloned()
                    .unwrap_or(Value::Null),
            }
        } else {
            x.clone()
        };
        out.insert(k.to_string(), x);
    }
    out
}

// ── 설정 › 일반 ──

fn logo_dirs() -> [PathBuf; 2] {
    [
        home::root().join("template").join("logos"),
        home::root().join("logos"),
    ]
}

fn logos() -> Vec<String> {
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
    json!({"opts": opts, "soon_hours": p.get("alert_soon_hours").cloned().unwrap_or(json!(0)),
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

fn keys_read() -> Value {
    json!(SCHEMA["keys"].as_array().into_iter().flatten().map(|k| json!({"name": k[0], "label": k[1], "desc": k[2], "value": home::key(&s(&k[0]))})).collect::<Vec<_>>())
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
    if !vals
        .iter()
        .any(|(k, x)| k == "ORG_API_KEY" && !x.is_empty())
    {
        return Err("기상청 키가 비었습니다".into());
    }
    write_keys(&vals)
}

/// api_keys.txt 에 `이름=값` 줄을 바꿔 넣는다(없으면 끝에 더하고, 다른 줄 · 주석은 그대로) — 임시 파일에 다 쓴 뒤 바꿔 넣는다
fn write_keys(vals: &[(String, String)]) -> Result<Value, String> {
    let path = home::key_file();
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|_| "# 기상청 API 키 설정 파일".into());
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
    Ok(json!(format!(
        "저장됨 ({})",
        path.file_name()
            .map(|x| x.to_string_lossy())
            .unwrap_or_default()
    )))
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
    use jaenan_core::source::DataSource;
    let m =
        DataSource::parse(&s(&v["mode"])).ok_or("자료 받는 곳은 auto · server · kma 중 하나")?;
    let url = s(&v["gn_url"]).trim().trim_end_matches('/').to_string();
    if !url.is_empty() && !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("서버 주소는 http:// 또는 https:// 로 시작해야 합니다".into());
    }
    let key = s(&v["gn_key"]).trim().to_string();
    if m == DataSource::ServerOnly && key.is_empty() && home::key("WEATHER_SERVER_TOKEN").is_empty()
    {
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
    Ok(json!(format!("저장됨 — {}{more}", m.label())))
}

/// [연결 확인] — 화면에 적힌 지도 서버 주소 · 열쇠(저장 전에도)와 저장된 기상청 키로 두 갈래를 다 본다
async fn source_check(v: &Value) -> Value {
    let net = crate::kma::AppNet::with(&s(&v["gn_url"]), &s(&v["gn_key"]));
    jaenan_core::source::check(&net).await
}

/// 적힌 기상청 키로 실제로 불러 본다(저장 전에도) → [맞나, 말]
async fn keys_check(key: &str) -> Value {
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
