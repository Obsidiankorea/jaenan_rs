//! 이 PC 에서 만드는 보고서(3단계 — 옮긴 것부터). 지금은 기상상황보고 · 일일상황보고.
//!
//! - 기상청 자료: `crate::kma::JobFetch`(kma_guard 규칙 — 서버 중계/직접 · 504 한 번 더 · 10분 길 바꾸기 · 같은 자료 계속 실패면 건너뛰기) + 설정(`kma::opts`)
//! - 칸 값 · 꾸밀 거리: `jaenan_core::full`, 서식에 넣기: `jaenan_reports::situation`(파이썬 서버판과 칸 · 표 · 그림이 같다 — 기준 시험)
//! - 날씨누리 특보 지도(기상상황보고): 날씨누리 '특보(종합)' 조각 페이지에서 지금 그림 파일명을 알아내 받는다(nuri_images.py)
//! - 일일상황보고 강수량 · [다우지점] 출처: '강우/강풍 보고서 기준' · 스방 평균강수량 · 다우지점 스방(`crate::daily` — 파이썬 rhwp 길과 같은 차례)

use crate::home;
use jaenan_core::{Ctx, Kind};
use jaenan_reports::web::Src;
use std::path::PathBuf;
use std::time::Duration;

/// 날씨누리 특보 지도 [발효현황, 예비특보] — 받은 것만. 자료 받는 곳대로(지도 서버 `/api/report-data/nuri` · 날씨누리 직접). → (지도, 로그 한 줄)
pub fn nuri_maps() -> (Vec<Option<Vec<u8>>>, String) {
    if crate::sample::active() {
        return (vec![None, None], "샘플 재생 — 지난 지도는 없다".into());
    }
    tauri::async_runtime::block_on(crate::kma::nuri_maps(nuri_direct))
}

/// 날씨누리에 직접 — 특보(종합) 조각 페이지에서 지금 그림 파일명을 알아내 받는다(nuri_images.py)
async fn nuri_direct() -> Vec<Option<Vec<u8>>> {
    let c = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .build()
        .unwrap();
    {
        let Ok(r) = c
            .get("https://www.weather.go.kr/w/wnuri-fct2021/weather/warning.do")
            .send()
            .await
        else {
            return vec![None, None];
        };
        let Ok(html) = r.text().await else {
            return vec![None, None];
        };
        let img = regex::Regex::new(r#"<img[^>]+>"#).unwrap();
        let src = regex::Regex::new(r#"src="([^"]*wrn/img/[^"]+\.png)"#).unwrap();
        let (mut now, mut pre) = (None, None);
        for t in img.find_iter(&html) {
            let Some(m) = src.captures(t.as_str()) else {
                continue;
            };
            let path = m[1]
                .split(';')
                .next()
                .unwrap_or("")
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
                pre.get_or_insert(path)
            } else {
                now.get_or_insert(path)
            };
        }
        let mut out = vec![];
        for p in [now, pre] {
            let mut got = None;
            if let Some(p) = p
                && let Ok(r) = c
                    .get(format!("https://www.weather.go.kr/w/repositary/image/{p}"))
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

fn logo(p: &serde_json::Map<String, serde_json::Value>) -> Option<PathBuf> {
    // 미리보기에서 로고를 바꾸면 그 값(설정에도 저장한다) — 없으면 설정
    let prefs = home::prefs();
    let name = p
        .get("logo")
        .filter(|v| v.as_str().is_some_and(|s| !s.is_empty()))
        .or_else(|| prefs.get("logo"))
        .and_then(|v| v.as_str())
        .map(String::from)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "도민과 함께 경남 대도약".into());
    let root = home::root();
    [root.join("logos"), root.join("template").join("logos")]
        .into_iter()
        .map(|d| d.join(format!("{name}.png")))
        .find(|p| p.is_file())
        .or_else(|| {
            Some(root.join("template/logos/도민과 함께 경남 대도약.png")).filter(|p| p.is_file())
        })
}

/// 기상상황보고 · 일일상황보고를 이 PC 에서 — 막히는 일(기상청 · 그림)이라 spawn_blocking 안에서 부른다. → (파일, 로그 줄)
/// 사람이 꼭 봐야 할 메모(대신 채운 현재기온 등, `temps::take_notes`) → '📢 ' 줄(앱이 팝업으로)
/// 알아 두면 되는 것(`take_logs`)은 📢 없이 — 로그에만 남는다
pub(crate) fn notes(log: &mut Vec<String>) {
    log.extend(jaenan_core::temps::take_logs());
    log.extend(
        jaenan_core::temps::take_notes()
            .into_iter()
            .map(|n| format!("📢 {n}")),
    );
}

/// 일일상황보고 2쪽 「재난안전 예방활동 등」 — 옵션(p2_*)과 고른 행안부 일일상황 파일. 끄면 None(그 쪽을 지운다)
pub(crate) fn page2(
    p: &serde_json::Map<String, serde_json::Value>,
    tm12: &str,
    log: &mut Vec<String>,
    auto: bool,
) -> Option<jaenan_reports::mois::Page2> {
    use jaenan_reports::mois;
    let s = |k: &str, d: &str| {
        p.get(k)
            .and_then(|v| v.as_str())
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(d)
            .to_string()
    };
    let day = chrono::NaiveDate::parse_from_str(tm12.get(..8).unwrap_or(""), "%Y%m%d").ok();
    let mut pg = mois::Page2 {
        day,
        ndms_kind: s("p2_ndms_kind", "한파"),
        ndms_time: s("p2_ndms_time", "11:00"),
        // 시군은 그날 훈련 것 — 적은 그날에만 쓰고 다음 날은 요일 차례로
        ndms_sigun: jaenan_ui::opts::day_value(p, "p2_ndms_sigun", "p2_ndms_day", tm12)
            .unwrap_or_default(),
        etc: s("p2_etc", ""),
        ..Default::default()
    };
    log.extend(mois::guess_note(&pg).map(|n| format!("[행안부] {n}")));
    // 그날 고른 파일이 아니면(고르지 않았거나 어제 것) — 이 PC 에서 찾고 없으면 홈페이지에서 받아 항목을 다 넣는다
    let saved = s("p2_mois", "");
    let (path, keep) = match day {
        Some(d) if auto && !for_day(Src::Mois, &saved, d) && !picked_for(p, d) => (
            crate::dailysrc::find_or_get(Src::Mois, Some(&saved), d, log)
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_default(),
            false,
        ),
        _ => (saved, true),
    };
    if path.is_empty() {
        log.push(
            "[행안부] 일일상황 파일이 없어 대처상황 · 주요 사고 자리에 '받지 못함'을 빨갛게 적었습니다"
                .into(),
        );
        pg.missing = true;
        return Some(pg);
    }
    let f = std::path::Path::new(&path);
    let name = f
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    match mois::read(f) {
        Ok(mut m) => {
            log.push(format!("원문 [행안부] {path}")); // 만든 뒤 [원문 열기] 확인 창(사용자 2026-12-16)
            // 🤖 AI 다듬은 글(고르기 창 — 서버가) — 이 파일로 고른 것일 때만
            if let Some(ai) = p.get("p2_ai").filter(|v| v.is_object() && keep) {
                let ch = mois::polish_diff(&mut m, ai);
                log.push(format!("[행안부] AI 가 다듬은 글 {}줄 넣음", ch.len()));
                for (a, b) in ch {
                    log.push(change_line("행안부", &a, &b));
                }
            }
            // 고른 것 — 저장된 목록이 없으면(처음) 다
            let picked = |k: &str, t: &str| match p.get(k).and_then(|v| v.as_array()) {
                Some(a) if keep => a.iter().any(|x| x.as_str() == Some(t)),
                _ => true,
            };
            pg.blocks = m
                .blocks
                .into_iter()
                .filter(|b| picked("p2_pick_b", &b.title))
                .collect();
            pg.accidents = m
                .accidents
                .into_iter()
                .filter(|b| picked("p2_pick_a", &b.title))
                .collect();
            pg.panels = mois::pick_panels(
                m.panels,
                p.get("p2_pick_x").filter(|_| keep),
                p.get("p2_ai")
                    .filter(|_| keep)
                    .and_then(|v| v.get("panels")),
            );
            log.push(format!(
                "[행안부] {name} — 대처상황 {}개 · 주요 사고 {}건",
                pg.blocks.len(),
                pg.accidents.len()
            ));
            // 파일 이름 앞 'yymmdd' 가 보고일과 다르면 알림(어제 파일을 그대로 둔 것)
            if let (Some(d), Some(y)) = (day, name.get(..6))
                && y.chars().all(|c| c.is_ascii_digit())
                && y != d.format("%y%m%d").to_string()
            {
                log.push(format!(
                    "⚠️ [행안부] 파일 날짜({y})가 보고일({})과 다릅니다",
                    d.format("%y%m%d")
                ));
            }
        }
        Err(e) => {
            pg.missing = true;
            log.push(format!("⚠️ [행안부] {name} 을 읽지 못했습니다: {e}"));
        }
    }
    Some(pg)
}

/// 고르기 창에서 이 보고일로 고른 것인가(`pick_day`) — 다른 날 파일을 일부러 골랐어도 그대로 쓴다(2026-12-13 — 예전에는 버리고 그날 것을 다시 찾아 같은 문서가 나왔다)
/// 고른 지 12시간 안이면 날짜가 어긋나도 고른 그대로(사용자 "이미 만든 것 말고 새로 고른 걸로")
pub fn picked_for(p: &serde_json::Map<String, serde_json::Value>, d: chrono::NaiveDate) -> bool {
    p.get("pick_day").and_then(|v| v.as_str()) == Some(d.format("%Y%m%d").to_string().as_str())
        || p.get("pick_at")
            .and_then(|v| v.as_i64())
            .is_some_and(|t| (chrono::Utc::now().timestamp_millis() - t).abs() < 12 * 3600 * 1000)
}

/// 저장된 파일이 그날(보고일) 것인가 — `jaenan_reports::web::for_day`
pub fn for_day(src: Src, path: &str, d: chrono::NaiveDate) -> bool {
    jaenan_reports::web::for_day(src, path, d)
}

/// 일일상황보고 1쪽 「재난안전 상황관리 현황」 — 고른 소방 일일상황 파일(p1_fire)과 고른 사건 · 사고(p1_pick, 없으면 화재부터 5개).
/// 파일이 없으면 None(서식 견본 그대로)
pub(crate) fn page1(
    p: &serde_json::Map<String, serde_json::Value>,
    tm12: &str,
    log: &mut Vec<String>,
    auto: bool,
) -> Option<jaenan_reports::fire::Page1> {
    use jaenan_reports::fire;
    let day = chrono::NaiveDate::parse_from_str(tm12.get(..8).unwrap_or(""), "%Y%m%d").ok();
    let saved = p
        .get("p1_fire")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    // [소방 없이] — 그날만 서식 견본 그대로
    if let Some(d) = day
        && saved == format!("skip:{}", d.format("%Y%m%d"))
    {
        return None;
    }
    // 그날 고른 파일이 아니면 — 이 PC 에서 찾고 없으면 홈페이지에서 받아 처음 고르기(화재부터 5개)로
    let (path, keep) = match day {
        Some(d) if auto && !for_day(Src::Fire, &saved, d) && !picked_for(p, d) => (
            crate::dailysrc::find_or_get(Src::Fire, Some(&saved), d, log)?
                .to_string_lossy()
                .to_string(),
            false,
        ),
        _ if saved.trim().is_empty() => return None,
        _ => (saved, true),
    };
    let f = std::path::Path::new(&path);
    let name = f
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let m = match fire::read(f) {
        Ok(m) => {
            log.push(format!("원문 [소방] {path}")); // 만든 뒤 [원문 열기] 확인 창(사용자 2026-12-16)
            m
        }
        Err(e) => {
            log.push(format!("⚠️ [소방] {name} 을 읽지 못했습니다: {e}"));
            return None;
        }
    };
    let items: Vec<fire::Item> = match p.get("p1_pick").and_then(|v| v.as_array()) {
        Some(a) if keep => m
            .items
            .iter()
            .filter(|i| a.iter().any(|x| x.as_str() == Some(i.id.as_str())))
            .cloned()
            .collect(),
        _ => fire::default_pick(&m.items),
    };
    // AI 고르기(고르기 창 🤖 — 서버가) 다듬은 줄 — 고른 항목이 AI 가 고른 그대로일 때만
    let ai = p.get("p1_ai").map(fire::ai_picks).unwrap_or_default();
    let same = {
        let mut a: Vec<&str> = ai.iter().map(|x| x.0.as_str()).collect();
        let mut b: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
        a.sort();
        b.sort();
        !a.is_empty() && a == b
    };
    let rows = if keep && same {
        log.push("[소방] AI 가 다듬은 글로 넣음".into());
        for (k, body) in &ai {
            if let Some(it) = m.items.iter().find(|i| &i.id == k)
                && !body.is_empty()
            {
                let (a, b) = (it.row().body, body.join("\n"));
                let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
                if flat(&a) != flat(&b) {
                    log.push(change_line(
                        &format!("소방 · {}", it.label),
                        a.trim(),
                        b.trim(),
                    ));
                }
            }
        }
        fire::rows_with(&m.items, &ai)
    } else {
        fire::rows(&items)
    };
    log.push(format!(
        "[소방] {name} — 상황처리 {}건 {} · 사건 · 사고 {}건 넣음{}",
        m.total(),
        m.summary(),
        rows.len(),
        if m.skipped > 0 {
            format!(" · 자살 · 시건개방 · 임산부 {}건 뺌", m.skipped)
        } else {
            String::new()
        }
    ));
    for w in &m.warn {
        log.push(format!("📢 [소방] {w}"));
    }
    // 고른 것 중 오늘 문서에 없는 것(수정본으로 글이 바뀜) — 말없이 빠지지 않게
    if keep && let Some(a) = p.get("p1_pick").and_then(|v| v.as_array()) {
        let lost = a.len().saturating_sub(items.len());
        if lost > 0 {
            log.push(format!(
                "📢 [소방] 고른 사건 · 사고 {}개 중 {lost}개를 이 문서에서 찾지 못했습니다(소방이 글을 고쳤을 수 있음) — 다시 골라 주세요",
                a.len()
            ));
        }
    }
    if let (Some(d), Some(e)) = (day, m.end)
        && d != e
    {
        log.push(format!(
            "⚠️ [소방] 파일 기준일({})이 보고일({})과 다릅니다",
            e.format("%m.%d"),
            d.format("%m.%d")
        ));
    }
    Some(fire::Page1 { fire: m, rows })
}

pub fn situation(kind: Kind, tm: &str) -> Result<(PathBuf, Vec<String>), String> {
    jaenan_core::temps::take_notes(); // 지난 작업이 남긴 것(같은 일꾼 스레드)
    let mut p = home::prefs();
    let (name, tpl, wicon_key, pre_key) = match kind {
        Kind::Weather => (
            "기상상황보고",
            "template/서버/재난상황과/01_기상상황보고.template",
            "wicon_weather",
            "alert_pre_weather",
        ),
        Kind::Daily => (
            "일일상황보고",
            "template/서버/재난상황과/02_일일상황보고.template",
            "wicon_daily",
            "alert_pre_daily",
        ),
    };
    let mut tm12: String = tm.chars().take(12).collect();
    let mut log = vec![format!(
        "[이 PC] {name} — 자료 받는 곳: {}",
        crate::kma::mode().label()
    )];
    if kind == Kind::Daily {
        // 기온 · 강수량 · 다우지점은 06시 자료(머리는 07시 보고) — 기준 일시가 몇 시든 그날 06:00
        let t6 = jaenan_core::dates::daily_tm(&tm12);
        if t6 != tm12 {
            log.push(format!(
                "[기준 일시] 일일상황보고는 06시 자료 — {}:{} → {} 06:00",
                &tm12[8..10],
                &tm12[10..12],
                &t6[4..8]
            ));
            tm12 = t6;
        }
    }
    let g = gather(
        kind,
        &tm12,
        &p,
        pre_key,
        &mut log,
        &mut crate::kma::JobFetch::default(),
        &mut crate::daily::Live,
        None,
    );
    if matches!(kind, Kind::Weather | Kind::Daily) {
        wx_ai(&g, kind, &mut p, &tm12, &mut log);
    }
    let out_dir = home::out_dir();
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let out = crate::api::unique(
        &out_dir,
        &format!("{name}_{}00.hwpx", &tm12[..10.min(tm12.len())]),
    );
    let made = fill(&g, &p, tpl, wicon_key, &out, &mut log, true);
    log.extend(g.tail.iter().cloned());
    // 쓴 자료의 기준 시각 → [자료 기준] 창(api.rs `meta_of`)
    log.extend(crate::live::basis_rows(&g).iter().map(|b| {
        format!(
            "[기준] {} — {}",
            b["name"].as_str().unwrap_or(""),
            b["at"].as_str().unwrap_or("")
        )
    }));
    notes(&mut log);
    let made = made?;
    log.push(format!(
        "[이 PC] 날씨 아이콘 {} · 지도 {} · 조각 글자 {:?}{}",
        made.icons,
        made.maps,
        made.rich,
        if made.skipped.is_empty() {
            String::new()
        } else {
            format!(" · 못 넣음 {:?}", made.skipped)
        }
    ));
    Ok((out, log))
}

/// 받아 온 보고서 자료 — 기상청 · 스방 · 날씨누리(막히는 일, 한 번만). 채우기([`fill`])는 이것으로 몇 번이고(실시간 미리보기)
pub struct Gathered {
    pub kind: Kind,
    pub tm12: String,
    pub full: jaenan_core::Full,
    pub daw: Vec<(f64, String, String)>,
    /// 다우지점을 뽑을 기상청 강수 표를 못 받았다
    pub daw_lost: bool,
    pub maps: Vec<Option<Vec<u8>>>,
    /// 채운 뒤에 붙일 로그(기상청 몇 초 · 못 받은 것 · 스방 조회)
    pub tail: Vec<String>,
    /// 일일상황보고 강수량 쪽 자료가 어디서 왔나 [(이름, 상태)] — 고르기 창 [기상 자료]의 강수량 줄 아래(스방 강우/강풍 · 평균강수량 · 다우지점)
    pub src: Vec<(String, String)>,
}

/// 그날 06시 기준 예보 — 보고서 서버가 05:20 에 받아 둔 것(`GET /api/daily-wx/{yyyymmdd}`, 서버 wxpack.rs)을 먼저 넣는다.
/// 그 주소들은 기상청을 다시 부르지 않는다. 하루 한 번 받아 이 PC 에 기억(05시 발표가 든 것만). 샘플 재생 중 · 서버가 안 되면 그냥 기상청
fn preload_wx(tm12: &str, f: &mut crate::kma::JobFetch, log: &mut Vec<String>) {
    use base64::Engine;
    static WX: std::sync::Mutex<Option<(String, serde_json::Value)>> = std::sync::Mutex::new(None);
    let day = tm12.get(..8).unwrap_or("").to_string();
    if day.len() != 8 || !tm12.ends_with("0600") || crate::sample::active() || cfg!(test) {
        return;
    }
    let mut g = WX.lock().unwrap_or_else(|e| e.into_inner());
    let mut once = None; // 통보문이 아직 어제 것인 묶음 — 이번에만 쓰고 다음에 다시 묻는다
    if g.as_ref().is_none_or(|(d, _)| *d != day) {
        match tauri::async_runtime::block_on(crate::server::get_json(
            &format!("/api/daily-wx/{day}"),
            20,
        )) {
            Ok(v) if v["urls"].is_object() => {
                if wx_late(&v, &day) {
                    once = Some(v);
                } else {
                    *g = Some((day.clone(), v));
                }
            }
            Ok(v) => {
                log.push(format!(
                    "[예보] 서버에 받아 둔 예보 없음 — {} · 기상청에서 받습니다",
                    v["error"].as_str().unwrap_or("?")
                ));
                return;
            }
            Err(e) => {
                log.push(format!(
                    "[예보] 서버에 받아 둔 예보를 못 가져옴 — {e} · 기상청에서 받습니다"
                ));
                return;
            }
        }
    }
    let Some(v) = once.as_ref().or(g.as_ref().map(|x| &x.1)) else {
        return;
    };
    let mut n = 0;
    for (u, b) in v["urls"].as_object().into_iter().flatten() {
        if let Some(b) = b
            .as_str()
            .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
        {
            f.preload(u.clone(), b);
            n += 1;
        }
    }
    log.push(format!(
        "[예보] 서버가 {}에 받아 둔 예보 {n}개를 씀(단기 {} 발표{})",
        v["at"].as_str().unwrap_or("?"),
        jaenan_core::tm_text(v["issue"].as_str().unwrap_or("")),
        match v["notice"].as_str() {
            Some(_) if wx_late(v, &day) => " · 통보문은 아직 새 발표가 없어 따로 받음".to_string(),
            Some(n) => format!(" · 통보문 {} 발표", jaenan_core::tm_text(n)),
            None => String::new(), // 통보문 발표를 적지 않는 옛 서버
        }
    ));
}

/// 일일상황보고 첫 강수량 줄의 기간 시작 — 줄이 'N일간' 이면 기간 시작(`start`)이 있어도 그 날수대로 센다
/// (예전에는 저장된 시작이 이겨 '5일간' 이름 아래 이틀 합이 들어갔다). 1일 줄은 `start` 그대로
fn first_row_start(rows: Option<&[u32]>, start: Option<String>, tm12: &str) -> Option<String> {
    match rows.and_then(|r| r.first()) {
        Some(&d) if d != 1 => jaenan_core::rain::days_start(tm12, d),
        _ => start,
    }
}

/// 받아 둔 묶음의 통보문이 그날 05시 발표보다 옛것인가(발표를 적지 않는 옛 서버의 묶음은 예전처럼 새것으로 본다)
fn wx_late(v: &serde_json::Value, day: &str) -> bool {
    v["notice"]
        .as_str()
        .is_some_and(|n| n < format!("{day}05").as_str())
}

/// 자료 받기 — 보고서 [만들기]와 실시간 미리보기가 같이 쓴다. 기상 옵션(스방 · 다우지점 · 강수 기간 · 특보)은 모두 `p` 에서.
/// `f` · `bang` 은 받은 것을 기억한다 — 미리보기는 같은 것을 넘겨, 기상 옵션을 바꿔도 이미 받은 주소 · 기간은 다시 묻지 않는다.
/// `maps` 가 있으면 날씨누리 특보 지도를 다시 받지 않는다
#[allow(clippy::too_many_arguments)]
pub fn gather(
    kind: Kind,
    tm12: &str,
    p: &serde_json::Map<String, serde_json::Value>,
    pre_key: &str,
    log: &mut Vec<String>,
    f: &mut crate::kma::JobFetch,
    bang: &mut dyn crate::daily::Source,
    maps: Option<Vec<Option<Vec<u8>>>>,
) -> Gathered {
    let root = home::root();
    let calls0 = f.calls;
    let mut ko = crate::kma::opts_from(p, tm12);
    ko.alerts.pre = p.get(pre_key).and_then(|v| v.as_bool()).unwrap_or(true); // 보고서 옵션 '예비특보 포함' — 기본 켬(사용자 2026-12-14)
    ko.alerts.now = kind == Kind::Daily; // 일일 — 특보는 만드는 때 것(기온 · 강수만 06시, 사용자 2026-12-16)
    // 일일상황보고 강수량 줄(N일간 · 없음) — 첫 줄이 1일이 아니면 그 기간으로(사용자 2026-12-13)
    if kind == Kind::Daily {
        ko.rain_rows = jaenan_core::rain::rows_opt(
            p.get("rain1").and_then(|v| v.as_str()),
            p.get("rain2").and_then(|v| v.as_str()),
        );
        ko.precip_start = first_row_start(ko.rain_rows.as_deref(), ko.precip_start.take(), tm12);
    }
    // 일일상황보고 — 강수량 · [다우지점] 출처(스방 선택). 스방은 기상청보다 먼저 받는다(그래야 강수량을 기상청에 물을지 안다)
    // 단계마다 걸린 시간 — 미리보기 기록(logs/live.log)에서 어디가 오래 걸렸나 본다(사용자 2026-12-16)
    let secs = |t: std::time::Instant| t.elapsed().as_secs_f64();
    let tb = std::time::Instant::now();
    let daily = (kind == Kind::Daily).then(|| daily_plan(p, &ko.precip_start, tm12, log, bang));
    if let Some((o, plan, _)) = &daily {
        ko.rain = plan.rain.clone();
        if let Some(rows) = ko.rain_rows.clone().filter(|r| r.len() > 1) {
            ko.rain_more = crate::daily::more_rain(o, tm12, &rows, bang, log);
        }
        log.push(format!("[시간] 스방 · 원자료 {:.1}초", secs(tb)));
    }
    if kind == Kind::Daily {
        let tp = std::time::Instant::now();
        preload_wx(tm12, f, log);
        log.push(format!("[시간] 서버 예보 {:.1}초", secs(tp)));
    }
    let mut ctx = Ctx {
        tm: tm12.to_string(),
        now: crate::sample::now(),
        kind,
        fetch: f,
    };
    let t0 = std::time::Instant::now();
    let full = jaenan_core::full(&mut ctx, &ko);
    let n_pre = full
        .alert_lines
        .iter()
        .filter(|l| l.first().is_some_and(|r| r.text.contains("예비특보")))
        .count();
    log.push(format!(
        "[특보] 예비특보 포함 {}({pre_key}) · 넣은 예비특보 {n_pre}줄",
        if ko.alerts.pre { "켬" } else { "끔" }
    ));
    let t_full = secs(t0);
    let td = std::time::Instant::now();
    let daw = match &daily {
        Some((
            _,
            crate::daily::Plan {
                daw: crate::daily::Daw::Picks(v),
                ..
            },
            _,
        )) => Some(v.clone()),
        Some((
            o,
            crate::daily::Plan {
                daw: crate::daily::Daw::Kma,
                ..
            },
            _,
        )) => jaenan_reports::daily_daw_kma(&mut ctx, &root, o.per, o.total),
        _ => Some(vec![]),
    };
    let daw_lost = daw.is_none(); // 기상청 강수 표를 못 받음 — 비 온 곳이 없는 것과 다르다
    let daw = daw.unwrap_or_default();
    let t_daw = secs(td);
    let tc = std::time::Instant::now();
    // 기상청 지점 대조 — [다우지점] 에 넣은 스방 지점 중 기상청 지점을 같은 기간 기상청 AWS 값과(다른 곳은 '📢 ' 알림)
    let checked = daily
        .as_ref()
        .and_then(|(_, plan, _)| plan.check.as_ref())
        .map(|c| {
            let kma = jaenan_core::rain::station_sums(&mut ctx, c.st, c.en, &c.stns());
            crate::daily::check_lines(c, &kma)
        });
    drop(ctx);
    let t_data = t0.elapsed().as_secs();
    log.push(format!(
        "[시간] 기상청 보고서 자료 {t_full:.1}초 · 다우지점 {t_daw:.1}초 · 기상청 대조 {:.1}초",
        secs(tc)
    ));
    let maps = match maps {
        Some(m) => m,
        None if kind == Kind::Weather => {
            let (m, line) = nuri_maps();
            log.push(format!("[자료 받는 곳] {line}"));
            m
        }
        None => vec![],
    };
    log.push(format!(
        "[날씨누리] 특보 지도 {}/{}장",
        maps.iter().filter(|m| m.is_some()).count(),
        maps.len()
    ));
    let mut tail = vec![format!(
        "[기상청] 자료 {t_data}초 · 부른 주소 {}개",
        f.calls - calls0
    )];
    for x in f.summary() {
        tail.push(format!("{}{x}", crate::kma::LOST));
    }
    let mut src = vec![];
    if let Some((o, plan, off)) = daily {
        let rain_lost = (1..=18).all(|n| full.v.get(&format!("{n}강")).is_none_or(|x| x == "none"));
        src = src_rows(&o, &plan, off, (!daw_lost).then_some(&daw), rain_lost, tm12);
        tail.extend(plan.log); // 스방 조회 · 못 받아 비운 칸 · 기상청으로 대신한 것('📢 ' 은 팝업)
    }
    if let Some((lines, row)) = checked {
        src.push(("기상청 대조".into(), row)); // [기상 자료] 강수량 줄 아래 — 다른 곳이 있으면 지점 · 두 값
        tail.extend(lines);
    }
    Gathered {
        kind,
        tm12: tm12.to_string(),
        full,
        daw,
        daw_lost,
        maps,
        tail,
        src,
    }
}

/// 받아 둔 자료로 서식 채우기 → `out`. `auto` 면 1 · 2쪽 원자료를 그날 것으로 찾거나 받는다(미리보기도 같다 — 한 번 받으면 받은자료에 있다)
pub fn fill(
    g: &Gathered,
    p: &serde_json::Map<String, serde_json::Value>,
    tpl: &str,
    wicon_key: &str,
    out: &std::path::Path,
    log: &mut Vec<String>,
    auto: bool,
) -> Result<jaenan_reports::Made, String> {
    let root = home::root();
    let kind = g.kind;
    let o = jaenan_reports::WeatherOpts {
        icons: p.get(wicon_key).and_then(|v| v.as_str()).unwrap_or("icon") != "text",
        icon_mm: p.get("wicon_mm").and_then(|v| v.as_f64()).unwrap_or(8.0),
        icon_dir: root.join("template/icons/weather"),
        logo: logo(p),
        maps: g.maps.clone(),
        daw: g.daw.clone(),
        daw_lost: g.daw_lost,
        alert_end: jaenan_reports::AlertEnd::from_opt(
            p.get("alert_end").and_then(|v| v.as_str()),
            p.get("alert_end_below")
                .is_some_and(|v| v.as_bool() == Some(true) || v.as_str() == Some("1")),
        ),
        daw_off: kind == Kind::Daily && p.get("daw_show").and_then(|v| v.as_bool()) == Some(false),
        page2: (kind == Kind::Daily)
            .then(|| page2(p, &g.tm12, log, auto))
            .flatten(),
        page1: (kind == Kind::Daily)
            .then(|| page1(p, &g.tm12, log, auto))
            .flatten(),
        fit: jaenan_reports::fit_from(p),
    };
    let mut nf = crate::kma::JobFetch::default(); // 채우기는 묻지 않는다(ctx 는 기준 일시 · 종류만)
    let ctx = Ctx {
        tm: g.tm12.clone(),
        now: crate::sample::now(),
        kind,
        fetch: &mut nf,
    };
    // 기상 글 다듬기 — 일일 · 기상상황보고 둘 다(jaenan_reports::wx_text)
    let full = if matches!(kind, Kind::Daily | Kind::Weather) {
        let f = jaenan_reports::wx_text(&g.full, kind, p, &g.tm12);
        // 바뀐 기상 글 — 만든 뒤 확인 창 표(원문 → 바뀐 글)
        let ok = |s: &str| !s.trim().is_empty() && s != "none";
        for (k, name) in [("종합", "기상 · 현황"), ("강수량", "기상 · 강수량")] {
            if let (Some(a), Some(b)) = (g.full.v.get(k), f.v.get(k))
                && ok(a)
                && a.trim() != b.trim()
            {
                log.push(change_line(name, a.trim(), b.trim()));
            }
        }
        for (i, (a, b)) in g.full.notice.days.iter().zip(&f.notice.days).enumerate() {
            if ok(a) && ok(b) && a.trim() != b.trim() {
                log.push(change_line(
                    &format!("기상 · {}일째", i + 1),
                    a.trim(),
                    b.trim(),
                ));
            }
        }
        f
    } else {
        g.full.clone()
    };
    jaenan_reports::situation(&ctx, &full, &jaenan_reports::tpl(&root, tpl), out, &o)
}

/// 기상상황보고 — 고르기 창이 없어 만들 때 서버 AI 로 기상 글(기상현황 · 3일 · 예상 강수량)을 한 번 다듬는다(사용자 2026-12-15).
/// 답은 이번 만들기에만(wxw_* — 저장하지 않는다). 못 하면 규칙만(jaenan_reports::wx_text). wxw_pick 이 ai 가 아니면(기본 원문, 사용자 2026-12-16) · 샘플이면 안 부른다
fn wx_ai(
    g: &Gathered,
    kind: Kind,
    p: &mut serde_json::Map<String, serde_json::Value>,
    tm12: &str,
    log: &mut Vec<String>,
) {
    use serde_json::{Value, json};
    // 키 — 기상상황보고 wxw_*, 일일상황보고 wx_*(고르기 창에서 다듬은 글. ▶ 바로 만들기면 창이 없어 여기서, 사용자 2026-12-15)
    let pre = if kind == Kind::Daily { "wx_" } else { "wxw_" };
    let days = if kind == Kind::Daily { 2 } else { 3 };
    if crate::sample::active()
        || cfg!(test)
        || p.get(&format!("{pre}ai")).and_then(Value::as_bool) == Some(false)
        || p.get(&format!("{pre}pick")).and_then(Value::as_str) != Some("ai")
    {
        return;
    }
    let ok = |s: &&String| !s.trim().is_empty() && s.as_str() != "none";
    let mut texts = serde_json::Map::new();
    if let Some(x) = g.full.v.get("종합").filter(ok) {
        texts.insert("now".into(), json!(x));
    }
    for i in 0..days {
        if let Some(x) = g.full.notice.days.get(i).filter(ok) {
            texts.insert(format!("d{}", i + 1), json!(x));
        }
    }
    if let Some(x) = g.full.v.get("강수량").filter(ok) {
        texts.insert("prc".into(), json!(x));
    }
    if texts.is_empty() {
        return;
    }
    // 기상상황보고 창에서 그날 · 같은 원문으로 다듬어 둔(또는 손으로 고친) 글이 있으면 그것 — 다시 부르지 않는다.
    // 원문이 바뀌었으면(새 발표) 다시 다듬는다(사용자 2026-12-15)
    // 칸마다 본다 — 창에서 같은 원문으로 다듬은(손으로 고친) 칸은 그대로 두고, 나머지 칸만 AI 로(고친 글을 덮지 않게)
    let today = p.get(&format!("{pre}day")).and_then(Value::as_str) == tm12.get(..8);
    let mut src = p
        .get(&format!("{pre}src"))
        .and_then(Value::as_object)
        .filter(|_| today)
        .cloned()
        .unwrap_or_default();
    let done = |k: &str, raw: &Value| {
        src.get(k).and_then(Value::as_str) == raw.as_str()
            && p.get(&format!("{pre}{k}"))
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
    };
    let had = texts.len();
    texts.retain(|k, v| !done(k, v));
    if texts.is_empty() {
        log.push("[기상] 창에서 다듬은 기상 글을 씁니다".into());
        return;
    }
    if !today {
        src.clear(); // 다른 날 원문 기록은 버린다
    } else if texts.len() < had {
        log.push(format!(
            "[기상] 창에서 다듬은 {}칸은 그대로, 나머지 {}칸만 AI 로",
            had - texts.len(),
            texts.len()
        ));
    }
    let prompt = p
        .get("wx_prompt")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let body = json!({"kind": "wx", "texts": texts, "prompt": prompt});
    match tauri::async_runtime::block_on(crate::server::post_json(
        "/api/daily-ai",
        &crate::panels::with_model(body),
        90,
    )) {
        Ok(r) if r["texts"].is_object() => {
            for (k, v) in r["texts"].as_object().into_iter().flatten() {
                if let Some(s) = v.as_str().filter(|s| !s.trim().is_empty()) {
                    p.insert(format!("{pre}{k}"), json!(s));
                }
            }
            p.insert(format!("{pre}day"), json!(tm12.get(..8).unwrap_or("")));
            src.extend(texts.clone());
            p.insert(format!("{pre}src"), Value::Object(src)); // 이 원문을 다듬은 것(wx_text 가 견준다)
            log.push(
                "[기상] AI 로 기상 글을 다듬었습니다(부산 · 울산 빼기 · 경남 강수량만)".into(),
            );
        }
        Ok(r) => log.push(format!(
            "⚠️ [기상] AI 다듬기 못 함 — 규칙으로만 다듬었습니다 ({})",
            r["error"].as_str().unwrap_or("답 없음")
        )),
        Err(e) => log.push(format!(
            "⚠️ [기상] AI 다듬기 못 함 — 규칙으로만 다듬었습니다 ({e})"
        )),
    }
}

/// 상황판단회의 기상 글 AI 다듬기 — 기상상황보고와 같은 서버 길(/api/daily-ai kind wx) · 같은 프롬프트(wx_prompt).
/// 못 하면 None(규칙 글 그대로)
fn meeting_wx_ai(
    texts: &std::collections::BTreeMap<String, String>,
) -> Option<std::collections::BTreeMap<String, String>> {
    use serde_json::{Value, json};
    let p = crate::panels::prefs();
    let prompt = p.get("wx_prompt").and_then(Value::as_str).unwrap_or("");
    let body = json!({"kind": "wx", "texts": texts, "prompt": prompt});
    match tauri::async_runtime::block_on(crate::server::post_json(
        "/api/daily-ai",
        &crate::panels::with_model(body),
        90,
    )) {
        Ok(r) if r["texts"].is_object() => {
            jaenan_core::temps::push_note(
                "기상 글을 AI 로 다듬었다(부산 · 울산 빼기 · 경남 강수량만)".into(),
            );
            Some(
                r["texts"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect(),
            )
        }
        Ok(r) => {
            jaenan_core::temps::push_note(format!(
                "기상 글 AI 다듬기 못 함 — 규칙으로만 ({})",
                r["error"].as_str().unwrap_or("답 없음")
            ));
            None
        }
        Err(e) => {
            jaenan_core::temps::push_note(format!("기상 글 AI 다듬기 못 함 — 규칙으로만 ({e})"));
            None
        }
    }
}

/// 카톡보고 옵션 → KakaoArgs — 만들기 · 카톡보고 창 미리보기가 함께 쓴다. `p` 는 설정(창이면 창 값을 얹은 것), `args` 는 이번 값.
/// 기상 글: 기본 원문(kkw_pick 이 ai 일 때만 다듬기, 사용자 2026-12-16), 그날 창에서 다듬은 글(kkw_*)이 같은 원문이면 그것, 아니면 규칙 다음 AI(`ai` · kkw_ai 꺼짐 · 샘플 · 시험이면 규칙만)
pub fn kakao_args(
    p: &serde_json::Map<String, serde_json::Value>,
    args: &serde_json::Value,
    tm12: &str,
    log: &mut Vec<String>,
    ai: bool,
) -> jaenan_reports::kakao::KakaoArgs {
    use serde_json::Value;
    let pb = |k: &str, d: bool| p.get(k).and_then(Value::as_bool).unwrap_or(d);
    let raw_mode = p.get("kkw_pick").and_then(Value::as_str) != Some("ai");
    let mut a = jaenan_reports::kakao::KakaoArgs {
        do_precip: args
            .get("do_precip")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| pb("do_precip", true)),
        precip_start: args
            .get("precip_start")
            .and_then(Value::as_str)
            .filter(|v| !v.trim().is_empty())
            .map(String::from)
            // 창 · ▶ · [05시 대기] 모두 — 그날 판에 적은 시작만(어제 적은 것은 쓰지 않는다)
            .or_else(|| jaenan_ui::opts::day_value(p, "kk_start", "kk_start_day", tm12)),
        show_places: pb("alert_show_places", true),
        pre_no_fc: pb("kakao_pre_no_fc", false),
        tidy: !raw_mode,
        // 종합 · 전망 · 예상 강수 — 규칙 다음 AI(보고서 서버, 상황판단회의와 같은 길)
        polish: (ai && !raw_mode && pb("kkw_ai", true) && !crate::sample::active() && !cfg!(test))
            .then_some(meeting_wx_ai as jaenan_reports::nature::WxPolish),
        ..Default::default()
    };
    // 그날 창에서 다듬은 글 — 원문이 같을 때만 쓴다(kakao::make_ex 가 견준다)
    if !raw_mode
        && p.get("kkw_day").and_then(Value::as_str) == tm12.get(..8)
        && let Some(src) = p.get("kkw_src").and_then(Value::as_object)
    {
        let strs = |it: &mut dyn Iterator<Item = (String, String)>| -> std::collections::BTreeMap<String, String> {
            it.filter(|(_, v)| !v.trim().is_empty()).collect()
        };
        let src = strs(
            &mut src
                .iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))),
        );
        let t = strs(&mut ["now", "d1", "prc"].into_iter().filter_map(|k| {
            p.get(&format!("kkw_{k}"))
                .and_then(Value::as_str)
                .map(|s| (k.to_string(), s.to_string()))
        }));
        if !src.is_empty() && !t.is_empty() {
            a.fixed = Some((src, t));
        }
    }
    // 스방 평균강수량(precip_src avg · both) — 이 PC 가 스방에 닿을 때만. 못 받으면 기상청 AWS 로 대신하고 알린다
    let src = p.get("precip_src").and_then(Value::as_str).unwrap_or("aws");
    if a.do_precip && matches!(src, "avg" | "both") {
        let per = jaenan_core::rain::period(tm12, a.precip_start.as_deref());
        if crate::sample::active() {
            log.push("[샘플] 스방 자료가 없어 기상청 AWS 로 넣습니다".into());
        } else if !crate::bangjae::reachable() {
            log.push("📢 이 PC 는 스방에 닿지 않아 강수량을 기상청 AWS 로 넣었습니다".into());
        } else if let Some((st, en)) = per {
            use crate::daily::Source;
            match crate::daily::Live.avg(st, en) {
                Ok(m) if !m.is_empty() => {
                    log.push(format!("[강수량] 스방 평균강수량 — 시군 {}곳", m.len()));
                    a.avg = Some(m);
                    a.both = src == "both";
                }
                r => log.push(format!(
                    "📢 스방 평균강수량을 받지 못해 기상청 AWS 로 넣었습니다{}",
                    r.err().map(|e| format!("({e})")).unwrap_or_default()
                )),
            }
        }
    }
    a
}

/// 카톡보고 창 미리보기에 쓰는 받기 — 기준 일시가 같으면 받은 것을 다시 쓴다([새로 받기]면 비운다)
static KAKAO_LIVE: std::sync::Mutex<Option<(String, crate::kma::JobFetch)>> =
    std::sync::Mutex::new(None);

/// 카톡보고 창 실시간 미리보기 — 글 · 그림(base64) · 기상 글 원문과 규칙 글. AI 는 부르지 않는다(창이 ✨ 다듬기로 따로)
/// 대처상황 보고 자료 모으기 — 강수량 · 다우 지역은 무조건 스방(평균강수량 · 다우지점 스방 순위 상위 셋). 못 닿으면 기상청 AWS
fn respond_gather(
    args: &serde_json::Value,
    tm12: &str,
    ctx: &mut Ctx,
    env: &jaenan_reports::climate::Env,
    pre: &mut Vec<String>,
) -> jaenan_reports::respond::Data {
    let s = |k: &str| {
        args.get(k)
            .and_then(|v| v.as_str())
            .map(|v| v.chars().filter(|c| c.is_ascii_digit()).collect::<String>())
            .filter(|v| v.len() >= 8)
    };
    let start = s("start")
        .and_then(|v| chrono::NaiveDate::parse_from_str(&v[..8], "%Y%m%d").ok())
        .unwrap_or_else(|| ctx.now.date() - chrono::Duration::days(1))
        .format("%Y%m%d0000")
        .to_string();
    let mut bp = home::prefs();
    for (k, v) in [
        ("precip_src", serde_json::json!("avg")),
        ("daw_src", serde_json::json!("bangjae")),
        ("rain_report_basis", serde_json::json!(false)),
        ("daw_per_sigun", serde_json::json!(1)),
        ("daw_total", serde_json::json!(3)),
    ] {
        bp.insert(k.into(), v);
    }
    let mut blog = vec![];
    let (_, plan, _) = daily_plan(
        &bp,
        &Some(start.clone()),
        tm12,
        &mut blog,
        &mut crate::daily::Live,
    );
    pre.extend(blog);
    let daw = match plan.daw {
        crate::daily::Daw::Picks(v) => v,
        _ => vec![],
    };
    pre.push(format!(
        "[대처상황] 강수량 {} · 다우 지역 {}",
        if matches!(plan.rain, Some(jaenan_core::rain::Given::Avg(_))) {
            "스방 평균강수량"
        } else {
            "기상청 AWS(스방을 못 받음)"
        },
        if daw.is_empty() {
            "기상청 AWS 상위"
        } else {
            "스방 순위"
        }
    ));
    let pics: Vec<String> = ["pic1", "pic2", "pic3"]
        .iter()
        .map(|k| {
            args.get(*k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        })
        .collect();
    let boxes = pic_boxes();
    jaenan_reports::climate::set_boxes(&boxes);
    jaenan_reports::respond::gather(
        ctx,
        env,
        &jaenan_reports::respond::GatherArgs {
            start: Some(start),
            rain: plan.rain,
            daw,
            pics,
            boxes,
        },
    )
}

/// 대처상황 보고 고른 것(실시간 창 · 만들기 인자) — 종류 글 · 특보(표 · 줄 · 넣지 않음) · 고른 특보 · 기타 · 표 줄 · 다우 · 결빙 · 기간 끝
fn respond_show(args: &serde_json::Value, tm12: &str) -> jaenan_reports::respond::Show {
    use jaenan_reports::respond::{AlertMode, Show};
    let str_of = |k: &str| {
        args.get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let on = |k: &str, d: bool| match args.get(k) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(x)) => matches!(x.as_str(), "1" | "true" | "on"),
        Some(serde_json::Value::Number(n)) => n.as_i64() == Some(1),
        _ => d,
    };
    let d0 = Show::default();
    let day = |v: String| {
        let v: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
        chrono::NaiveDate::parse_from_str(v.get(..8)?, "%Y%m%d").ok()
    };
    Show {
        title: Some(str_of("title")).filter(|x| !x.is_empty()),
        kind: Some(str_of("kind"))
            .filter(|x| !x.is_empty())
            .unwrap_or(d0.kind),
        plan: str_of("plan"),
        act: str_of("act"),
        alert: match str_of("alert_mode").as_str() {
            "table" => AlertMode::Table,
            "none" => AlertMode::None,
            _ => AlertMode::Line,
        },
        pick: args.get("alert_pick").and_then(|v| v.as_array()).map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        }),
        others: on("alert_etc", true),
        rows: [
            on("row_now", true),
            on("row_min", true),
            on("row_snow", true),
            on("row_rain", true),
        ],
        daw: on("show_daw", true),
        icing: on("show_icing", true),
        end: day(str_of("end")).or_else(|| day(tm12.to_string())),
    }
}

/// 대처상황 보고 실시간 — 자료는 기준 일시 · 기간 시작 · 기온 출처 · 그림이 같으면 기억해 둔 것으로, 고른 것만 바꿔 채워 쪽 그림(SVG)
static RESPOND_LIVE: std::sync::Mutex<
    Option<(String, jaenan_reports::respond::Data, Vec<String>)>,
> = std::sync::Mutex::new(None);

pub fn respond_live(
    tm: &str,
    over: &serde_json::Value,
    fresh: bool,
) -> Result<serde_json::Value, String> {
    use serde_json::json;
    let tm12: String = tm.chars().take(12).collect();
    let key = format!(
        "{tm12}|{}|{}|{}|{}|{}",
        over["start"].as_str().unwrap_or(""),
        over["temp_src"].as_str().unwrap_or(""),
        over["pic1"].as_str().unwrap_or(""),
        over["pic2"].as_str().unwrap_or(""),
        over["pic3"].as_str().unwrap_or("")
    );
    let env = jaenan_reports::climate::Env {
        root: home::root(),
        logo: logo(&home::prefs()),
    };
    let mut g = RESPOND_LIVE.lock().unwrap_or_else(|e| e.into_inner());
    let regather = fresh || g.as_ref().is_none_or(|x| x.0 != key);
    if regather {
        jaenan_core::temps::take_notes();
        let mut f = crate::kma::JobFetch::default();
        let mut ctx = Ctx {
            tm: tm12.clone(),
            now: crate::sample::now(),
            kind: Kind::Weather,
            fetch: &mut f,
        };
        let mut pre = vec![];
        let _ = jaenan_reports::climate::set_temp_override(None);
        apply_temp_src(
            over["temp_src"]
                .as_str()
                .filter(|v| !v.is_empty())
                .map(String::from),
            &tm12,
            ctx.now,
            &mut pre,
        );
        let d = respond_gather(over, &tm12, &mut ctx, &env, &mut pre);
        let _ = jaenan_reports::climate::set_temp_override(None);
        drop(ctx);
        // 못 받은 자료 — 창 위 '알림 N'(기상 · 일일 창과 같은 줄)
        pre.extend(
            f.summary()
                .iter()
                .map(|x| format!("{}{x}", crate::kma::LOST)),
        );
        notes(&mut pre);
        *g = Some((key, d, pre));
    }
    let (_, d, log) = g.as_ref().expect("바로 위에서 채움");
    let sh = respond_show(over, &tm12);
    let dir = std::env::temp_dir().join("jaenan_live");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join(format!("respond_{}.hwpx", std::process::id()));
    jaenan_reports::respond::fill(&env, d, &sh, &out)?;
    let pages = jaenan_reports::live_pages(&out)?;
    let _ = std::fs::remove_file(&out);
    let alerts: Vec<serde_json::Value> = jaenan_reports::respond::alert_rows(&d.st, d.t)
        .iter()
        .map(|r| {
            json!({"name": r.name, "wrn": r.wrn, "lvl": r.lvl, "pending": r.pending, "regions": r.regions, "sigun": r.sigun,
                   "ef": r.ef.map(|e| e.format("%m.%d. %H:%M").to_string())})
        })
        .collect();
    Ok(json!({
        "pages": pages,
        "alerts": alerts,
        "alert_ok": d.st.is_some(),
        "title": jaenan_reports::respond::title(d, &sh),
        "start": d.start.format("%Y%m%d").to_string(),
        "base": d.t.format("%Y%m%d%H%M").to_string(),
        "basis": d.basis.iter().map(|b| json!({"name": b.name, "at": b.at})).collect::<Vec<_>>(),
        "log": log,
        "fresh": regather,
        "when": chrono::Local::now().format("%H:%M").to_string(),
    }))
}

pub fn kakao_live(
    tm: &str,
    over: &serde_json::Value,
    fresh: bool,
) -> Result<serde_json::Value, String> {
    use base64::Engine;
    use serde_json::json;
    let tm12: String = tm.chars().take(12).collect();
    let mut g = KAKAO_LIVE.lock().unwrap_or_else(|e| e.into_inner());
    if fresh || g.as_ref().map(|x| x.0.as_str()) != Some(tm12.as_str()) {
        *g = Some((tm12.clone(), crate::kma::JobFetch::default()));
    }
    let f = &mut g.as_mut().expect("바로 위에서 채움").1;
    let mut p = home::prefs();
    if let Some(o) = over.as_object() {
        p.extend(o.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    let mut log = vec![];
    jaenan_core::temps::take_notes(); // 지난 작업이 남긴 것(같은 일꾼 스레드)
    let a = kakao_args(&p, over, &tm12, &mut log, false);
    let mut ctx = Ctx {
        tm: tm12.clone(),
        now: crate::sample::now(),
        kind: Kind::Weather,
        fetch: f,
    };
    let m = jaenan_reports::kakao::make_ex(&mut ctx, &home::root(), &a)?;
    drop(ctx);
    // 못 받은 자료 — 창 위 '알림 N'(기상 · 일일 창과 같은 줄)
    log.extend(
        f.summary()
            .iter()
            .map(|x| format!("{}{x}", crate::kma::LOST)),
    );
    notes(&mut log);
    let mut wx = serde_json::Map::new();
    for (k, v) in &m.raw {
        wx.insert(k.clone(), json!(v));
    }
    for (k, v) in &m.rule {
        wx.insert(format!("{k}_rule"), json!(v));
    }
    Ok(json!({
        "text": m.text,
        "png": base64::engine::general_purpose::STANDARD.encode(&m.png),
        "wxtext": wx,
        "used": m.used,
        "basis": m.basis.iter().map(|(n, at)| json!({"name": n, "at": at})).collect::<Vec<_>>(),
        "tmfc": m.tmfc,
        "log": log,
        "when": chrono::Local::now().format("%H:%M").to_string(),
    }))
}

/// 오늘 · 내일 통보문이 같은 글인가 — [`jaenan_reports::same_days`]
pub fn same_days(days: &[String]) -> bool {
    jaenan_reports::same_days(days)
}

/// 일일상황보고 스방 선택 → 출처(`crate::daily::plan`). 실행용 설정(`panels::run_prefs` — 스방에 못 닿으면 기상청 쪽으로 가린 값)을 쓴다.
/// 가려서 못 쓴 선택 · 샘플 재생(녹화에 스방이 없다)은 그렇다고 적는다 — 켜 둔 '강우/강풍 보고서 기준'을 말없이 기상청으로 바꾸지 않게
/// 스방에 닿지 않아(또는 샘플이라) 스방 선택을 기상청 AWS 로 돌렸나
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum BangOff {
    No,
    Sample,
    Unreachable,
}

/// [기상 자료] 강수량 쪽 줄 — 스방 강우/강풍 · 평균강수량 · 다우지점이 어디서 왔나(사용자 2026-12-13 "실제로는 스방 강우/강풍 자료로 만든다")
/// daw = None · rain_lost — 기상청 강수 자료를 못 받았다('0곳' · 출처만 적으면 비가 없던 것으로 읽힌다)
pub fn src_rows(
    o: &crate::daily::Opts,
    plan: &crate::daily::Plan,
    off: BangOff,
    daw: Option<&Vec<(f64, String, String)>>,
    rain_lost: bool,
    tm12: &str,
) -> Vec<(String, String)> {
    use crate::daily::Daw;
    use jaenan_core::rain::Given;
    let now = crate::sample::now();
    let early = off == BangOff::No
        && tm12.get(..8) == Some(now.format("%Y%m%d").to_string().as_str())
        && now.format("%H%M").to_string().as_str() < "0620";
    let bang = match off {
        BangOff::Sample => "샘플 재생 — 기상청 AWS 로 대신".to_string(),
        BangOff::Unreachable => "못 씀(스방에 닿지 않음) — 기상청 AWS 로 대신".to_string(),
        BangOff::No if !o.uses_bangjae() => "옵션에서 끔 — 기상청 AWS".to_string(),
        BangOff::No => {
            let got = matches!(plan.rain, Some(Given::Avg(_))) || matches!(plan.daw, Daw::Picks(_));
            let mut s = if got {
                format!("{} 받음", now.format("%H:%M"))
            } else {
                "못 받음".to_string()
            };
            if early {
                s.push_str(" · 06시 자료는 06:20쯤");
            }
            s
        }
    };
    let avg = match &plan.rain {
        Some(Given::Avg(m)) if o.basis => format!("스방 강우/강풍 보고서 — 시군 {}곳", m.len()),
        Some(Given::Avg(m)) => format!("스방 평균강수량 — 시군 {}곳", m.len()),
        Some(Given::Blank) => "비움 — 스방 못 받음(기상청으로 대신하지 않음)".to_string(),
        None if rain_lost => "기상청 AWS 대표지점 — 못 받음".to_string(),
        None => "기상청 AWS 대표지점".to_string(),
    };
    let (daw, daw_ok) = (daw.map_or(&[][..], |d| d.as_slice()), daw.is_some());
    let daw_s = match &plan.daw {
        Daw::Picks(_) => format!("스방 순위 — {}곳", daw.len()),
        Daw::Kma if !daw_ok => "기상청 AWS — 못 받음".to_string(),
        Daw::Kma => format!(
            "기상청 AWS — {}곳(시군당 {} · 모두 {})",
            daw.len(),
            o.per,
            o.total
        ),
        Daw::Leave => "그대로 둠 — 스방 못 받음".to_string(),
    };
    vec![
        ("스방 강우/강풍".into(), bang),
        ("평균강수량".into(), avg),
        ("다우지점".into(), daw_s),
    ]
}

fn daily_plan(
    p: &serde_json::Map<String, serde_json::Value>,
    start: &Option<String>,
    tm12: &str,
    log: &mut Vec<String>,
    bang: &mut dyn crate::daily::Source,
) -> (crate::daily::Opts, crate::daily::Plan, BangOff) {
    let mut off = BangOff::No;
    let mut o;
    if crate::sample::active() {
        o = crate::daily::Opts::from_prefs(p); // 스방에 닿나 묻지도 않는다
        if o.uses_bangjae() {
            off = BangOff::Sample;
            log.push("[샘플] 녹화에는 스방 자료가 없어 스방 선택(강우/강풍 보고서 기준 · 평균강수량 · 다우지점 스방)은 이번에 쓰지 않는다 — 기상청 AWS".into());
        }
        o = o.kma_only();
    } else {
        let want = crate::daily::Opts::from_prefs(p).uses_bangjae();
        let (rp, masked) = crate::panels::run_prefs_from(p.clone());
        o = crate::daily::Opts::from_prefs(&rp);
        let mut names: Vec<&str> = masked
            .iter()
            .filter_map(|k| match *k {
                "rain_report_basis" => Some("스방 강우/강풍"),
                "precip_src" => Some("스방 평균강수량"),
                "daw_src" => Some("다우지점 스방 데이터"),
                _ => None,
            })
            .collect();
        if want && !o.uses_bangjae() && !names.contains(&"스방 강우/강풍") {
            names.insert(0, "스방 강우/강풍");
        }
        if !names.is_empty() {
            off = BangOff::Unreachable;
            // 로그만 — 스방 강우/강풍이 기본이라(2026-12-13) 행망 밖에서는 늘 기상청 AWS 로 간다(사용자: 안 닿으면 자동 기상청)
            log.push(format!(
                "스방 서버({})에 닿지 않아 이번 일일상황보고는 {}을(를) 쓰지 않고 기상청 AWS 로 넣었습니다. 설정은 그대로입니다 — 행망에서 다시 만들면 스방으로 넣습니다.",
                crate::bangjae::base(),
                names.join(" · ")
            ));
        }
    }
    let plan = crate::daily::plan(&o, tm12, start.as_deref(), bang);
    (o, plan, off)
}

/// 이 PC 에서 만드는 카드(기능 키) — 화면의 엔진 표시 · 카드 설명이 쓴다
pub const LOCAL_JOBS: [&str; 21] = [
    "weather",
    "daily",
    "cold",
    "respond",
    "snow",
    "winter",
    "winter5",
    "outlook",
    "rainfc",
    "emergency",
    "nature",
    "meeting",
    "typhoon",
    "typhoon_meeting",
    "kakao",
    "alertimg",
    "typhoon_brief",
    "combo",
    "gif",
    "rain",
    "forecast",
];

/// 자연재난과 서식(기후재난 · 풍수해 일부)을 이 PC 에서 — 옮긴 것만(jaenan_reports::climate). → (파일, 로그 줄). 옮기지 않은 작업이면 None
pub fn climate(
    job: &str,
    tm: &str,
    args: &serde_json::Value,
) -> Option<Result<(PathBuf, Vec<String>), String>> {
    use jaenan_reports::climate as c;
    let name = match job {
        "cold" => "한파대처상황보고",
        "respond" => "대처상황보고",
        "snow" => "대설대처상황보고",
        "winter" => "기후기상전망보고",
        "winter5" => "상세기상전망보고",
        "outlook" => "풍수해기상전망보고",
        "rainfc" => "기상상황및강우예상보고",
        "report" => "긴급상황보고",
        "nature" => "자연재난과호우",
        "meeting" => "상황판단회의",
        "typhoon" => "태풍예상경로보고",
        "typhoon_meeting" => "태풍상황판단회의",
        _ => return None,
    };
    Some((|| {
        jaenan_core::temps::take_notes();
        let root = home::root();
        let p = home::prefs();
        let tm12: String = tm.chars().take(12).collect();
        let s = |k: &str| {
            args.get(k)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(String::from)
        };
        let dt = |k: &str| {
            s(k).and_then(|v| {
                chrono::NaiveDateTime::parse_from_str(
                    &format!(
                        "{:0<12}",
                        v.chars()
                            .filter(|c| c.is_ascii_digit())
                            .take(12)
                            .collect::<String>()
                    ),
                    "%Y%m%d%H%M",
                )
                .ok()
            })
        };
        let title = s("title");
        let mut f = crate::kma::JobFetch::default();
        let mut ctx = Ctx {
            tm: tm12.clone(),
            now: crate::sample::now(),
            kind: Kind::Weather,
            fetch: &mut f,
        };
        let env = c::Env {
            root: root.clone(),
            logo: logo(&home::prefs()),
        };
        let out_dir = home::out_dir();
        std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
        let out = crate::api::unique(&out_dir, &format!("{name}_{tm12}.hwpx"));
        let t0 = std::time::Instant::now();
        let mut pre = vec![];
        // 현재기온 출처(한파 · 대설 · 기상전망) — 스방 [기온] 화면 먼저(행망), 못 받으면 기상청 AWS 대표지점(climate.현재기온)
        if matches!(job, "cold" | "respond" | "snow" | "winter") {
            apply_temp_src(s("temp_src"), &tm12, ctx.now, &mut pre);
        }
        let pics: Vec<String> = ["pic1", "pic2", "pic3"]
            .iter()
            .map(|k| s(k).unwrap_or_default())
            .collect(); // ⚙ 그림 칸 셋
        let boxes = pic_boxes();
        c::set_boxes(&boxes); // 풍수해 그림 셋 · 3시간 분포도 칸도 같은 범위로
        let ta = c::TitleArgs {
            title: title.clone(),
            pics: pics.clone(),
            boxes: boxes.clone(),
            dist: s("dist").unwrap_or_default(),
        };
        let pv = |k: &str, d: &str| {
            p.get(k)
                .and_then(|v| v.as_str())
                .filter(|v| !v.is_empty())
                .unwrap_or(d)
                .to_string()
        };
        let view = || c::ViewArgs {
            acc_view: pv("nature_acc_view", "127.8,35.9,2"),
            radar_view: pv("nature_radar_view", "2,43,32"),
        };
        let mut basis: Vec<jaenan_reports::Basis> = vec![]; // 쓴 자료의 발표 · 기준 시각(풍수해보고 · 상황판단회의 · 한파 · 대설 · 기상전망)
        let made = match job {
            "cold" => c::cold(
                &mut ctx,
                &env,
                &c::ColdArgs {
                    title,
                    stage: s("stage"),
                    pics,
                    boxes,
                },
                &out,
            )
            .map(|b| basis = b),
            "respond" => {
                let d = respond_gather(args, &tm12, &mut ctx, &env, &mut pre);
                let sh = respond_show(args, &tm12);
                jaenan_reports::respond::fill(&env, &d, &sh, &out).map(|_| basis = d.basis)
            }
            "snow" => c::snow(&mut ctx, &env, &ta, &out).map(|b| basis = b),
            "winter" => c::winter(&mut ctx, &env, &ta, &out).map(|b| basis = b),
            "winter5" => c::winter5(&mut ctx, &env, &ta, &out),
            "outlook" => c::outlook(&mut ctx, &env, &ta, &out),
            "report" => jaenan_reports::emergency::report(&mut ctx, &env, &report_args(args), &out),
            "nature" => {
                use jaenan_reports::nature as n;
                let mut a = n::NatureArgs {
                    start: dt("start"),
                    end: dt("end"),
                    view: view(),
                    ..Default::default()
                };
                if let Some(v) = s("kind") {
                    a.kind = v;
                }
                if let Some(v) = s("tail") {
                    a.tail = v;
                }
                a.title = s("title"); // 옵션 창 머리 칸(미리 채운 제목 — 고칠 수 있다)
                if let Some(v) = s("stage") {
                    a.stage = v;
                }
                if let Some(v) = s("daw_mode") {
                    a.daw_mode = v;
                }
                let w = list(args, "wrn");
                if !w.is_empty() {
                    a.wrn = w;
                }
                if let Some(v) = num(args, "dist_days") {
                    a.dist_days = (v as i64).clamp(1, 3);
                }
                n::nature(&mut ctx, &env, &a, &out).map(|b| basis = b)
            }
            "meeting" => {
                use jaenan_reports::nature as n;
                let items = |k: &str| -> Option<Vec<n::Item>> {
                    let v = args.get(k)?;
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
                                    serde_json::Value::String(t) => (t.clone(), vec![]),
                                    o => (
                                        o.get("text")?.as_str()?.to_string(),
                                        o.get("subs")
                                            .and_then(|s| s.as_array())
                                            .map(|a| {
                                                a.iter()
                                                    .filter_map(|y| y.as_str().map(String::from))
                                                    .filter(|y| !y.trim().is_empty())
                                                    .take(6)
                                                    .collect()
                                            })
                                            .unwrap_or_default(),
                                    ),
                                };
                                (!text.trim().is_empty()).then(|| n::Item {
                                    text: text.trim().to_string(),
                                    subs,
                                })
                            })
                            .collect(),
                    )
                };
                let mut sets = std::collections::HashMap::new();
                for k in ["특보지역현황", "과거사례", "조위현황", "적설현황"] {
                    if let Some(v) = items(k) {
                        sets.insert(k.to_string(), v);
                    }
                }
                let kinds = list(args, "kinds");
                let a = n::MeetingArgs {
                    title,
                    start: dt("start"),
                    end: dt("end"),
                    kinds: if kinds.is_empty() {
                        vec!["호우".into()]
                    } else {
                        kinds
                    },
                    focus: items("중점유의사항").unwrap_or_default(),
                    actions: items("조치계획").unwrap_or_default(),
                    sets,
                    river_url: Some(format!(
                        "{}/api/river",
                        home::server_url().trim_end_matches('/')
                    )),
                    view: view(),
                    place: s("place"),
                    chair: s("chair"),
                    attend: s("attend"),
                    // 강우 현황 자료 — 스방(행망)을 고르면 스방 [강우/강풍] 기간누적, 아니면 기상청 AWS
                    rain_bangjae: (s("rain_src").as_deref() == Some("bangjae"))
                        .then_some(crate::bangjae::sigun_avg as n::BangjaeRain),
                    wind_bangjae: (s("rain_src").as_deref() == Some("bangjae"))
                        .then_some(crate::bangjae::sigun_wind as n::BangjaeRain),
                    // 기상 글 — 규칙만. AI 는 설정 wx_ai_meeting 을 켤 때만(기본 끔, 사용자 2026-12-16). 샘플 · 시험이면 규칙만
                    polish: (crate::panels::prefs()
                        .get("wx_ai_meeting")
                        .and_then(serde_json::Value::as_bool)
                        == Some(true)
                        && !crate::sample::active()
                        && !cfg!(test))
                    .then_some(meeting_wx_ai as n::WxPolish),
                    fit: Some(jaenan_reports::fit_from(&crate::panels::prefs())),
                };
                n::meeting(&mut ctx, &env, &a, &out).map(|b| basis = b)
            }
            "typhoon" | "typhoon_meeting" => {
                let a = jaenan_reports::typhoon::TyphoonArgs {
                    title,
                    typ: num(args, "typ").map(|v| v as u32),
                    any_state: crate::sample::active(),
                }; // 샘플은 지난 태풍(진행 중 판정 없이)
                if job == "typhoon" {
                    jaenan_reports::typhoon::route(&mut ctx, &env, &a, &out)
                } else {
                    jaenan_reports::typhoon::meeting(&mut ctx, &env, &a, &out)
                }
            }
            _ => c::rainfc(
                &mut ctx,
                &env,
                &c::RainFcArgs {
                    title,
                    start: dt("start"),
                    end: dt("end"),
                    view: view(),
                },
                &out,
            ),
        };
        drop(ctx);
        c::set_temp_override(None);
        for (k, p) in c::take_raw() {
            save_ref(&k, &p); // [범위] 창 견본 — 이번에 받은 그림으로
        }
        let mut log = pre;
        notes(&mut log);
        log.push(format!(
            "[이 PC] {name} — 기상청 자료 {}초 · 부른 주소 {}개",
            t0.elapsed().as_secs(),
            f.calls
        ));
        for x in f.summary() {
            log.push(format!("{}{x}", crate::kma::LOST));
        }
        log.extend(
            basis
                .iter()
                .map(|b| format!("[기준] {} — {}", b.name, b.at)),
        );
        made.map_err(|e| with_lost(e, &f.summary()))?;
        Ok((out, log))
    })())
}

/// 만들지 못한 까닭 뒤에 못 받은 기상청 자료를 — '태풍 목록을 받지 못했습니다' 만으로는 무엇이 막혔는지 알 수 없다
fn with_lost(e: String, lost: &[String]) -> String {
    if lost.is_empty() {
        e
    } else {
        format!("{e}\n기상청 못 받음 — {}", lost.join(" · "))
    }
}

/// 기상서버(gisang.day 경남기상지도) 겨울 화면 `/api/cold` — 시군마다 가장 낮은 AWS 지점의 지금 기온({시군: ℃}, 관측 정시).
/// 읽기 열쇠 GN_SERVER_KEY(공용 키 파일). 서버가 가진 최신 정시 하나뿐이라 지난 시각 보고서에는 안 맞는다
fn gisang_temps() -> Result<
    (
        std::collections::HashMap<String, f64>,
        chrono::NaiveDateTime,
    ),
    String,
> {
    let server = crate::panels2::dash_url();
    let key = crate::kma::dash_key(&server);
    if key.is_empty() {
        return Err("GN_SERVER_KEY 가 없다".into());
    }
    let url = format!("{server}/api/cold");
    let j: serde_json::Value = tauri::async_runtime::block_on(async {
        let r = crate::server::client(10)
            .get(&url)
            .header("X-GN-Key", key)
            .header(jaenan_core::source::STRICT.0, jaenan_core::source::STRICT.1)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("HTTP {}", r.status().as_u16()));
        }
        r.json::<serde_json::Value>()
            .await
            .map_err(|e| e.to_string())
    })?;
    let tm = j["tm"]
        .as_str()
        .and_then(|t| {
            chrono::NaiveDateTime::parse_from_str(t.get(..16).unwrap_or(t), "%Y-%m-%d %H:%M").ok()
        })
        .ok_or("관측 시각이 없다")?;
    let m: std::collections::HashMap<String, f64> = j["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| Some((r["sigun"].as_str()?.to_string(), r["ta"].as_f64()?)))
        .collect();
    if m.is_empty() {
        Err("시군 기온이 비어 왔다".into())
    } else {
        Ok((m, tm))
    }
}

/// 그림 종류마다 자를 범위(main_prefs.json `pic_box` — {종류: [x0, y0, x1, y1]}, 0~1)
pub fn pic_boxes() -> jaenan_reports::climate::Boxes {
    let p = home::prefs();
    p.get("pic_box")
        .and_then(|v| v.as_object())
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| {
            let a: Vec<f64> = v.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
            (a.len() == 4).then(|| (k.clone(), [a[0], a[1], a[2], a[3]]))
        })
        .collect()
}

/// [범위] 창 견본 그림 자리 — 설정 옆 logs/pic_ref/<종류>.png
fn ref_path(kind: &str) -> PathBuf {
    home::root()
        .join("logs")
        .join("pic_ref")
        .join(format!("{kind}.png"))
}
fn save_ref(kind: &str, png: &[u8]) {
    let p = ref_path(kind);
    let _ = std::fs::create_dir_all(p.parent().unwrap()).and_then(|_| std::fs::write(&p, png));
}

/// 범위 고르기 창 — 그 종류 견본 그림(보고서가 마지막에 받은 것, 자르기 전) data URL + 지금 범위 + 견본 시각.
/// 견본이 없을 때만(처음) 기상청에서 한 번 받아 둔다
pub fn slot_preview(kind: &str, tm: &str) -> serde_json::Value {
    use base64::Engine;
    let p = ref_path(kind);
    let png = std::fs::read(&p).ok().or_else(|| {
        let tm12: String = tm.chars().filter(|c| c.is_ascii_digit()).take(12).collect();
        let mut f = crate::kma::JobFetch::default();
        let mut ctx = Ctx {
            tm: tm12.clone(),
            now: crate::sample::now(),
            kind: Kind::Weather,
            fetch: &mut f,
        };
        let t = chrono::NaiveDateTime::parse_from_str(&format!("{tm12:0<12}"), "%Y%m%d%H%M")
            .unwrap_or(ctx.now);
        let b = jaenan_reports::climate::slot_png(&mut ctx, t, kind)?;
        save_ref(kind, &b);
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
    serde_json::json!({
        "img": png.map(|p| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(p))),
        "box": pic_boxes().get(kind),
        "at": at,
    })
}

/// 범위 저장(None = 지우기 — 그림 전체)
pub fn set_pic_box(kind: &str, b: Option<[f64; 4]>) -> Result<(), String> {
    let mut m = home::prefs()
        .get("pic_box")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    match b {
        Some(b) => m.insert(kind.into(), serde_json::json!(b)),
        None => m.remove(kind),
    };
    crate::panels::save(serde_json::Map::from_iter([(
        "pic_box".to_string(),
        serde_json::Value::Object(m),
    )]))
    .map(|_| ())
}

/// 옵션 창 미리 채우기 — {title, start, end}(YYYYMMDDHHMM). 꼴은 `jaenan_ui::defaults`(웹 입구와 같은 한 벌), 받는 길만 이 PC 것
pub fn defaults(job: &str, tm: &str, o: &serde_json::Value) -> serde_json::Value {
    let tm12: String = tm.chars().filter(|c| c.is_ascii_digit()).take(12).collect();
    let mut f = crate::kma::JobFetch::default();
    let mut ctx = Ctx {
        tm: tm12,
        now: crate::sample::now(),
        kind: Kind::Weather,
        fetch: &mut f,
    };
    jaenan_ui::defaults(&mut ctx, job, o)
}

fn num(a: &serde_json::Value, k: &str) -> Option<f64> {
    a.get(k).and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
    })
}

/// 긴급보고서 옵션(emergency_prefs.json → prefs_args) → ReportArgs
fn report_args(a: &serde_json::Value) -> jaenan_reports::emergency::ReportArgs {
    let mut r = jaenan_reports::emergency::ReportArgs::default();
    if let Some(c) = a.get("codes").and_then(|v| v.as_array()) {
        let v: Vec<String> = c
            .iter()
            .filter_map(|x| x.as_str().map(String::from))
            .collect();
        if !v.is_empty() {
            r.codes = v;
        }
    }
    if let Some(d) = num(a, "rain_days") {
        r.rain_days = (d as i64).clamp(1, 7);
    }
    if a.get("rain_mode").and_then(|v| v.as_str()) == Some("hours") {
        r.rain_hours = Some(num(a, "rain_hours").unwrap_or(3.0) as u32);
    }
    if a.get("forecast").and_then(|v| v.as_bool()) == Some(false) {
        r.forecast = false;
    }
    for (k, slot) in [
        ("per_sigun", &mut r.per_sigun),
        ("daw_max", &mut r.daw_max),
        ("fc_per", &mut r.fc_per),
        ("fc_max", &mut r.fc_max),
    ] {
        if let Some(v) = num(a, k) {
            *slot = v as usize;
        }
    }
    if let Some(v) = num(a, "interval") {
        r.interval = v as u32;
    }
    if let Some(v) = num(a, "fc_hours") {
        r.fc_hours = v;
    }
    r
}

use jaenan_ui::list; // 'a,b' 글 또는 배열 → 목록(웹 입구와 같은 것)

/// 그림 · 글 작업(4단계 — 카톡보고 · 특보이미지(+3일 기온표) · 태풍 4기관 브리핑)을 이 PC 에서. 옮기지 않은 작업이면 None
#[allow(clippy::type_complexity)]
pub fn pics(
    job: &str,
    tm: &str,
    args: &serde_json::Value,
) -> Option<Result<(Vec<PathBuf>, Vec<String>), String>> {
    let mut f = crate::kma::JobFetch::default();
    let r = pics_in(job, tm, args, &mut f)?;
    Some(r.map_err(|e| with_lost(e, &f.summary()))) // 왜 못 받았는지도(한글 보고서와 같게)
}
#[allow(clippy::type_complexity)]
fn pics_in(
    job: &str,
    tm: &str,
    args: &serde_json::Value,
    f: &mut crate::kma::JobFetch,
) -> Option<Result<(Vec<PathBuf>, Vec<String>), String>> {
    if !matches!(
        job,
        "kakao" | "alert" | "typhoon_brief" | "forecast" | "rain" | "combo" | "gif"
    ) {
        return None;
    }
    Some((|| {
        jaenan_core::temps::take_notes();
        let root = home::root();
        let p = home::prefs();
        let pb = |k: &str, d: bool| p.get(k).and_then(|v| v.as_bool()).unwrap_or(d);
        let pn = |k: &str, d: f64| {
            p.get(k)
                .and_then(|v| {
                    v.as_f64()
                        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                })
                .unwrap_or(d)
        };
        let tm12: String = tm.chars().take(12).collect();
        let mut ctx = Ctx {
            tm: tm12.clone(),
            now: crate::sample::now(),
            kind: Kind::Weather,
            fetch: &mut *f,
        };
        let out_dir = home::out_dir();
        std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
        let save = |name: &str, bytes: &[u8]| -> Result<PathBuf, String> {
            let q = crate::api::unique(&out_dir, name);
            std::fs::write(&q, bytes).map_err(|e| format!("저장 못 함 — {e}"))?;
            Ok(q)
        };
        let mut files = vec![];
        let mut log = vec![];
        let t0 = std::time::Instant::now();
        match job {
            "kakao" => {
                use jaenan_reports::kakao;
                let a = kakao_args(&p, args, &tm12, &mut log, true);
                let m = kakao::make_ex(&mut ctx, &root, &a)?;
                if m.used == "fixed" {
                    log.push("[기상] 창에서 다듬은 기상 글을 씁니다".into());
                }
                log.extend(m.basis.iter().map(|(n, at)| format!("[기준] {n} — {at}")));
                let (txt, png) = (m.text, m.png);
                let stem = format!("카톡보고_{}_{}시", &tm12[..8], &tm12[8..10]);
                files.push(save(&format!("{stem}.txt"), &kakao::file_text(&txt))?);
                files.push(save(&format!("{stem}.png"), &png)?);
            }
            "alert" => {
                use jaenan_reports::{alert_img as ai, temp_table as tt};
                let wrn: Vec<String> = args
                    .get("wrn")
                    .and_then(|v| v.as_str())
                    .map(String::from)
                    .or_else(|| {
                        p.get("alert_image_wrn")
                            .and_then(|v| v.as_str())
                            .map(String::from)
                    })
                    .map(|s| {
                        s.split(',')
                            .map(|x| x.trim().to_string())
                            .filter(|x| !x.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let d = ai::AlertImgArgs::default();
                let a = ai::AlertImgArgs {
                    wrn,
                    valid_only: pb("alert_valid_only", d.valid_only),
                    soon_hours: pn("alert_soon_hours", d.soon_hours as f64) as i64,
                    show_places: pb("alert_show_places", d.show_places),
                    show_pending: pb("alert_show_pending", d.show_pending),
                    compact: pb("alert_compact", d.compact),
                    compact_threshold: pn("alert_compact_threshold", d.compact_threshold as f64)
                        as usize,
                    only_active: pb("alert_only_active", d.only_active),
                    prelim: pb("alert_image_prelim", d.prelim),
                    base: None,
                };
                match ai::make(&mut ctx, &a, &mut log)? {
                    Some(m) => files.push(save(&m.name, &m.png)?),
                    // 특보가 없으면 팝업만 — 곁다리 3일 기온표도 내지 않는다(행망 시험 2026-11-27: 엉뚱한 gn_temp 만 결과로 나왔다)
                    None => {
                        log.push(
                            "📢 현재 발효 중인 특보가 없습니다 — 특보 지도를 만들지 않았습니다"
                                .into(),
                        );
                        return Ok((files, log));
                    }
                }
                if pb("temp_table", true) {
                    match tt::make(
                        &mut ctx,
                        &root,
                        &tt::TempArgs {
                            extra_n: pn("temp_extra_n", 6.0) as usize,
                        },
                    ) {
                        Ok(png) => files.push(save(&format!("gn_temp_{}.png", &tm12[..8]), &png)?),
                        Err(e) => log.push(format!("⚠️ 3일 기온표 못 만듦 — {e}")),
                    }
                }
            }
            // 긴급보고 빠른 단추 — 기준은 '지금'(서버판도 tm 을 받지 않는다)
            "forecast" => {
                let h = num(args, "hours").unwrap_or(3.0) as u32;
                let (n, png) = jaenan_reports::quick::forecast_with(
                    &mut ctx,
                    &root,
                    if h >= 6 { 6 } else { 3 },
                    &home::emergency_prefs(),
                )?;
                files.push(save(&n, &png)?);
            }
            "rain" => {
                for (n, png) in jaenan_reports::quick::rain_with(
                    &mut ctx,
                    &root,
                    &jaenan_reports::quick::RainArgs::from_prefs(&home::emergency_prefs()),
                )? {
                    files.push(save(&n, &png)?);
                }
            }
            "combo" => {
                let a = jaenan_reports::quick::ComboArgs::from_prefs(&home::emergency_prefs()); // 긴급보고서 설정 [강수현황 종합] 탭
                for (n, png) in jaenan_reports::quick::combo(&mut ctx, &root, &a)? {
                    files.push(save(&n, &png)?);
                }
            }
            "gif" => {
                let (n, b) =
                    jaenan_reports::quick::gif_with(&mut ctx, &root, &home::emergency_prefs())?; // 긴급보고서 설정 [움짤] 탭
                files.push(save(&n, &b)?);
            }
            _ => {
                use jaenan_reports::{typhoon, typhoon_brief as tb};
                let typ = num(args, "typ").map(|v| v as u32);
                let t =
                    chrono::NaiveDateTime::parse_from_str(&format!("{tm12:0<12}"), "%Y%m%d%H%M")
                        .map_err(|e| e.to_string())?;
                let n = typhoon::pick(&mut ctx, t, typ, false)?.typ; // 같은 주소는 한 번만 받는다(JobFetch 기억)
                let html = tb::make(
                    &mut ctx,
                    &root,
                    &typhoon::TyphoonArgs {
                        title: None,
                        typ: Some(n),
                        any_state: false,
                    },
                )?;
                files.push(save(&tb::file_name(n, t), html.as_bytes())?);
            }
        }
        drop(ctx);
        notes(&mut log);
        log.insert(
            0,
            format!(
                "[이 PC] {job} — 기상청 자료 {}초 · 부른 주소 {}개",
                t0.elapsed().as_secs(),
                f.calls
            ),
        );
        for x in f.summary() {
            log.push(format!("{}{x}", crate::kma::LOST));
        }
        if files.is_empty() && job != "alert" {
            return Err("만든 파일이 없습니다".into());
        }
        Ok((files, log))
    })())
}

/// [샘플 보기] · [샘플 받기] — 태풍 4기관 브리핑 샘플(가상 자료) HTML
pub fn brief_sample(save: bool) -> Result<PathBuf, String> {
    let html = jaenan_reports::typhoon_brief::brief_sample(&home::root())?;
    let dir = if save {
        home::out_dir()
    } else {
        std::env::temp_dir()
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let q = if save {
        crate::api::unique(&dir, "태풍4기관브리핑_샘플.html")
    } else {
        dir.join("태풍4기관브리핑_샘플.html")
    };
    std::fs::write(&q, html).map_err(|e| e.to_string())?;
    Ok(q)
}

#[cfg(test)]
mod live {
    //! 실제 기상청 · 기상 서버로 이 PC 보고서를 만든다 — 평소엔 꺼 둔다(네트워크 · 키 필요).
    //!   cargo test -p jaenan-app live -- --ignored --nocapture
    //! 만든 파일은 output/ 에 남는다(한글로 열어 보기).
    fn now() -> String {
        std::env::var("LIVE_TM")
            .unwrap_or_else(|_| chrono::Local::now().format("%Y%m%d%H00").to_string()) // 지난 사례 — LIVE_TM=202607182000
    }
    fn run(job: &str) {
        let a: serde_json::Value = std::env::var("LIVE_ARGS")
            .ok()
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_else(|| serde_json::json!({})); // 옵션 시험 — LIVE_ARGS='{"pic1":"radar"}'
        let sit = |k| Some(super::situation(k, &now()));
        let r = match job {
            "weather" => sit(jaenan_core::Kind::Weather),
            "daily" => sit(jaenan_core::Kind::Daily),
            _ => super::climate(job, &now(), &a).or_else(|| {
                super::pics(job, &now(), &a)
                    .map(|r| r.map(|(f, l)| (f.into_iter().next().unwrap_or_default(), l)))
            }),
        };
        match r {
            Some(Ok((f, log))) => println!("✔ {job}: {}\n   {}", f.display(), log.join("\n   ")),
            Some(Err(e)) => println!("✘ {job}: {e}"),
            None => println!("- {job}: 이 PC 길 없음"),
        }
    }
    #[test]
    #[ignore]
    fn live_reports() {
        let only = std::env::var("LIVE").unwrap_or_default();
        jaenan_core::rtable::set_prefs_dir(crate::home::root()); // 앱처럼 — 매분 창 · 지연 기록
        for j in [
            "weather", "daily", "cold", "snow", "winter", "winter5", "outlook", "rainfc", "report",
            "nature", "meeting", "typhoon", "kakao", "alert", "forecast", "rain", "combo", "gif",
        ] {
            if !only.is_empty() && !only.split(',').any(|x| x == j) {
                continue;
            }
            run(j);
        }
    }
}

#[cfg(test)]
mod samples {
    //! 실제 사례 샘플(samples/index.json)을 하나씩 재생해 만든다 — 인터넷 없이. 만든 파일은 output/ 에.
    //!   cargo test -p jaenan-app samples -- --nocapture
    #[test]
    fn all_samples_build() {
        let idx: Vec<serde_json::Value> = serde_json::from_slice(
            &std::fs::read(crate::sample::dir().join("index.json")).unwrap(),
        )
        .unwrap();
        let mut bad = vec![];
        for x in &idx {
            let (key, file) = (x["job"].as_str().unwrap(), x["file"].as_str().unwrap());
            let job = if key == "emergency" { "report" } else { key };
            let a = x["args"].clone();
            let (r, missed) = crate::sample::run(file, |tm| match job {
                "weather" => Some(super::situation(jaenan_core::Kind::Weather, tm)),
                "daily" => Some(super::situation(jaenan_core::Kind::Daily, tm)),
                _ => super::pics(job, tm, &a)
                    .map(|r| r.map(|(f, l)| (f.into_iter().next().unwrap_or_default(), l)))
                    .or_else(|| super::climate(job, tm, &a)),
            })
            .unwrap();
            match r {
                Some(Ok((f, _))) => println!(
                    "✔ {key} ({file}) → {} · 녹화에 없던 자료 {missed} · {}",
                    f.display(),
                    jaenan_reports::check::line(&jaenan_reports::check::leftovers_in(
                        &crate::home::root(),
                        job,
                        &[&f]
                    ))
                    .unwrap_or_else(|| "확인할 칸 없음".into())
                ),
                Some(Err(e)) => {
                    println!("✘ {key} ({file}): {e} · 녹화에 없던 자료 {missed}");
                    bad.push(key.to_string());
                }
                None => {
                    println!("- {key}: 이 PC 길 없음");
                    bad.push(key.to_string());
                }
            }
        }
        assert!(bad.is_empty(), "샘플로 못 만든 보고서: {bad:?}");
    }
}

#[cfg(test)]
mod saved_day_tests {
    //! 날짜가 박힌 저장값(강수 시작 · 훈련 시군)이 다음 날 보고에 쓰이지 않는다(2026-12-27)
    use serde_json::{Map, Value, json};
    fn m(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn 고른_날수만큼_더한다() {
        let f = |rows: Option<&[u32]>, s: Option<&str>| {
            super::first_row_start(rows, s.map(String::from), "202612270600")
        };
        let saved = Some("2026-12-26 00");
        assert_eq!(f(Some(&[5]), saved).as_deref(), Some("2026122200"));
        assert_eq!(
            f(Some(&[1, 5]), saved).as_deref(),
            saved,
            "1일 줄은 정한 시작 그대로"
        );
        assert_eq!(f(None, saved).as_deref(), saved);
        assert_eq!(f(Some(&[]), None), None);
    }

    #[test]
    fn 카톡_강수_시작은_그날_것만() {
        let p = m(
            json!({"precip_start": "2026-12-20 00", "kk_start": "2026-12-25 00", "kk_start_day": "20261226"}),
        );
        let start = |args: Value, tm: &str| {
            super::kakao_args(&p, &args, tm, &mut vec![], false).precip_start
        };
        assert_eq!(
            start(json!({}), "202612261700").as_deref(),
            Some("2026-12-25 00")
        );
        assert_eq!(
            start(json!({}), "202612270500"),
            None,
            "[05시 대기] · ▶ 도 같은 길"
        );
        assert_eq!(
            start(json!({"precip_start": "2026122600"}), "202612270500").as_deref(),
            Some("2026122600"),
            "이번에 준 값은 그대로"
        );
    }

    #[test]
    fn 행안부가_없으면_받지_못함으로_훈련_시군은_그날만() {
        let p = m(
            json!({"p2_ndms_kind": "대설", "p2_ndms_sigun": "창원, 진주", "p2_ndms_day": "20261226"}),
        );
        let pg = |tm: &str| super::page2(&p, tm, &mut vec![], false).unwrap();
        let a = pg("202612260600");
        assert!(a.missing && a.ndms_sigun == "창원, 진주");
        let b = pg("202612270600");
        assert!(b.missing && b.ndms_sigun.is_empty() && b.ndms_kind == "대설");
    }
}

#[cfg(test)]
mod live_warn_tests {
    /// 카톡보고 창 — 못 받은 자료가 답의 log 에 실린다('알림 N'). 바깥을 부르지 않는다: 이미 계속 실패한 것으로 해 두면
    /// 묻지 않고 건너뛴다(kma.rs BREAK)
    #[test]
    fn 카톡_창에_못_받은_자료를_알린다() {
        let tm = "202612270900";
        let mut f = crate::kma::JobFetch::default();
        f.stop_all();
        *super::KAKAO_LIVE.lock().unwrap() = Some((tm.into(), f));
        let r = super::kakao_live(tm, &serde_json::json!({"precip_src": "aws"}), false);
        let calls = super::KAKAO_LIVE.lock().unwrap().take().unwrap().1.calls;
        assert_eq!(calls, 0, "바깥을 불렀다");
        let r = r.unwrap();
        let log: Vec<&str> = r["log"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|x| x.as_str())
            .collect();
        assert!(
            log.iter()
                .any(|l| crate::kma::warn_of(l).is_some_and(|w| w["label"] == "기상특보")),
            "{log:?}"
        );
    }
}

#[cfg(test)]
mod same_day_tests {
    #[test]
    fn 이틀_묶음이면_내일_칸은_비운다() {
        let s = |a: &str, b: &str| super::same_days(&[a.to_string(), b.to_string()]);
        assert!(s("대체로 흐림. 내일 아침 비", "대체로 흐림. 내일 아침 비 "));
        assert!(!s("맑음", "흐림"));
        assert!(!s("none", "none"));
        assert!(!s("", ""));
    }

    /// [자료 기준] — 기상청 강수를 못 받았으면 '0곳' · 출처만 적지 않는다. 비가 없던 날은 0곳 그대로
    #[test]
    fn 못_받은_강수는_자료_기준에도_못_받음() {
        let o = crate::daily::Opts::from_prefs(&Default::default());
        let plan = crate::daily::Plan {
            rain: None,
            daw: crate::daily::Daw::Kma,
            log: vec![],
            check: None,
        };
        let rows = |daw: Option<&Vec<(f64, String, String)>>, lost: bool| {
            let r = super::src_rows(&o, &plan, super::BangOff::No, daw, lost, "202612270600");
            (r[1].1.clone(), r[2].1.clone())
        };
        let (avg, daw) = rows(None, true);
        assert!(
            avg.ends_with("못 받음") && daw.ends_with("못 받음"),
            "{avg} · {daw}"
        );
        let (avg, daw) = rows(Some(&vec![]), false);
        assert_eq!(avg, "기상청 AWS 대표지점");
        assert!(daw.contains("0곳"), "{daw}");
    }

    /// 만들지 못하면 못 받은 자료를 까닭 뒤에 — 다 받았는데 실패한 것은 그 글 그대로
    #[test]
    fn 실패_글_뒤에_못_받은_자료() {
        let e = || "태풍 목록을 기상청에서 받지 못했습니다".to_string();
        assert_eq!(super::with_lost(e(), &[]), e());
        assert_eq!(
            super::with_lost(e(), &["태풍 목록 3/3(HTTP 504)".into()]),
            "태풍 목록을 기상청에서 받지 못했습니다\n기상청 못 받음 — 태풍 목록 3/3(HTTP 504)"
        );
    }

    /// 서버 묶음의 통보문이 어제 것이면 그날 것으로 기억하지 않는다 — 발표를 적지 않는 옛 서버는 예전처럼
    #[test]
    fn 늦은_통보문_묶음을_가린다() {
        let late = |v: serde_json::Value| super::wx_late(&v, "20261216");
        assert!(late(serde_json::json!({"notice": "202612151700"})));
        assert!(late(serde_json::json!({"notice": ""})));
        assert!(!late(serde_json::json!({"notice": "202612160500"})));
        assert!(!late(serde_json::json!({"issue": "202612160500"})));
    }
}

/// 현재기온 출처(한파 · 대설 · 기상전망 · 대처상황) — 스방 [기온] 화면 먼저(행망), 못 받으면 기상청 AWS 대표지점(climate.현재기온).
/// 고른 값을 이 스레드의 바꿔 넣을 값(`set_temp_override`)으로
fn apply_temp_src(
    src: Option<String>,
    tm12: &str,
    now: chrono::NaiveDateTime,
    pre: &mut Vec<String>,
) {
    use jaenan_reports::climate as c;
    // 고르지 않았으면(카드 ▶) 행망이면 스방, 밖이면 기상서버
    let src = if crate::sample::active() {
        "kma".into()
    } else {
        src.clone().unwrap_or_else(|| {
            if crate::bangjae::reachable() {
                "bangjae".into()
            } else {
                "gisang".into()
            }
        })
    }; // 샘플은 녹화(기상청)만
    if src == "gisang" {
        match gisang_temps() {
            Ok((m, used)) => {
                if c::set_temp_override(Some((m, used.format("%Y%m%d%H%M").to_string()))) {
                    pre.push(format!(
                        "[자연재난과] 현재기온 — 기상서버(gisang.day) 시군 최저 지점({}시)",
                        used.format("%m.%d. %H")
                    ));
                } else {
                    pre.push("[자연재난과] 현재기온 — 기상서버 기온에 빠진 시군이 있어 기상청 AWS 대표지점으로".into());
                }
            }
            Err(e) => pre.push(format!(
                "[자연재난과] 현재기온 — 기상서버를 못 받아 기상청 AWS 대표지점으로({e})"
            )),
        }
    } else if src != "kma" {
        let at = chrono::NaiveDateTime::parse_from_str(&format!("{tm12:0<12}"), "%Y%m%d%H%M")
            .unwrap_or(now)
            .min(now);
        match crate::bangjae::current_temps(at) {
            Ok((m, used)) => {
                if c::set_temp_override(Some((m, used.format("%Y%m%d%H%M").to_string()))) {
                    pre.push(format!(
                        "[자연재난과] 현재기온 — 스방 기온 화면({}시)",
                        used.format("%m.%d. %H")
                    ));
                } else {
                    pre.push("[자연재난과] 현재기온 — 스방 기온에 빠진 시군이 있어 기상청 AWS 대표지점으로".into());
                }
            }
            Err(e) => pre.push(format!(
                "[자연재난과] 현재기온 — 스방을 못 받아 기상청 AWS 대표지점으로({e})"
            )),
        }
    } else {
        pre.push("[자연재난과] 현재기온 — 기상청 AWS 대표지점(옵션)".into());
    }
}

/// 「바뀜 [자리] {from, to}」 줄 — 만든 뒤 확인 창이 원문 → 바뀐 글 표로 보인다(api.rs `change_of`, 사용자 2026-12-16)
pub fn change_line(at: &str, from: &str, to: &str) -> String {
    format!(
        "바뀜 [{at}] {}",
        serde_json::json!({"from": from, "to": to})
    )
}
