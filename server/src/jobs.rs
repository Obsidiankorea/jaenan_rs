//! 보고서 작업 — 파이썬 `server/jobs.py` 의 작업표 · 인자 고르기 · 작업마다 만들기. 만드는 일은 모두 `jaenan_reports`(PC 판과 같은 함수).
//!
//! - 인자는 정의된 것만, 꼴을 맞춰서([`pick`]) — 범위 밖 · 모르는 인자는 버리고 기본값으로 만든다
//! - 그림 설정은 서버 설정 폴더의 `emergency_prefs.json`(긴급보고서) · `launcher_prefs.json`(특보 옵션) — PC 가 보낸 것
//! - 다우지점 · 강수량은 늘 기상청(스방은 내부망이라 도커에서 안 닿는다) — 스방 선택이 오면 알리고 파이썬 판과 같이 한다
//! - 작업표에 있으나 만들 길이 없는 것은 [`JobError::NotPorted`] → 501(지금은 없다 — 23개 모두 만든다)

use crate::conf::Conf;
use crate::fetch::{JobFetch, Net, Progress};
use chrono::NaiveDateTime;
use jaenan_core::{Ctx, Kind};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// 이 초를 넘긴 단계는 끝날 때 로그에 남긴다
const SLOW_STEP_S: u64 = 10;

/// 이름 → (설명, 받는 인자) — `GET /api/jobs`
pub const JOBS: [(&str, &str, &str); 23] = [
    (
        "gif",
        "강수 예측 움짤 — 앞으로 N시간 분포도 + 예측 표 (GIF)",
        "sample",
    ),
    (
        "combo",
        "강수현황 종합 — 지금까지·최근 1시간·앞으로·특보, 휴대폰 화면 1~2장 (PNG)",
        "pages=1|2 · theme=light|dark · sample",
    ),
    (
        "rain",
        "지금까지 내린 비 — 시군 + 다우지점 표 (PNG)",
        "sample",
    ),
    (
        "forecast",
        "앞으로 3·6시간 읍면동 누적 순위 (PNG)",
        "hours=3|6 · sample",
    ),
    (
        "alert",
        "특보 지도 모자이크 + 지역 목록 (PNG)",
        "wrn=R,H,… · sample",
    ),
    (
        "kakao",
        "카톡보고 — 카카오톡에 붙일 글(txt) + 시각화 그림(png). 강수량은 기상청 AWS",
        "tm · do_precip · precip_start",
    ),
    (
        "temp",
        "3일 기온표 — 시군별 일 최고기온(겨울은 최저) + 내일 예상 · 대표지점 외 AWS (PNG)",
        "tm · extra_n=0~20 · sample",
    ),
    (
        "weather",
        "기상상황보고 한글 파일 — 단기 · 중기 예보, 기온, 통보문, 특보 (HWP)",
        "tm · wicon=icon|text · wicon_mm · alert_compact · alert_compact_n · alert_pre=1(예비특보 포함) · wait1700=1(17시 발표가 아직이면 waiting)",
    ),
    (
        "daily",
        "일일상황보고 한글 파일 — 기온 · 강수량 · 다우지점 · 예보 · 특보 (HWP)",
        "tm · wicon · wicon_mm · alert_compact · alert_compact_n · alert_pre · daw_per · daw_total · wait1700 · rain_basis · daw_src=kma|bangjae · precip_avg · rain_start(스방 넷은 이 PC 에서만)",
    ),
    (
        "nature",
        "호우 대처상황 보고 한글 파일 — 특보 이력 · 기상전망 · 강우 현황 · 그림 (HWP)",
        "tm · start · end · kind · tail · wrn=호우,태풍,… · stage · step · daw_per · daw_total",
    ),
    (
        "meeting",
        "상황판단회의 한글 파일 — 기상전망 · 예상강우 그림 · 특보 표 + 고른 중점유의사항 · 조치계획 (HWP, POST JSON)",
        "tm · start · end · title · kinds=호우,강풍,… · 본문(POST JSON) 중점유의사항 · 조치계획 = [{text, subs}]",
    ),
    (
        "outlook",
        "(풍수해) 기상전망보고 한글 파일 — 통보문 · 예상 강수량 · 3시간 강수량 분포도 (HWP)",
        "tm · title",
    ),
    (
        "rainfc",
        "(풍수해) 기상상황 및 강우예상 보고 한글 파일 — 기상전망 · 강우량 현황 · 그림 셋 · 시군별 시간대 강우량 표 · 3시간 강수형태 분포도 (HWP)",
        "tm · title · start · end",
    ),
    (
        "cold",
        "한파 대처상황 보고 한글 파일 — 특보 · 현재기온 · 내일 · 모레 최저 · 그림 (HWP)",
        "tm · title · stage",
    ),
    (
        "snow",
        "대설 대처 상황 보고 한글 파일 — 특보 · 현재기온 · 신적설 · 그림 · 강수형태 분포도 (HWP)",
        "tm · title",
    ),
    (
        "winter",
        "(기후재난) 기상 전망 보고 한글 파일 — 통보문 · 특보 · 현재기온 · 이틀 최저/최고 · 그림 (HWP)",
        "tm · title",
    ),
    (
        "winter5",
        "상세 기상 전망 보고 한글 파일 — 통보문 · 특보 · 기온 분포도 · 닷새 최저/최고 (HWP)",
        "tm · title",
    ),
    (
        "typhoon",
        "태풍 예상경로보고 한글 파일 — 태풍 표 · 진로도(구역 선) · 이름 뜻 · 예상진로 비교 (HWP)",
        "tm · title · typ(태풍 번호, 비우면 진행 중인 것)",
    ),
    (
        "typhoon_brief",
        "태풍 4기관 브리핑 — 휴대폰으로 보는 예상진로 · 반경 · 경남 강풍권 시간 (HTML 한 파일)",
        "tm · typ",
    ),
    (
        "typhoon_meeting",
        "태풍 대비 상황판단회의 한글 파일 — 기상상황 · 태풍 표 · 진로도 · 구역 진입 시각 · 현재/향후 (HWP)",
        "tm · title · typ",
    ),
    (
        "report",
        "긴급상황보고 한글 파일 — 강수량·다우지점 표 (HWP, 시제품)",
        "sample · tm · codes=R,T,… · rain_mode=days|hours · rain_days · rain_hours · forecast · interval · fc_hours · fc_per · fc_max · per_sigun · daw_max",
    ),
    // 아래 둘은 jobs.py 표에 없다 — 같은 서식 · 같은 함수로 PC 판(Rust)이 부르는 이름(`emergency` = `report`)
    (
        "emergency",
        "긴급상황보고 한글 파일(report 와 같다)",
        "report 와 같다",
    ),
    ("alertimg", "특보 지도(alert 와 같다)", "alert 와 같다"),
];

pub fn known(job: &str) -> bool {
    JOBS.iter().any(|j| j.0 == job)
}

// ── 인자 ────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug)]
pub enum Spec {
    Int(i64, i64),
    Choice(&'static [&'static str]),
    Multi(&'static [&'static str]),
    Bool,
    Text(usize),
    Dt,
    /// 배열 · 객체 그대로(직렬화 길이 상한) — 고른 항목 · AI 줄
    Json(usize),
}

const CODES: &[&str] = &[
    "W", "R", "C", "D", "O", "N", "V", "T", "S", "Y", "H", "F", "K",
];
const WRN5: &[&str] = &["호우", "태풍", "강풍", "풍랑", "대설"];

/// 작업 → 받는 인자(jobs.인자정의)
pub fn specs(job: &str) -> Vec<(&'static str, Spec)> {
    use Spec::*;
    let hangul = [
        ("tm", Dt),
        ("wicon", Choice(&["icon", "text"])),
        ("wicon_mm", Int(3, 30)),
        ("alert_compact", Bool),
        ("alert_compact_n", Int(1, 25)),
        ("alert_pre", Bool),
    ];
    let temp_src = ("temp_src", Choice(&["", "bangjae", "kma"]));
    let v: Vec<(&'static str, Spec)> = match job {
        "weather" => hangul
            .iter()
            .copied()
            .chain([("wait1700", Bool), ("prc_days", Bool)])
            .collect(),
        "daily" => hangul
            .iter()
            .copied()
            .chain([
                ("wait1700", Bool),
                ("daw_per", Int(1, 5)),
                ("daw_total", Int(1, 30)),
                ("rain_basis", Bool),
                ("daw_src", Choice(&["kma", "bangjae"])),
                ("precip_avg", Bool),
                ("rain_start", Dt),
                // 강수량 줄 — N일간 · 0 = 없음(사용자 2026-12-13)
                ("rain1", Choice(&["0", "1", "2", "3", "5", "7"])),
                ("rain2", Choice(&["0", "1", "2", "3", "5", "7"])),
                // 1 · 2쪽 원자료(받아 둔 곳 daily_src 안만 — daily_src_ok) · 고른 항목 · 아침 자동 AI 줄 · 2쪽 훈련 줄
                ("fire_file", Text(600)),
                ("mois_file", Text(600)),
                ("p1_ai", Json(60_000)),
                ("p1_pick", Json(8_000)),
                ("p2_pick_b", Json(16_000)),
                ("p2_pick_a", Json(16_000)),
                ("p2_pick_x", Json(16_000)),
                ("p2_ai", Json(60_000)),
                ("p2_ndms_kind", Text(20)),
                ("p2_ndms_time", Text(10)),
                ("p2_ndms_sigun", Text(60)),
                ("p2_etc", Text(400)),
            ])
            .collect(),
        "nature" => vec![
            ("tm", Dt),
            ("start", Dt),
            ("end", Dt),
            ("kind", Text(10)),
            (
                "tail",
                Choice(&["", "(1보)", "(2보)", "(3보)", "(4보)", "(최종)"]),
            ),
            ("wrn", Multi(WRN5)),
            ("stage", Text(60)),
            ("step", Int(1, 60)),
            ("daw_mode", Choice(&["point", "sigun"])),
            ("dist_days", Int(1, 3)),
        ],
        "temp" => vec![("tm", Dt), ("extra_n", Int(0, 20))],
        "kakao" => vec![("tm", Dt), ("do_precip", Bool), ("precip_start", Dt)], // 강수 기간 시작도 달력 칸(지도 · 모바일 보고서 창, 2026-12-14)
        "meeting" => vec![
            ("tm", Dt),
            ("title", Text(60)),
            ("start", Dt),
            ("end", Dt),
            (
                "kinds",
                Multi(&["호우", "태풍", "강풍", "풍랑", "대설", "한파", "폭염"]),
            ),
            ("rain_src", Choice(&["kma", "bangjae"])),
        ],
        "outlook" => vec![("tm", Dt), ("title", Text(60))],
        "winter5" => vec![
            ("tm", Dt),
            ("title", Text(60)),
            ("dist", Choice(&["auto", "cmt", "six"])),
        ],
        "rainfc" => vec![("tm", Dt), ("title", Text(60)), ("start", Dt), ("end", Dt)],
        "cold" => vec![
            ("tm", Dt),
            ("title", Text(60)),
            ("stage", Text(40)),
            temp_src,
        ],
        "snow" | "winter" => vec![("tm", Dt), ("title", Text(60)), temp_src],
        "typhoon" | "typhoon_meeting" => vec![("tm", Dt), ("title", Text(60)), ("typ", Int(1, 60))],
        "typhoon_brief" => vec![("tm", Dt), ("typ", Int(1, 60))],
        "report" | "emergency" => vec![
            ("tm", Dt),
            ("codes", Multi(CODES)),
            ("rain_mode", Choice(&["days", "hours"])),
            ("rain_days", Int(1, 7)),
            ("rain_hours", Int(1, 72)),
            ("forecast", Bool),
            ("interval", Choice(&["10", "20", "30", "60"])),
            ("fc_hours", Choice(&["1", "2", "3", "6"])),
            ("fc_per", Int(1, 20)),
            ("fc_max", Int(1, 200)),
            ("per_sigun", Int(1, 10)),
            ("daw_max", Int(1, 100)),
        ],
        _ => vec![],
    };
    // 그림 작업(gif · combo · rain · forecast · alert)은 정의가 없다 — 파이썬도 tm 을 버렸다(늘 '지금', alert 만 raw tm)
    v
}

/// 인자 값 → 글자(파이썬 `str(v).strip()`, 목록은 쉼표로)
pub fn as_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.trim().to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Array(a) => a.iter().map(as_text).collect::<Vec<_>>().join(","),
        v => v.to_string().trim().to_string(),
    }
}

/// 주소 · JSON 의 참/거짓 — '1' · 'true' · 'yes' · 'on' 만 참
pub fn truthy(v: &str) -> bool {
    matches!(
        v.trim().to_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

/// 정의된 인자만, 꼴을 맞춰서(jobs.인자고르기)
pub fn pick(job: &str, args: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    for (k, spec) in specs(job) {
        let v = args.get(k).map(as_text).unwrap_or_default();
        if v.is_empty() {
            continue;
        }
        match spec {
            Spec::Int(lo, hi) => {
                if let Ok(n) = v.parse::<i64>()
                    && (lo..=hi).contains(&n)
                    && v.trim_start_matches('-')
                        .bytes()
                        .all(|b| b.is_ascii_digit())
                {
                    out.insert(k.into(), n.into());
                }
            }
            Spec::Choice(c) => {
                if c.contains(&v.as_str()) {
                    out.insert(k.into(), v.into());
                }
            }
            Spec::Multi(c) => {
                let mut got: Vec<String> = vec![];
                for x in v.split(',').map(str::trim).filter(|x| c.contains(x)) {
                    if !got.iter().any(|g| g == x) {
                        got.push(x.to_string());
                    }
                }
                if !got.is_empty() {
                    out.insert(k.into(), got.into());
                }
            }
            Spec::Bool => {
                out.insert(k.into(), truthy(&v).into());
            }
            Spec::Text(n) => {
                out.insert(k.into(), v.chars().take(n).collect::<String>().into());
            }
            Spec::Json(n) => {
                if let Some(x) = args.get(k).filter(|x| x.is_array() || x.is_object())
                    && x.to_string().len() <= n
                {
                    out.insert(k.into(), x.clone());
                }
            }
            Spec::Dt => {
                let d: String = v.chars().filter(char::is_ascii_digit).collect();
                if d.len() == 12 && NaiveDateTime::parse_from_str(&d, "%Y%m%d%H%M").is_ok() {
                    out.insert(k.into(), d.into());
                }
            }
        }
    }
    out
}

fn dt(s: &str) -> Option<NaiveDateTime> {
    let d: String = s.chars().filter(char::is_ascii_digit).take(12).collect();
    NaiveDateTime::parse_from_str(&format!("{d:0<12}"), "%Y%m%d%H%M").ok()
}

// ── 만들기 ──────────────────────────────────────────────────────────

/// 작업 하나가 쓰는 것
pub struct Env {
    pub conf: Arc<Conf>,
    pub net: Arc<Net>,
    pub progress: Arc<Mutex<Progress>>,
    /// 이 작업만의 임시 폴더(만든 파일은 큐가 출력 폴더로 옮긴다)
    pub work: PathBuf,
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub files: Vec<PathBuf>,
    pub log: Vec<String>,
    /// 사용자에게 알릴 말(jobs.알림)
    pub notice: Vec<String>,
    /// 기준 시각 YYYYMMDDHHMM(tm 인자, 없으면 None = 지금)
    pub base: Option<String>,
    /// 쓴 자료의 발표 · 기준 시각(응답 `basis`, jobs.기준들) — 일일 · 기상상황보고 · 카톡보고 · 풍수해보고 · 상황판단회의 · 한파 · 대설 · 기상전망
    pub basis: Vec<jaenan_reports::Basis>,
    /// 사람이 채우거나 확인할 칸의 글(응답 `left` 는 그 수) — `jaenan_reports::check`
    pub left: Vec<String>,
}

#[derive(Debug)]
pub enum JobError {
    /// 17시 대기 — 아직 발표 전(캐시에 안 남는다)
    Waiting(String),
    /// Rust 판에 아직 없다 — 501
    NotPorted(String),
    Failed(String),
}

impl From<String> for JobError {
    fn from(s: String) -> Self {
        JobError::Failed(s)
    }
}

/// 작업 하나 → 파일들. ⚠️ 막는 함수 — `spawn_blocking` 안에서
pub fn run(job: &str, args: &Map<String, Value>, env: &Env) -> Result<Outcome, JobError> {
    if !known(job) {
        return Err(JobError::Failed(format!("없는 작업: {job}")));
    }
    // sample=YYYYMMDDHHMM — 그 시각을 저장본으로(기상청을 거의 부르지 않는다). 기준 · '지금'도 그 시각
    let sample = args.get("sample").map(as_text).filter(|s| !s.is_empty());
    let replay = match &sample {
        Some(s) => {
            let d: String = s.chars().filter(char::is_ascii_digit).take(12).collect();
            if dt(&d).is_none() || d.len() != 12 {
                return Err(JobError::Failed(format!("sample 시각이 잘못됨: {s}")));
            }
            match crate::sample::Replay::open(&env.conf.root, &d) {
                Some(r) => Some((d, r)),
                None => {
                    return Err(JobError::Failed(format!(
                        "{d} 저장본이 없습니다(template/samples)"
                    )));
                }
            }
        }
        None => None,
    };
    jaenan_core::temps::take_notes(); // 같은 일꾼 스레드에 지난 작업이 남긴 것
    // 보고서 단계(`jaenan_core::steps::step`) → 진행(`/api/progress` steps · 큐의 진행 로그). 오래 걸린 단계는 끝날 때 로그 한 줄
    let _steps = {
        let (p, j) = (env.progress.clone(), job.to_string());
        jaenan_core::steps::watch(move |name| {
            let prev = p.lock().ok().and_then(|mut p| p.step(name));
            if let Some((s, d)) = prev.filter(|(_, d)| d.as_secs() >= SLOW_STEP_S) {
                tracing::info!("[서버] {j} — '{s}' {:.1}초 걸림", d.as_secs_f64());
            }
        })
    };
    jaenan_core::steps::step("준비");
    let mut picked = pick(job, args);
    if let Some((d, _)) = &replay {
        picked.insert("tm".into(), d.clone().into());
    }
    let base = picked.get("tm").and_then(Value::as_str).map(String::from);
    let now = replay
        .as_ref()
        .and_then(|(d, _)| dt(d))
        .unwrap_or_else(|| chrono::Local::now().naive_local());
    let tm12 = base
        .clone()
        .unwrap_or_else(|| now.format("%Y%m%d%H%M").to_string());
    let mut f = JobFetch::new(env.net.clone(), env.progress.clone());
    f.replay = replay.map(|(_, r)| r);
    let mut o = Outcome {
        base: base.clone(),
        ..Default::default()
    };
    std::fs::create_dir_all(&env.work).map_err(|e| e.to_string())?;
    jaenan_core::steps::step("만들기"); // 보고서가 제 단계를 알리지 않으면 이 이름 하나로
    let r = match job {
        "weather" | "daily" => situation(job, &picked, now, &mut f, env, &mut o),
        "gif" | "combo" | "rain" | "forecast" | "alert" | "alertimg" | "kakao" | "temp"
        | "typhoon_brief" => pics(job, args, &picked, &tm12, now, &mut f, env, &mut o),
        _ => hangul(job, args, &picked, &tm12, now, &mut f, env, &mut o),
    };
    jaenan_reports::climate::set_temp_override(None);
    let _ = jaenan_reports::climate::take_raw(); // [범위] 창 견본은 PC 판 몫
    o.log.extend(jaenan_core::temps::take_logs());
    o.notice.extend(jaenan_core::temps::take_notes());
    o.log.push(format!(
        "[서버] {job} — 기상청 자료 · 부른 주소 {}개",
        f.calls
    ));
    if let Some(rp) = &f.replay {
        o.log.push(format!(
            "[샘플] 저장본 {}건 · 저장본에 없어 새로 받음 {}건",
            rp.hits, rp.misses
        ));
    }
    r?;
    // 내보내기 전 점검 — 세어 알리기만(못 세면 0). 웹 화면 완료 줄의 '확인할 칸 N'
    o.left = jaenan_reports::check::leftovers_in(&env.conf.root, job, &o.files);
    o.log.extend(jaenan_reports::check::line(&o.left));
    Ok(o)
}

fn logo(env: &Env) -> Option<PathBuf> {
    crate::logos::path(&env.conf)
}

fn save(env: &Env, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let p = env.work.join(crate::queue::safe_file(name));
    std::fs::write(&p, bytes).map_err(|e| format!("저장 못 함 — {e}"))?;
    Ok(p)
}

fn emergency_prefs(env: &Env) -> Map<String, Value> {
    let mut p = crate::store::read_json(&env.conf.emergency_prefs);
    p.insert("daw_src".into(), "kma".into()); // 스방(내부망)은 서버에서 안 닿는다
    p
}

/// 날씨누리 특보 지도 [발효현황, 예비특보]를 날씨누리에 직접 — 받은 것만(nuri_images.py). 고르기는 `source::nuri_maps`
async fn nuri_direct(net: &Net) -> Vec<Option<Vec<u8>>> {
    {
        let c = &net.client;
        let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
        let Ok(r) = c
            .get("https://www.weather.go.kr/w/wnuri-fct2021/weather/warning.do")
            .header("User-Agent", ua)
            .timeout(std::time::Duration::from_secs(30))
            .send()
            .await
        else {
            return vec![None, None];
        };
        let Ok(html) = r.text().await else {
            return vec![None, None];
        };
        let (now, pre) = nuri_paths(&html);
        let mut out = vec![];
        for p in [now, pre] {
            let mut got = None;
            if let Some(p) = p
                && let Ok(r) = c
                    .get(format!("https://www.weather.go.kr/w/repositary/image/{p}"))
                    .header("User-Agent", ua)
                    .timeout(std::time::Duration::from_secs(30))
                    .send()
                    .await
                && r.headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|t| t.contains("image"))
            {
                got = r.bytes().await.ok().map(|b| b.to_vec());
            }
            out.push(got);
        }
        out
    }
}

/// 날씨누리 조각 페이지 → (발효현황, 예비특보) 그림 경로 — `<img … src="…wrn/img/KTKO50_….png">`, 끝이 b.png 면 예비
pub fn nuri_paths(html: &str) -> (Option<String>, Option<String>) {
    let (mut now, mut pre) = (None, None);
    for tag in html.split("<img").skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        let Some(i) = tag.find("src=\"") else {
            continue;
        };
        let src = tag[i + 5..].split('"').next().unwrap_or("");
        if !src.contains("wrn/img/") || !src.ends_with(".png") && !src.contains(".png;") {
            continue;
        }
        let path = src.split(';').next().unwrap_or("");
        let path = path
            .rsplit("/w/repositary/image/")
            .next()
            .unwrap_or("")
            .trim_start_matches('/')
            .to_string();
        let name = path.rsplit('/').next().unwrap_or("");
        if !name.starts_with("KTKO50_") {
            continue;
        }
        if name.ends_with("b.png") {
            pre.get_or_insert(path);
        } else {
            now.get_or_insert(path);
        }
    }
    (now, pre)
}

/// 오늘 17시 발표가 나왔나 → (나왔나, 상태 글) — 통보문 · 단기예보 육상 둘 다 17시(jobs.발표17시)
fn published_1700(ctx: &mut Ctx) -> (bool, String) {
    let url = format!(
        "{}/api/typ02/openApi/VilageFcstMsgService/getWthrSituation?pageNo=1&numOfRows=10&dataType=XML&stnId=159&authKey=",
        jaenan_core::kma::HOST
    );
    let hour = jaenan_core::kma::get_text(ctx.fetch, &url).and_then(|t| {
        let i = t.find("<tmFc>")?;
        let v = t[i + 6..].split('<').next()?.trim().to_string();
        v.get(8..10)?.parse::<u32>().ok()
    });
    let short = jaenan_core::short::latest_issue(ctx);
    let today17 = format!("{}1700", ctx.now.format("%Y%m%d"));
    let ok = hour.is_some_and(|h| h >= 17)
        && short
            .as_ref()
            .is_some_and(|s| s.as_str() >= today17.as_str());
    let st = format!(
        "통보문 {} · 단기예보 {}",
        hour.map(|h| format!("{h}시"))
            .unwrap_or_else(|| "?시".into()),
        short
            .as_ref()
            .and_then(|s| s.get(8..10)?.parse::<u32>().ok())
            .map(|h| format!("{h}시"))
            .unwrap_or_else(|| "?".into())
    );
    (ok, st)
}

/// 원자료가 서버가 받아 둔 곳(config/daily_src) 안인가 — 인자로 아무 파일이나 열지 않게
fn daily_src_ok(p: &str) -> bool {
    let p = std::path::Path::new(p);
    p.components().any(|c| c.as_os_str() == "daily_src")
        && !p
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
}

/// 1쪽 — 소방 파일 → 상황처리현황 · 사건 · 사고. `ai`(아침 자동의 AI 고르기 — [{key, body}])가 있으면 그 줄 · 글,
/// 없으면 점수 고르기(자살 · 시건개방 · 임산부 · 자택 심정지 등 뺌)
pub(crate) fn daily_page1(
    path: &str,
    ai: Option<&Value>,
    pick: Option<&Value>,
    o: &mut Outcome,
) -> Option<jaenan_reports::fire::Page1> {
    use jaenan_reports::fire;
    if path.starts_with("skip:") {
        o.log
            .push("[소방] 1쪽은 서식 예시로 둡니다(빨간 글씨 · 소방 없이 — 고르기 창)".into());
        return None;
    }
    if !daily_src_ok(path) {
        o.log
            .push("⚠️ [소방] 받아 둔 곳 밖의 파일이라 쓰지 않습니다".into());
        return None;
    }
    let name = crate::autodaily::orig_name(std::path::Path::new(path));
    match fire::read(std::path::Path::new(path)) {
        Ok(m) => {
            let picks: Vec<crate::daily_ai::Pick> = ai
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|x| {
                            Some(crate::daily_ai::Pick {
                                key: x["key"].as_str()?.to_string(),
                                body: x["body"]
                                    .as_array()
                                    .map(|b| {
                                        b.iter()
                                            .filter_map(|s| s.as_str().map(String::from))
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                                reason: String::new(),
                                flags: vec![],
                                fixed: None,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let ai_rows = crate::daily_ai::rows(&m.items, &picks);
            // 사람이 고른 것(고르기 창 p1_pick)이 먼저
            let hand: Option<Vec<fire::Item>> = pick.and_then(Value::as_array).map(|a| {
                m.items
                    .iter()
                    .filter(|i| a.iter().any(|x| x.as_str() == Some(i.id.as_str())))
                    .cloned()
                    .collect()
            });
            let same = |h: &Vec<fire::Item>| {
                let mut x: Vec<&str> = h.iter().map(|i| i.id.as_str()).collect();
                let mut y: Vec<&str> = picks.iter().map(|p| p.key.as_str()).collect();
                x.sort();
                y.sort();
                x == y
            };
            let rows = if !picks.is_empty()
                && ai_rows.len() == picks.len()
                && hand.as_ref().is_none_or(same)
            {
                o.log.push("[소방] AI 가 고르고 다듬은 줄을 넣음".into());
                ai_rows
            } else if let Some(h) = hand {
                let want = pick.and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
                if h.len() < want {
                    o.log.push(format!(
                        "📢 [소방] 고른 사건 · 사고 {want}개 중 {}개를 이 문서에서 찾지 못했습니다(소방이 글을 고쳤을 수 있음) — 다시 골라 주세요",
                        want - h.len()
                    ));
                }
                o.log
                    .push("[소방] 고르기 창에서 고른 사건 · 사고를 넣음".into());
                fire::rows(&h)
            } else {
                if !picks.is_empty() {
                    o.log.push(
                        "📢 [소방] AI 고른 줄을 문서에서 다 찾지 못해 점수 고르기로 넣음".into(),
                    );
                }
                fire::rows(&fire::default_pick(&m.items))
            };
            o.log.push(format!(
                "[소방] {name} — 상황처리 {}건 · 사건 · 사고 {}건 넣음{}",
                m.total(),
                rows.len(),
                if m.skipped > 0 {
                    format!(" · 자살 · 시건개방 · 임산부 {}건 뺌", m.skipped)
                } else {
                    String::new()
                }
            ));
            for w in &m.warn {
                o.log.push(format!("📢 [소방] {w}"));
            }
            Some(fire::Page1 { fire: m, rows })
        }
        Err(e) => {
            o.log
                .push(format!("⚠️ [소방] {name} 을 읽지 못했습니다: {e}"));
            None
        }
    }
}

/// 2쪽 — 행안부 파일 → 대처상황 · 주요 사고 전부 + 훈련 줄(런처 설정 p2_* 또는 기본)
pub(crate) fn daily_page2(
    path: &str,
    tm: &str,
    lp: &Map<String, Value>,
    picks: (Option<&Value>, Option<&Value>, Option<&Value>),
    o: &mut Outcome,
) -> Option<jaenan_reports::mois::Page2> {
    use jaenan_reports::mois;
    if !daily_src_ok(path) {
        o.log
            .push("⚠️ [행안부] 받아 둔 곳 밖의 파일이라 쓰지 않습니다".into());
        return None;
    }
    let s = |k: &str, d: &str| {
        lp.get(k)
            .and_then(Value::as_str)
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(d)
            .to_string()
    };
    let day = chrono::NaiveDate::parse_from_str(tm.get(..8).unwrap_or(""), "%Y%m%d").ok();
    let name = crate::autodaily::orig_name(std::path::Path::new(path));
    let mut pg = mois::Page2 {
        day,
        ndms_kind: s("p2_ndms_kind", "한파"),
        ndms_time: s("p2_ndms_time", "11:00"),
        ndms_sigun: s("p2_ndms_sigun", ""),
        etc: s("p2_etc", ""),
        ..Default::default()
    };
    o.log
        .extend(mois::guess_note(&pg).map(|n| format!("[행안부] {n}")));
    match mois::read(std::path::Path::new(path)) {
        Ok(mut m) => {
            if let Some(ai) = lp.get("p2_ai").filter(|v| v.is_object()) {
                let n = mois::polish(&mut m, ai);
                o.log.push(format!("[행안부] AI 가 다듬은 글 {n}줄 넣음"));
            }
            // 고르기 창에서 고른 것(p2_pick_b · p2_pick_a), 없으면 다
            let keep = |sel: Option<&Value>, t: &str| match sel.and_then(Value::as_array) {
                Some(a) => a.iter().any(|x| x.as_str() == Some(t)),
                None => true,
            };
            pg.blocks = m
                .blocks
                .into_iter()
                .filter(|b| keep(picks.0, &b.title))
                .collect();
            pg.accidents = m
                .accidents
                .into_iter()
                .filter(|b| keep(picks.1, &b.title))
                .collect();
            pg.panels = mois::pick_panels(
                m.panels,
                picks.2,
                lp.get("p2_ai").and_then(|v| v.get("panels")),
            );
            o.log.push(format!(
                "[행안부] {name} — 대처상황 {}개 · 주요 사고 {}건",
                pg.blocks.len(),
                pg.accidents.len()
            ));
        }
        Err(e) => {
            pg.missing = true; // '특이사항 없음' 으로 적지 않게
            o.log
                .push(format!("⚠️ [행안부] {name} 을 읽지 못했습니다: {e}"));
        }
    }
    Some(pg)
}

/// 기상상황보고 · 일일상황보고(jobs._상황보고)
fn situation(
    job: &str,
    a: &Map<String, Value>,
    now: NaiveDateTime,
    f: &mut JobFetch,
    env: &Env,
    o: &mut Outcome,
) -> Result<(), JobError> {
    let kind = if job == "daily" {
        Kind::Daily
    } else {
        Kind::Weather
    };
    let root = &env.conf.root;
    let b = |k: &str| a.get(k).and_then(Value::as_bool).unwrap_or(false);
    let n = |k: &str, d: i64| a.get(k).and_then(Value::as_i64).unwrap_or(d);
    // 기온 · 강수 자료는 정시만 있다
    let mut tm = a
        .get("tm")
        .and_then(Value::as_str)
        .map(String::from)
        .unwrap_or_else(|| now.format("%Y%m%d%H%M").to_string());
    tm = format!("{}00", &tm[..10]);
    if kind == Kind::Daily {
        // 기온 · 강수량 · 다우지점은 06시 자료(머리는 07시 보고)
        tm = jaenan_core::dates::daily_tm(&tm);
    }
    if b("wait1700") {
        let mut ctx = Ctx {
            tm: tm.clone(),
            now,
            kind,
            fetch: f,
        };
        let (ok, st) = published_1700(&mut ctx);
        if !ok {
            return Err(JobError::Waiting(st));
        }
        if &tm[8..10] < "17" {
            o.log.push(format!(
                "[17시 대기] 기준시각 {}:{} → 17:00",
                &tm[8..10],
                &tm[10..12]
            ));
            tm = format!("{}1700", &tm[..8]);
        }
    }
    let compact = b("alert_compact").then(|| n("alert_compact_n", 5).max(0) as usize);
    let mut lp = crate::store::launcher(&env.conf);
    // 웹 옵션 판(ui_prefs)에서 온 2쪽 훈련 줄이 있으면 그것이 먼저
    for k in [
        "p2_ndms_kind",
        "p2_ndms_time",
        "p2_ndms_sigun",
        "p2_etc",
        "p2_ai",
    ] {
        if let Some(v) = a.get(k) {
            lp.insert(k.into(), v.clone());
        }
    }
    let lp = lp;
    let lb = |k: &str, d: bool| lp.get(k).and_then(Value::as_bool).unwrap_or(d);
    let mut ko = jaenan_core::Opts {
        precip_start: if kind == Kind::Daily {
            a.get("rain_start")
                .and_then(Value::as_str)
                .map(String::from)
        } else {
            None
        },
        alerts: jaenan_core::alerts::TextOpts {
            valid_only: lb("alert_valid_only", true),
            soon_hours: lp
                .get("alert_soon_hours")
                .and_then(|v| {
                    v.as_i64()
                        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                })
                .unwrap_or(0),
            show_places: lb("alert_show_places", true),
            pre: a.get("alert_pre").and_then(Value::as_bool).unwrap_or(true), // 예비특보 포함 — 기본 켬(사용자 2026-12-16)
            compact,
            now: kind == Kind::Daily, // 일일 — 특보는 만드는 때 것(사용자 2026-12-16)
        },
        rain: None,
        rain_rows: None,
        rain_more: vec![], // 서버는 스방에 닿지 않는다 — 둘째 줄도 기상청 AWS
    };
    if kind == Kind::Daily {
        ko.rain_rows = jaenan_core::rain::rows_opt(
            a.get("rain1").and_then(Value::as_str),
            a.get("rain2").and_then(Value::as_str),
        );
        // 첫 줄이 1일이 아니면 그 기간으로(강수 시작을 따로 주지 않았을 때)
        if let Some(&d) = ko.rain_rows.as_ref().and_then(|r| r.first())
            && d != 1
            && ko.precip_start.is_none()
        {
            ko.precip_start = jaenan_core::rain::days_start(&tm, d);
        }
    }
    let no_rain = ko.rain_rows.as_ref().is_some_and(|r| r.is_empty());
    let mut daw_blank = false;
    if kind == Kind::Daily && !no_rain {
        if b("rain_basis") {
            ko.rain = Some(jaenan_core::rain::Given::Blank);
            daw_blank = true;
            o.notice.push("스방 강우/강풍 보고서를 받지 못해(서버는 내부망 스방에 닿지 않는다) 강수량(1강~18강) · [다우지점] 칸을 비웠습니다 — 기상청으로 대신하지 않습니다.".into());
        } else {
            if a.get("daw_src").and_then(Value::as_str) == Some("bangjae") {
                o.notice.push("스방 다우지점 자료를 받지 못해 [다우지점] 칸을 기상청 AWS 지점으로 넣었습니다(한글 길과 같다).".into());
            }
            if b("precip_avg") {
                o.notice.push("스방 평균강수량을 받지 못해 강수량(1강~18강)을 기상청 AWS 지점 값으로 넣었습니다(한글 길과 같다).".into());
            }
        }
    }
    let mut ctx = Ctx {
        tm: tm.clone(),
        now,
        kind,
        fetch: f,
    };
    let full = jaenan_core::full(&mut ctx, &ko);
    o.basis.extend(
        full.basis
            .iter()
            .map(|(n, at)| jaenan_reports::Basis::new(n, at)),
    );
    jaenan_core::steps::step("다우지점");
    let daw = if kind == Kind::Daily && !daw_blank {
        jaenan_reports::daily_daw_kma(
            &mut ctx,
            root,
            n("daw_per", 2) as usize,
            n("daw_total", 10) as usize,
        )
    } else {
        Some(vec![])
    };
    jaenan_core::steps::step("날씨누리 특보 지도");
    let maps = if kind == Kind::Weather {
        let net = &env.net;
        let (m, line) = net.handle.block_on(jaenan_core::source::nuri_maps(
            &**net,
            net.mode().0,
            &net.health,
            || nuri_direct(net),
        ));
        o.log.push(format!("[자료 받는 곳] {line}"));
        m
    } else {
        vec![]
    };
    if kind == Kind::Weather {
        o.log.push(format!(
            "[날씨누리] 특보 지도 {}/{}장",
            maps.iter().filter(|m| m.is_some()).count(),
            maps.len()
        ));
    }
    let wo = jaenan_reports::WeatherOpts {
        icons: a.get("wicon").and_then(Value::as_str) != Some("text"),
        icon_mm: n("wicon_mm", 8) as f64,
        icon_dir: root.join("template/icons/weather"),
        logo: logo(env),
        maps,
        daw_lost: daw.is_none(),
        daw: daw.unwrap_or_default(),
        daw_off: false,
        alert_end: jaenan_reports::AlertEnd::from_opt(
            a.get("alert_end").and_then(Value::as_str),
            a.get("alert_end_below")
                .is_some_and(|v| v.as_bool() == Some(true) || v.as_str() == Some("1")),
        ),
        // 원자료 파일(fire_file · mois_file — 아침 자동 autodaily.rs 가 받아 넘긴다)이 있으면 1 · 2쪽을 채운다.
        // 없으면 예전처럼 1쪽은 서식 견본, 2쪽은 지운다(PC 에서 골라 만든다)
        page2: (kind == Kind::Daily)
            .then(|| a.get("mois_file").and_then(Value::as_str))
            .flatten()
            .and_then(|p| {
                daily_page2(
                    p,
                    &tm,
                    &lp,
                    (a.get("p2_pick_b"), a.get("p2_pick_a"), a.get("p2_pick_x")),
                    o,
                )
            }),
        page1: (kind == Kind::Daily)
            .then(|| a.get("fire_file").and_then(Value::as_str))
            .flatten()
            .and_then(|p| daily_page1(p, a.get("p1_ai"), a.get("p1_pick"), o)),
        // 조판 장평 · 자간 한도 — PC 런처 전역 설정(fit_min_ratio · fit_min_spacing)이 보내 준 값
        fit: jaenan_reports::fit_from(&lp),
    };
    let name = kind.name();
    let out = env.work.join(format!("{name}_{tm}.hwpx"));
    let tpl = jaenan_reports::template_of(job).ok_or_else(|| format!("{job} 서식이 없습니다"))?;
    jaenan_core::steps::step("한글 채우기");
    // 기상 글 다듬기 규칙 — 부산 · 울산 빼기 · 경남 줄여 쓰기 · 예상 강수량은 경남 것만(PC 앱과 같은 jaenan_reports::wx_text, 사용자 2026-12-15)
    let full = jaenan_reports::wx_text(&full, kind, a, &tm);
    let made = jaenan_reports::situation(&ctx, &full, &jaenan_reports::tpl(root, tpl), &out, &wo)?; // 관리자가 올린 서식이 있으면 그것(tpl.rs)
    o.log.push(format!(
        "[서버] 날씨 아이콘 {} · 지도 {} · 조각 글자 {:?}{}",
        made.icons,
        made.maps,
        made.rich,
        if made.skipped.is_empty() {
            String::new()
        } else {
            format!(" · 못 넣음 {:?}", made.skipped)
        }
    ));
    o.files.push(out);
    Ok(())
}

fn num(a: &Map<String, Value>, k: &str) -> Option<f64> {
    a.get(k).and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
    })
}

fn list(a: &Map<String, Value>, k: &str) -> Vec<String> {
    match a.get(k) {
        Some(Value::Array(v)) => v
            .iter()
            .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(t)) => t
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        _ => vec![],
    }
}

/// 상황판단회의 항목 목록(문자열 JSON 이어도) → [Item](jobs.항목고르기 — 30개 · 글 300자 · 세부 6개)
pub fn items(v: Option<&Value>) -> Option<Vec<jaenan_reports::nature::Item>> {
    let v = v?;
    let v = if let Some(t) = v.as_str() {
        serde_json::from_str(t).ok()?
    } else {
        v.clone()
    };
    Some(
        v.as_array()?
            .iter()
            .take(30)
            .filter_map(|x| {
                let (text, subs) = match x {
                    Value::String(t) => (t.clone(), vec![]),
                    o => (
                        o.get("text")?.as_str()?.to_string(),
                        o.get("subs")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(|y| {
                                        y.as_str().map(|s| s.chars().take(300).collect::<String>())
                                    })
                                    .filter(|y| !y.trim().is_empty())
                                    .take(6)
                                    .collect()
                            })
                            .unwrap_or_default(),
                    ),
                };
                let text: String = text.trim().chars().take(300).collect();
                (!text.is_empty()).then_some(jaenan_reports::nature::Item { text, subs })
            })
            .collect(),
    )
}

/// 한글 보고서(자연재난과 · 긴급 · 태풍) — PC 판 `local::climate` 와 같은 함수, 서버 설정으로
#[allow(clippy::too_many_arguments)]
fn hangul(
    job: &str,
    raw: &Map<String, Value>,
    a: &Map<String, Value>,
    tm12: &str,
    now: NaiveDateTime,
    f: &mut JobFetch,
    env: &Env,
    o: &mut Outcome,
) -> Result<(), JobError> {
    use jaenan_reports::climate as c;
    let name = match job {
        "cold" => "한파대처상황보고",
        "snow" => "대설대처상황보고",
        "winter" => "기후기상전망보고",
        "winter5" => "상세기상전망보고",
        "outlook" => "풍수해기상전망보고",
        "rainfc" => "기상상황및강우예상보고",
        "report" | "emergency" => "긴급상황보고",
        "nature" => "풍수해보고",
        "meeting" => "상황판단회의",
        "typhoon" => "태풍예상경로보고",
        "typhoon_meeting" => "태풍상황판단회의",
        _ => return Err(JobError::NotPorted(job.into())),
    };
    let root = env.conf.root.clone();
    let s = |k: &str| {
        a.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(String::from)
    };
    let d = |k: &str| s(k).and_then(|v| dt(&v));
    let title = s("title");
    let mut ctx = Ctx {
        tm: tm12.to_string(),
        now,
        kind: Kind::Weather,
        fetch: f,
    };
    let cenv = c::Env {
        root: root.clone(),
        logo: logo(env),
    };
    let out = env.work.join(format!("{name}_{tm12}.hwpx"));
    if matches!(job, "cold" | "snow" | "winter") {
        let src = s("temp_src").unwrap_or_default();
        o.log.push(if src == "bangjae" {
            "[자연재난과] 현재기온 — 스방은 서버에서 닿지 않아 기상청 AWS 대표지점으로".into()
        } else {
            "[자연재난과] 현재기온 — 기상청 AWS 대표지점".into()
        });
    }
    let view = c::ViewArgs {
        acc_view: "127.8,35.9,2".into(),
        radar_view: "2,43,32".into(),
    };
    let ta = c::TitleArgs {
        title: title.clone(),
        pics: vec![String::new(); 3],
        boxes: Default::default(),
        dist: s("dist").unwrap_or_default(),
    };
    let made = match job {
        "cold" => c::cold(
            &mut ctx,
            &cenv,
            &c::ColdArgs {
                title,
                stage: s("stage"),
                pics: vec![String::new(); 3],
                boxes: Default::default(),
            },
            &out,
        )
        .map(|b| o.basis.extend(b)),
        "snow" => c::snow(&mut ctx, &cenv, &ta, &out).map(|b| o.basis.extend(b)),
        "winter" => c::winter(&mut ctx, &cenv, &ta, &out).map(|b| o.basis.extend(b)),
        "winter5" => c::winter5(&mut ctx, &cenv, &ta, &out),
        "outlook" => c::outlook(&mut ctx, &cenv, &ta, &out),
        "rainfc" => c::rainfc(
            &mut ctx,
            &cenv,
            &c::RainFcArgs {
                title,
                start: d("start"),
                end: d("end"),
                view,
            },
            &out,
        ),
        "report" | "emergency" => jaenan_reports::emergency::report(
            &mut ctx,
            &cenv,
            &report_args(a, &emergency_prefs(env)),
            &out,
        ),
        "nature" => {
            use jaenan_reports::nature as n;
            let mut na = n::NatureArgs {
                start: d("start"),
                end: d("end"),
                view,
                ..Default::default()
            };
            if let Some(v) = s("kind") {
                na.kind = v;
            }
            if let Some(v) = a.get("tail").and_then(Value::as_str) {
                na.tail = v.to_string();
            }
            na.title = s("title"); // 옵션 창 머리 칸(미리 채운 제목)
            if let Some(v) = s("stage") {
                na.stage = v;
            }
            if let Some(v) = s("daw_mode") {
                na.daw_mode = v;
            }
            let w = list(a, "wrn");
            if !w.is_empty() {
                na.wrn = w;
            }
            if let Some(v) = num(a, "dist_days") {
                na.dist_days = (v as i64).clamp(1, 3);
            }
            n::nature(&mut ctx, &cenv, &na, &out).map(|b| o.basis.extend(b))
        }
        "meeting" => {
            use jaenan_reports::nature as n;
            let mut sets = std::collections::HashMap::new();
            for k in ["특보지역현황", "과거사례", "조위현황", "적설현황"] {
                if let Some(v) = items(raw.get(k)) {
                    sets.insert(k.to_string(), v);
                }
            }
            let kinds = list(a, "kinds");
            let ma = n::MeetingArgs {
                title,
                start: d("start"),
                end: d("end"),
                kinds: if kinds.is_empty() {
                    vec!["호우".into()]
                } else {
                    kinds
                },
                focus: items(raw.get("중점유의사항")).unwrap_or_default(),
                actions: items(raw.get("조치계획")).unwrap_or_default(),
                sets,
                // 하천 수위 — 지도 서버가 10분마다 받아 둔 것(열쇠는 JobFetch 가 붙인다). 못 받으면 '-'
                river_url: env
                    .net
                    .has_gn()
                    .then(|| format!("{}/api/river", env.net.gn_url)),
                view,
                place: raw
                    .get("place")
                    .map(crate::jobs::as_text)
                    .filter(|v| !v.is_empty()),
                chair: raw
                    .get("chair")
                    .map(crate::jobs::as_text)
                    .filter(|v| !v.is_empty()),
                attend: raw
                    .get("attend")
                    .map(crate::jobs::as_text)
                    .filter(|v| !v.is_empty()),
                // 스방은 행망 PC 에서만 — 서버는 늘 기상청 AWS
                rain_bangjae: None,
                wind_bangjae: None,
                // 기상 글은 규칙만(부산 · 울산 빼기 · 경남 강수량만) — AI 다듬기는 PC 앱 길
                polish: None,
                fit: None,
            };
            if raw.get("rain_src").map(crate::jobs::as_text).as_deref() == Some("bangjae") {
                jaenan_core::temps::push_note(
                    "서버에서는 스방에 닿지 않아 강우 · 풍속을 기상청 AWS 로 채웠다(스방은 행망 PC 의 [이 PC 에서 만들기])".into(),
                );
            }
            n::meeting(&mut ctx, &cenv, &ma, &out).map(|b| o.basis.extend(b))
        }
        _ => {
            let ta = jaenan_reports::typhoon::TyphoonArgs {
                title,
                typ: num(a, "typ").map(|v| v as u32),
                any_state: false,
            };
            if job == "typhoon" {
                jaenan_reports::typhoon::route(&mut ctx, &cenv, &ta, &out)
            } else {
                jaenan_reports::typhoon::meeting(&mut ctx, &cenv, &ta, &out)
            }
        }
    };
    made?;
    o.files.push(out);
    Ok(())
}

/// 긴급보고서 옵션 — 요청 인자가 이기고, 없으면 서버 emergency_prefs.json(jobs._긴급설정)
fn report_args(
    a: &Map<String, Value>,
    prefs: &Map<String, Value>,
) -> jaenan_reports::emergency::ReportArgs {
    let mut m = prefs.clone();
    for (k, v) in a {
        if k != "tm" {
            m.insert(k.clone(), v.clone());
        }
    }
    let mut r = jaenan_reports::emergency::ReportArgs::default();
    let codes = list(&m, "codes");
    if !codes.is_empty() {
        r.codes = codes;
    }
    if let Some(d) = num(&m, "rain_days") {
        r.rain_days = (d as i64).clamp(1, 7);
    }
    if m.get("rain_mode").and_then(Value::as_str) == Some("hours") {
        r.rain_hours = Some(num(&m, "rain_hours").unwrap_or(3.0) as u32);
    }
    if m.get("forecast").and_then(Value::as_bool) == Some(false) {
        r.forecast = false;
    }
    for (k, slot) in [
        ("per_sigun", &mut r.per_sigun),
        ("daw_max", &mut r.daw_max),
        ("fc_per", &mut r.fc_per),
        ("fc_max", &mut r.fc_max),
    ] {
        if let Some(v) = num(&m, k) {
            *slot = v as usize;
        }
    }
    if let Some(v) = num(&m, "interval") {
        r.interval = v as u32;
    }
    if let Some(v) = num(&m, "fc_hours") {
        r.fc_hours = v;
    }
    r
}

/// 그림 · 글 작업(카톡 · 특보 지도 · 기온표 · 빠른 단추 · 태풍 브리핑)
#[allow(clippy::too_many_arguments)]
fn pics(
    job: &str,
    raw: &Map<String, Value>,
    a: &Map<String, Value>,
    tm12: &str,
    now: NaiveDateTime,
    f: &mut JobFetch,
    env: &Env,
    o: &mut Outcome,
) -> Result<(), JobError> {
    let root = env.conf.root.clone();
    let mut ctx = Ctx {
        tm: tm12.to_string(),
        now,
        kind: Kind::Weather,
        fetch: f,
    };
    let mut files = vec![];
    match job {
        "kakao" => {
            use jaenan_reports::kakao;
            let lp = crate::store::launcher(&env.conf);
            let ka = kakao::KakaoArgs {
                do_precip: a.get("do_precip").and_then(Value::as_bool).unwrap_or(true),
                precip_start: a
                    .get("precip_start")
                    .and_then(Value::as_str)
                    .filter(|v| !v.trim().is_empty())
                    .map(String::from),
                show_places: lp
                    .get("alert_show_places")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                ..Default::default() // 서버는 스방에 닿지 않는다 — 기상청 AWS
            };
            let m = kakao::make_ex(&mut ctx, &root, &ka)?;
            o.basis.extend(
                m.basis
                    .iter()
                    .map(|(n, at)| jaenan_reports::Basis::new(n, at)),
            );
            let (txt, png) = (m.text, m.png);
            let stem = format!("카톡보고_{}_{}시", &tm12[..8], &tm12[8..10]);
            files.push(save(env, &format!("{stem}.txt"), &kakao::file_text(&txt))?);
            files.push(save(env, &format!("{stem}.png"), &png)?);
        }
        "alert" | "alertimg" => {
            use jaenan_reports::alert_img as ai;
            let p = crate::store::launcher(&env.conf);
            let d = ai::AlertImgArgs::default();
            let pb = |k: &str, dv: bool| p.get(k).and_then(Value::as_bool).unwrap_or(dv);
            let pn = |k: &str, dv: f64| {
                p.get(k)
                    .and_then(|v| {
                        v.as_f64()
                            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                    })
                    .unwrap_or(dv)
            };
            let wrn: Vec<String> = raw
                .get("wrn")
                .map(as_text)
                .filter(|s| !s.is_empty())
                .or_else(|| p.get("alert_image_wrn").map(as_text))
                .map(|s| {
                    s.split(',')
                        .map(|x| x.trim().to_string())
                        .filter(|x| !x.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let base = raw
                .get("tm")
                .map(as_text)
                .and_then(|t| dt(&t))
                .or_else(|| raw.get("sample").map(as_text).and_then(|t| dt(&t)));
            let aa = ai::AlertImgArgs {
                wrn,
                valid_only: pb("alert_valid_only", d.valid_only),
                soon_hours: pn("alert_soon_hours", d.soon_hours as f64) as i64,
                show_places: pb("alert_show_places", d.show_places),
                show_pending: pb("alert_show_pending", d.show_pending),
                compact: pb("alert_compact", d.compact),
                compact_threshold: pn("alert_compact_threshold", d.compact_threshold as f64)
                    as usize,
                only_active: pb("alert_only_active", d.only_active)
                    && !raw
                        .get("include_empty")
                        .map(as_text)
                        .is_some_and(|v| truthy(&v)),
                prelim: pb("alert_image_prelim", d.prelim) && base.is_none(), // 예비특보 지도는 '지금' 것뿐
                base,
            };
            if let Some(m) = ai::make(&mut ctx, &aa, &mut o.log)? {
                files.push(save(env, &m.name, &m.png)?);
            }
        }
        "temp" => {
            let n = a.get("extra_n").and_then(Value::as_i64).unwrap_or(6) as usize;
            let png = jaenan_reports::temp_table::make(
                &mut ctx,
                &root,
                &jaenan_reports::temp_table::TempArgs { extra_n: n },
            )?;
            files.push(save(env, &format!("gn_temp_{}.png", &tm12[..8]), &png)?);
        }
        // 긴급보고 빠른 단추 — 기준은 '지금'(파이썬 서버판도 tm 을 받지 않는다)
        "forecast" => {
            let h = if as_text(raw.get("hours").unwrap_or(&Value::Null)) == "6" {
                6
            } else {
                3
            };
            let (n, png) =
                jaenan_reports::quick::forecast_with(&mut ctx, &root, h, &emergency_prefs(env))?;
            files.push(save(env, &n, &png)?);
        }
        "rain" => {
            for (n, png) in jaenan_reports::quick::rain_with(
                &mut ctx,
                &root,
                &jaenan_reports::quick::RainArgs::from_prefs(&emergency_prefs(env)),
            )? {
                files.push(save(env, &n, &png)?);
            }
        }
        "combo" => {
            let mut ca = jaenan_reports::quick::ComboArgs::from_prefs(&emergency_prefs(env));
            match raw.get("pages").map(as_text).as_deref() {
                Some("1") => ca.pages = 1,
                Some("2") => ca.pages = 2,
                _ => {}
            }
            match raw.get("theme").map(as_text).as_deref() {
                Some("dark") => ca.dark = true,
                Some("light") => ca.dark = false,
                _ => {}
            }
            for (n, png) in jaenan_reports::quick::combo(&mut ctx, &root, &ca)? {
                files.push(save(env, &n, &png)?);
            }
        }
        "gif" => {
            let (n, b) = jaenan_reports::quick::gif_with(&mut ctx, &root, &emergency_prefs(env))?;
            files.push(save(env, &n, &b)?);
        }
        _ => {
            use jaenan_reports::{typhoon, typhoon_brief as tb};
            let t = dt(tm12).ok_or_else(|| "기준 일시가 잘못됨".to_string())?;
            let typ = num(a, "typ").map(|v| v as u32);
            let ty = typhoon::pick(&mut ctx, t, typ, false)?;
            let html = tb::make(
                &mut ctx,
                &root,
                &typhoon::TyphoonArgs {
                    title: None,
                    typ: Some(ty.typ),
                    any_state: false,
                },
            )?;
            files.push(save(env, &tb::file_name(ty.typ, t), html.as_bytes())?);
        }
    }
    o.files.extend(files);
    Ok(())
}

/// 상황판단회의 Ⅱ장 문구 후보(template/상황판단회의_문구.json)
pub fn phrases(root: &Path) -> Result<Value, String> {
    let p = root.join("template/상황판단회의_문구.json");
    let b = std::fs::read(&p).map_err(|e| format!("문구 파일을 못 읽음: {e}"))?;
    serde_json::from_slice(&b).map_err(|e| format!("문구 파일 형식: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn m(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn 일일상황보고_원자료_인자는_남는다() {
        // 예전에는 daily 목록에 없어 버려졌다 — 아침 자동 · 웹 만들기의 1 · 2쪽이 견본으로 나갔다(2026-12-13)
        let p = pick(
            "daily",
            &m(json!({
                "fire_file": "/config/daily_src/20261213/fire__a.hwpx",
                "mois_file": "/config/daily_src/20261213/mois__b.hwp",
                "p1_ai": [{"key": "k1", "body": ["가"]}],
                "p1_pick": ["k1", "k2"],
                "p2_pick_b": [],
                "p2_ndms_kind": "한파",
            })),
        );
        assert_eq!(
            p["fire_file"],
            json!("/config/daily_src/20261213/fire__a.hwpx")
        );
        assert_eq!(
            p["mois_file"],
            json!("/config/daily_src/20261213/mois__b.hwp")
        );
        assert_eq!(p["p1_ai"][0]["key"], json!("k1"));
        assert_eq!(p["p1_pick"], json!(["k1", "k2"]));
        assert!(!p.contains_key("p2_pick_b")); // 빈 목록은 '고른 것 없음' — 다 넣기
        assert_eq!(p["p2_ndms_kind"], json!("한파"));
    }

    #[test]
    fn picks_args() {
        let p = pick(
            "daily",
            &m(
                json!({"tm": "2026-12-07 17:00", "wicon": "x", "wicon_mm": "31", "daw_per": 2, "wait1700": "1", "zzz": 1, "rain_basis": false}),
            ),
        );
        assert_eq!(
            Value::Object(p),
            json!({"tm": "202612071700", "daw_per": 2, "wait1700": true, "rain_basis": false})
        );
        let p = pick(
            "nature",
            &m(
                json!({"wrn": "호우,강풍,호우,모름", "tail": "(1보)", "kind": "가나다라마바사아자차카"}),
            ),
        );
        assert_eq!(
            Value::Object(p),
            json!({"wrn": ["호우", "강풍"], "tail": "(1보)", "kind": "가나다라마바사아자차"})
        );
        let p = pick(
            "report",
            &m(json!({"codes": ["R", "T", "Q"], "interval": 20, "tm": "202613011200"})),
        );
        assert_eq!(
            Value::Object(p),
            json!({"codes": ["R", "T"], "interval": "20"})
        );
        assert!(pick("gif", &m(json!({"tm": "202612071700"}))).is_empty());
    }

    #[test]
    fn truth() {
        assert!(truthy("1") && truthy("True") && truthy(" on "));
        assert!(!truthy("0") && !truthy("false") && !truthy(""));
    }

    #[test]
    fn table_complete() {
        for (j, ..) in JOBS {
            assert!(known(j));
        }
        assert!(!known("nope"));
    }

    #[test]
    fn nuri() {
        let h = r#"<img alt="a" src="/w/repositary/image/wrn/img/KTKO50_202612071700_108.png;jsessionid=1"><img src="/w/repositary/image/wrn/img/KTKO50_202612071700_108b.png"><img src="/x/y.png">"#;
        assert_eq!(
            nuri_paths(h),
            (
                Some("wrn/img/KTKO50_202612071700_108.png".into()),
                Some("wrn/img/KTKO50_202612071700_108b.png".into())
            )
        );
    }

    #[test]
    fn meeting_items() {
        let v = items(Some(&json!(
            "[\"하나\", {\"text\": \" 둘 \", \"subs\": [\"- a\", \" \"]}, {\"x\": 1}]"
        )))
        .unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[1].text, "둘");
        assert_eq!(v[1].subs, vec!["- a".to_string()]);
    }

    #[test]
    fn report_prefs_then_args() {
        let r = report_args(
            &m(json!({"rain_days": 3})),
            &m(json!({"rain_days": 5, "rain_mode": "hours", "rain_hours": 6})),
        );
        assert_eq!(r.rain_days, 3);
        assert_eq!(r.rain_hours, Some(6));
    }
}
