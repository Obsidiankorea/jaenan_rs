//! 3단계 기준 시험 — 서버판 작업 녹화(fixtures/jobs/<작업>_<시각>.json.gz, tools/record_job.py)를 재생해 Rust 가 같은 보고서를 만들고,
//! 파이썬이 그 녹화 때 만든 파일의 snapshot(golden/jobs/<같은 이름>.json — 누름틀 값 · 표 글자 · 그림 수/크기)과 견준다.
//!
//!   cargo test -p jaenan-reports --test golden_jobs -- --nocapture

use base64::Engine;
use jaenan_core::{Ctx, Fetch, Kind};
use jaenan_hwp::Doc;
use jaenan_reports::climate;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;

/// 녹화에서 주소에 `drop` 이 든 것을 뺀 재생 — 그 자료만 못 받은 날
fn without(name: &str, drop: &[&str]) -> (Value, Replay) {
    let rec = load(name);
    let http = rec["http"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(k, _)| !drop.iter().any(|d| k.contains(d)))
        .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
        .collect();
    let missed = vec![];
    (rec, Replay { http, missed })
}

/// 자료 하나를 못 받은 날의 문서 — (누름틀 값 {이름: 글}, 문서 글 모두, 알림)
fn lost(
    name: &str,
    drop: &[&str],
    make: impl FnOnce(&mut Ctx, &climate::Env, &std::path::Path) -> Result<(), String>,
) -> (HashMap<String, String>, String, String) {
    let (rec, f) = without(name, drop);
    replayed(name, &rec, f, make)
}

/// 재생 하나로 만든 문서 — [`lost`] 와 같은 것을 돌려준다(받은 자료를 고쳐 넣은 날에도 쓴다)
fn replayed(
    name: &str,
    rec: &Value,
    mut f: Replay,
    make: impl FnOnce(&mut Ctx, &climate::Env, &std::path::Path) -> Result<(), String>,
) -> (HashMap<String, String>, String, String) {
    jaenan_core::temps::take_notes();
    let mut ctx = Ctx {
        tm: rec["tm"].as_str().unwrap().into(),
        now: chrono::NaiveDateTime::parse_from_str(
            rec["now"].as_str().unwrap(),
            "%Y-%m-%dT%H:%M:%S",
        )
        .unwrap(),
        kind: Kind::Weather,
        fetch: &mut f,
    };
    let env = climate::Env {
        root: root(),
        logo: None,
    };
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0); // 시험이 함께 돌아도 파일이 겹치지 않게
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let out = root().join(format!("target/jobs/{name}_lost{n}.rs.hwp"));
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    make(&mut ctx, &env, &out).unwrap();
    let doc = Doc::open_path(&out).unwrap();
    let snap = doc.snapshot();
    let fields = snap["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v[0].as_str().unwrap_or("").to_string(),
                v[1].as_str().unwrap_or("").to_string(),
            )
        })
        .collect();
    let all = format!("{}\n{}", snap["tables"], doc.all_lines().join("\n"));
    (fields, all, jaenan_core::temps::take_notes().join("\n"))
}
const NOTICE: &str = "VilageFcstMsgService";
const NO_NOTICE: &str = "통보문을 받지 못함 — 직접 확인";

struct Replay {
    http: HashMap<String, Vec<Value>>,
    missed: Vec<String>,
}
impl Fetch for Replay {
    fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
        let Some(q) = self.http.get_mut(url) else {
            self.missed.push(url.to_string());
            return Err("녹화에 없는 주소".into());
        };
        let x = if q.len() > 1 {
            q.remove(0)
        } else {
            q[0].clone()
        };
        if x["status"].as_i64() != Some(200) {
            return Err(format!("HTTP {}", x["status"]));
        }
        base64::engine::general_purpose::STANDARD
            .decode(x["body"].as_str().unwrap_or(""))
            .map_err(|e| e.to_string())
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn load(name: &str) -> Value {
    let mut s = String::new();
    flate2::read::GzDecoder::new(
        std::fs::File::open(root().join(format!("fixtures/jobs/{name}.json.gz"))).unwrap(),
    )
    .read_to_string(&mut s)
    .unwrap();
    let mut rec: Value = serde_json::from_str(&s).unwrap();
    // 녹화할 때는 24시간 칸도 '오늘 0시부터'(sd=day)로 물었다(2026-12-28 에 고침) — 눈이 없던 날이라 24시간 답도 같은 것으로 둔다
    let http = rec["http"].as_object_mut().unwrap();
    let day: Vec<(String, Value)> = http
        .iter()
        .filter(|(k, _)| k.contains("kma_snow1.php?sd=day&"))
        .map(|(k, v)| (k.replace("sd=day&", "sd=24h&"), v.clone()))
        .collect();
    http.extend(day);
    rec
}

/// 녹화 하나로 만들고 견준다 — make(ctx, env, out)
fn check(
    name: &str,
    make: impl FnOnce(&mut Ctx, &climate::Env, &std::path::Path) -> Result<(), String>,
) {
    check_except(name, &[], &[], make)
}

/// Rust 판에만 있는 칸 · 표(첫 칸 글자)는 빼고 견준다 — 파이썬 서버판에 아직 없는 것(상황판단회의 2026-11-28 조위 · 산사태 · 회의 개최/결정)
fn check_except(
    name: &str,
    rust_only: &[&str],
    rust_only_tables: &[&str],
    make: impl FnOnce(&mut Ctx, &climate::Env, &std::path::Path) -> Result<(), String>,
) {
    run(name, rust_only, rust_only_tables, true, false, make);
}

/// 만들어 견준다 — exact_pics 가 false 면 그림 크기는 견주지 않고(부르는 쪽이 따로 본다). 만든 문서의 snapshot 을 돌려준다.
/// late_rain = 17시 정시 직후 녹화라 시군 강우량이 아직 없는 것 — 파이썬 판은 '-' · 빈칸으로 두었고 Rust 는 못 받았다고 적는다
/// (사용자 2026-12-27). 그 글만 옛 글로 되돌려 견주고, 실제 글은 부르는 쪽이 본다
fn run(
    name: &str,
    rust_only: &[&str],
    rust_only_tables: &[&str],
    exact_pics: bool,
    late_rain: bool,
    make: impl FnOnce(&mut Ctx, &climate::Env, &std::path::Path) -> Result<(), String>,
) -> Value {
    let rec = load(name);
    let mut f = Replay {
        http: rec["http"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
            .collect(),
        missed: vec![],
    };
    let now =
        chrono::NaiveDateTime::parse_from_str(rec["now"].as_str().unwrap(), "%Y-%m-%dT%H:%M:%S")
            .unwrap();
    let mut ctx = Ctx {
        tm: rec["tm"].as_str().unwrap().into(),
        now,
        kind: Kind::Weather,
        fetch: &mut f,
    };
    let env = climate::Env {
        root: root(),
        logo: Some(root().join("template/logos/도민과 함께 경남 대도약.png")),
    };
    let out = root().join(format!("target/jobs/{name}.rs.hwp"));
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    make(&mut ctx, &env, &out).unwrap();
    println!("== {name}: 녹화에 없는 주소 {:?}", f.missed);
    let made = Doc::open_path(&out).unwrap().snapshot();
    let got: Value = if late_rain {
        let t = made.to_string();
        let blank = if name.starts_with("meeting") {
            "-"
        } else {
            " "
        }; // 회의 표는 빈칸이 아니라 '-' 였다
        let t = t.replace(climate::LOST_RAIN, "-").replace("미확인", blank);
        serde_json::from_str(&t).unwrap()
    } else {
        made.clone()
    };
    let want: Value = serde_json::from_slice(
        &std::fs::read(root().join(format!("golden/jobs/{name}.json"))).unwrap(),
    )
    .unwrap();
    let keep = |v: &Value| !rust_only.contains(&v[0].as_str().unwrap_or(""));
    let gf: Vec<Value> = got["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| keep(v))
        .cloned()
        .collect();
    let wf: Vec<Value> = want["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| keep(v))
        .cloned()
        .collect();
    let (gf, wf) = (&gf, &wf);
    let mut bad = 0;
    for (i, w) in wf.iter().enumerate() {
        let g = gf.get(i).cloned().unwrap_or(Value::Null);
        if &g != w {
            bad += 1;
            println!("  ✗ 칸 {i}: 파이썬 {w} · Rust {g}");
        }
    }
    if gf.len() != wf.len() {
        bad += 1;
        println!("  ✗ 칸 수: 파이썬 {} · Rust {}", wf.len(), gf.len());
    }
    let head = |t: &Value| t[0][0].as_str().unwrap_or("").to_string();
    let gt: Vec<Value> = got["tables"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| !rust_only_tables.contains(&head(t).as_str()))
        .cloned()
        .collect();
    let (gt, wt) = (&gt, want["tables"].as_array().unwrap());
    for (i, w) in wt.iter().enumerate() {
        if gt.get(i) != Some(w) {
            bad += 1;
            println!(
                "  ✗ 표 {i}: 파이썬 {w}\n         Rust {}",
                gt.get(i).cloned().unwrap_or(Value::Null)
            );
        }
    }
    if exact_pics && got["pictures"] != want["pictures"] {
        bad += 1;
        println!(
            "  ✗ 그림: 파이썬 {} · Rust {}",
            want["pictures"], got["pictures"]
        );
    }
    println!(
        "  칸 {} · 표 {} · 그림 {} — 다른 곳 {bad}",
        wf.len(),
        wt.len(),
        want["pictures"].as_array().unwrap().len()
    );
    assert_eq!(bad, 0, "{name}: 파이썬 서버판과 다른 곳이 있다(위 ✗)");
    made
}
/// 만든 문서의 누름틀 값
fn field(snap: &Value, name: &str) -> String {
    let f = snap["fields"].as_array().unwrap();
    let v = f.iter().find(|v| v[0] == name).expect(name);
    v[1].as_str().unwrap_or("").to_string()
}

#[test]
fn cold() {
    let mut basis = vec![];
    check("cold_202611261700", |ctx, env, out| {
        basis = climate::cold(ctx, env, &climate::ColdArgs::default(), out)?;
        Ok(())
    });
    // 응답 basis — climate.한파 `_기준` 차례
    let names: Vec<&str> = basis.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(
        names,
        ["현재기온(기상청 AWS)", "단기예보 기온", "디지털중기예보"],
        "{basis:?}"
    );
    assert!(basis[0].at.ends_with("시 정시"), "{basis:?}");
    assert!(
        basis[2].at.ends_with("시 발표"),
        "나흘째부터 기온의 중기 발표: {basis:?}"
    );
}

/// 대처상황 보고 — 한파 녹화로 만들어 칸을 본다(견본 없음, 새 보고서 2026-12-16). 강수량은 스방 평균(가짜 값).
/// 자료는 한 번 모으고 고른 것(특보 표 · 줄 · 넣지 않음, 표 줄, 다우 · 결빙)만 바꿔 채운다
#[test]
fn respond() {
    use jaenan_reports::respond::{self, AlertMode, Show};
    let rec = load("cold_202611261700");
    let mut f = Replay {
        http: rec["http"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
            .collect(),
        missed: vec![],
    };
    let now =
        chrono::NaiveDateTime::parse_from_str(rec["now"].as_str().unwrap(), "%Y-%m-%dT%H:%M:%S")
            .unwrap();
    let mut ctx = Ctx {
        tm: rec["tm"].as_str().unwrap().into(),
        now,
        kind: Kind::Weather,
        fetch: &mut f,
    };
    let env = climate::Env {
        root: root(),
        logo: None,
    };
    let avg: std::collections::HashMap<String, f64> =
        [("창원시".to_string(), 2.3), ("산청군".to_string(), 5.2)].into();
    let d = respond::gather(
        &mut ctx,
        &env,
        &respond::GatherArgs {
            rain: Some(jaenan_core::rain::Given::Avg(avg)),
            daw: vec![
                (9.0, "산청군".into(), "삼장".into()),
                (6.0, "남해군".into(), "서상".into()),
            ],
            ..Default::default()
        },
    );
    assert!(
        d.st.as_ref().is_some_and(|x| x.is_empty()),
        "한파 녹화 — 발효 중 특보 없음"
    );
    let snow: Vec<_> = f
        .missed
        .iter()
        .filter(|u| u.contains("kma_snow1"))
        .collect();
    assert!(
        !snow.is_empty() && snow.iter().all(|u| u.contains("sd=24h&")),
        "적설량 칸은 24시간 신적설: {snow:?}"
    );
    let no_alert = d.clone();
    // 특보는 가짜로 둘 — 한파주의보(발효 중) · 건조주의보(내일 발효 예정)
    let mut d = d;
    d.st = Some(vec![
        (
            ("한파".into(), "주의보".into()),
            (
                Some(d.t - chrono::Duration::hours(5)),
                vec!["창원".into(), "진주".into()],
            ),
        ),
        (
            ("건조".into(), "주의보".into()),
            (Some(d.t + chrono::Duration::hours(14)), vec!["통영".into()]),
        ),
    ]);
    let alerts = respond::alert_rows(&d.st, d.t);
    assert_eq!(alerts.len(), 2);
    assert!(alerts[1].pending, "내일 것은 발효 예정");
    std::fs::create_dir_all(root().join("target/jobs")).unwrap();
    let make_of = |d: &respond::Data, name: &str, s: &Show| {
        let out = root().join(format!("target/jobs/respond_{name}.rs.hwpx"));
        respond::fill(&env, d, s, &out).unwrap();
        let doc = Doc::open_path(&out).unwrap();
        format!("{}\n{}", doc.snapshot(), doc.all_lines().join("\n"))
    };
    let make = |name: &str, s: &Show| make_of(&d, name, s);
    let quiet = make_of(&no_alert, "quiet", &Show::default());
    assert!(quiet.contains("(특보현황) 발효 중인 특보 없음"), "{quiet}");
    // 이 녹화에는 통보문이 없다 — 빈칸이 아니라 받지 못했다고 적고 알린다
    assert!(
        quiet.contains("통보문을 받지 못함 — 직접 확인") && quiet.contains("예상강수량 확인 못 함"),
        "{quiet}"
    );
    let notes = jaenan_core::temps::take_notes().join("\n");
    assert!(notes.contains("통보문을 받지 못함"), "{notes}");
    // 신적설 — 받았는데 눈이 없으면 '-', 못 받았으면 '미확인'
    let snow = |ok: bool| {
        let mut x = no_alert.clone();
        (x.snow, x.snow_ok) = (vec![None; 18], ok);
        x.rain = vec![Some(0.0); 18];
        make_of(&x, "snow", &Show::default())
    };
    assert!(snow(false).contains("미확인") && !snow(true).contains("미확인"));
    // 기온 · 단기예보 · 강수 · 다우 · 특보를 못 받음 — '-' · '없음' 이 아니라 못 받았다고, 기온 기준에 보고 시각을 적지 않는다
    let gone = {
        let mut x = no_alert.clone();
        (x.cur, x.used, x.mins, x.mins_ok) = (vec![None; 18], None, vec![None; 18], false);
        (x.rain, x.daw, x.daw_lost, x.st) = (vec![None; 18], vec![], true, None);
        make_of(&x, "gone", &Show::default())
    };
    for w in [
        "현재기온 받지 못함  평균강우 받지 못함",
        "(특보현황) 특보 조회 실패 — 날씨누리에서 확인",
        "※ 현재기온을 받지 못함 — 직접 확인",
        "※ 다우 지역 : 강수 자료를 받지 못함 — 직접 확인",
    ] {
        assert!(gone.contains(w), "{w}: {gone}");
    }
    assert!(gone.contains("11.26.(목) / ℃"), "{gone}");
    assert!(gone.matches("미확인").count() >= 18 * 3, "{gone}");
    // 비가 없던 날 — 받았으면 '-' 그대로
    let dry = {
        let mut x = no_alert.clone();
        (x.rain, x.daw) = (vec![Some(0.0); 18], vec![]);
        make_of(&x, "dry", &Show::default())
    };
    assert!(
        dry.contains("※ 다우 지역 : -") && dry.contains("평균강우 0.0mm"),
        "{dry}"
    );
    // 기본(강우·결빙 · 줄 · 다 넣기)
    let all = make("line", &Show::default());
    assert!(all.contains("강우·결빙 대처 상황 보고"), "{all}");
    assert!(all.contains("도로결빙 위험은"), "{all}");
    assert!(
        all.contains("현재기온 ") && all.contains("평균강우 3.8mm(18곳 중 2곳 기준)"),
        "{all}"
    );
    assert!(all.contains("다우 지역"), "{all}");
    assert!(
        all.contains(&format!("(특보현황) {}", alerts[0].name)),
        "{all}"
    );
    assert!(
        all.contains("건조주의보") && all.contains("발효 예정"),
        "{all}"
    );
    // 표 · 첫 특보만 · 나머지는 기타 · 강수량 줄만 · 다우 · 결빙 빼기 · 종류 글
    let first = alerts[0].name.clone();
    let tb = make(
        "table",
        &Show {
            kind: "호우".into(),
            plan: "호우 피해 예방 모니터링".into(),
            alert: AlertMode::Table,
            pick: Some(vec![first.clone()]),
            rows: [false, false, false, true],
            daw: false,
            icing: false,
            ..Default::default()
        },
    );
    assert!(tb.contains("호우 대처 상황 보고"), "{tb}");
    assert!(tb.contains("호우 피해 예방 모니터링"), "{tb}");
    assert!(
        tb.contains("발효일시") && tb.contains(&alerts[0].wrn),
        "특보 표: {tb}"
    );
    assert!(
        tb.contains("기타") && tb.contains("건조주의보"),
        "고르지 않은 특보는 기타 줄: {tb}"
    );
    assert!(
        !tb.contains("다우 지역") && !tb.contains("도로결빙"),
        "{tb}"
    );
    assert!(
        tb.contains("강수량") && !tb.contains("적설량"),
        "표 줄: {tb}"
    );
    assert!(tb.contains("(강수)"), "{tb}");
    // 특보 넣지 않음
    let no = make(
        "none",
        &Show {
            alert: AlertMode::None,
            ..Default::default()
        },
    );
    assert!(!no.contains("(특보현황)"), "{no}");
}

#[test]
fn snow() {
    check("snow_202611261700", |ctx, env, out| {
        climate::snow(ctx, env, &climate::TitleArgs::default(), out).map(|_| ())
    });
}

#[test]
fn winter() {
    check("winter_202611261700", |ctx, env, out| {
        climate::winter(ctx, env, &climate::TitleArgs::default(), out).map(|_| ())
    });
}

/// 분포도 그림 — 파이썬 판은 해설 그림 한 장(강수지역 + 기온)을 칸 폭 × 60mm 로 가운데 잘라 넣어 기온 표가 잘렸다(golden 168.8×60).
/// Rust 판은 기온 분포도 마디(845×243 픽셀)만 잘라 칸 안에 비율대로 넣는다 — 그림 크기만 따로 본다
#[test]
fn winter5() {
    let got = run(
        "winter5_202611261700",
        &[],
        &[],
        false,
        false,
        |ctx, env, out| climate::winter5(ctx, env, &climate::TitleArgs::default(), out),
    );
    let pics = got["pictures"].as_array().unwrap();
    let want: Value = serde_json::from_slice(
        &std::fs::read(root().join("golden/jobs/winter5_202611261700.json")).unwrap(),
    )
    .unwrap();
    let want = want["pictures"].as_array().unwrap();
    assert_eq!(pics.len(), want.len(), "{pics:?}");
    assert_eq!(pics[..2], want[..2], "로고 · 머리 그림은 그대로");
    let (w, h) = (pics[2][0].as_f64().unwrap(), pics[2][1].as_f64().unwrap());
    let cell_w = want[2][0].as_f64().unwrap(); // 칸 안쪽 폭(파이썬 판은 칸 폭 꽉)
    assert!(w <= cell_w + 0.1 && h < 60.0, "칸 밖으로 나감: {w}×{h}");
    assert!(h > 35.0, "너무 작다: {w}×{h}");
    let ratio = 845.0 / 243.0;
    assert!(
        ((w / h) / ratio - 1.0).abs() < 0.02,
        "기온 분포도 마디 비율이 아니다: {w}×{h} (가로/세로 {:.3}, 바람 {ratio:.3})",
        w / h
    );
}

#[test]
fn outlook() {
    check("outlook_202611261700", |ctx, env, out| {
        climate::outlook(ctx, env, &climate::TitleArgs::default(), out)
    });
}

#[test]
fn rainfc() {
    // 이 녹화는 17시 01분 것이라 17시 정시 자료가 아직 없다(시군별 강우량 모두 '-'). 파이썬 판은 그때도 '강우 순위 : 강우 없음' 이라 적었다 —
    // 받지 못한 것은 못 받았다고 적기로 해서(2026-12-27) 그 칸만 따로 본다
    let got = run(
        "rainfc_202611261700",
        &["강우순위"],
        &[],
        true,
        true,
        |ctx, env, out| climate::rainfc(ctx, env, &rainfc_args(), out),
    );
    assert_eq!(
        field(&got, "강우순위"),
        format!("※ 강우 순위 : {}", climate::LOST_RAIN)
    );
    assert_eq!(field(&got, "누적평균강우량"), climate::LOST_RAIN);
}
fn rainfc_args() -> climate::RainFcArgs {
    climate::RainFcArgs {
        title: None,
        start: None,
        end: None,
        view: Default::default(),
    }
}

#[test]
fn typhoon() {
    use jaenan_reports::typhoon;
    check("typhoon_202608011200", |ctx, env, out| {
        typhoon::route(
            ctx,
            env,
            &typhoon::TyphoonArgs {
                title: None,
                typ: Some(13),
                any_state: true,
            },
            out,
        )
    });
}

#[test]
fn typhoon_meeting() {
    use jaenan_reports::typhoon;
    check("typhoon_meeting_202608011200", |ctx, env, out| {
        typhoon::meeting(ctx, env, &typhoon_args(), out)
    });
}
fn typhoon_args() -> jaenan_reports::typhoon::TyphoonArgs {
    jaenan_reports::typhoon::TyphoonArgs {
        title: None,
        typ: Some(13),
        any_state: true,
    }
}

#[test]
fn report() {
    check("report_202611261700", |ctx, env, out| {
        jaenan_reports::emergency::report(ctx, env, &Default::default(), out)
    });
}

#[test]
fn nature() {
    let mut basis = vec![];
    let got = run(
        "nature_202611261700",
        &[],
        &[],
        true,
        true,
        |ctx, env, out| {
            basis = jaenan_reports::nature::nature(ctx, env, &Default::default(), out)?;
            Ok(())
        },
    );
    assert_eq!(field(&got, "누적평균강우량"), climate::LOST_RAIN);
    assert_eq!(
        field(&got, "1강"),
        "미확인",
        "비가 없던 것처럼 비우지 않는다"
    );
    // 응답 basis — 쓴 자료의 시각(jobs.자연기준 차례)
    let names: Vec<&str> = basis.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "특보",
            "동네예보 통보문",
            "단기예보 3시간 강수량 분포도",
            "강우(기상청 AWS 대표지점)"
        ],
        "{basis:?}"
    );
    assert!(
        basis[0].at.starts_with("11.25. 00:00 ~ 11.26. 17:00 훑음"),
        "{basis:?}"
    );
    assert!(basis[1].at.ends_with(" 발표"), "{basis:?}");
    assert!(basis[3].at.starts_with("못 받음"), "{basis:?}");
}

#[test]
fn meeting() {
    let a = jaenan_reports::nature::MeetingArgs {
        river_url: Some("http://172.17.0.1:8000/api/river".into()),
        ..Default::default()
    };
    let got = run(
        "meeting_202611261700",
        &[
            "산사태위험도",
            "산사태그림",
            "회의개최",
            "회의결정",
            "조위현황",
            // 기상 글 다듬기(부산 · 울산 빼기 · 경남 줄여 쓰기, 2026-12-15) — 파이썬 판에 없던 것. nature::wx_tests · notice 시험이 본다
            "종합",
            "기상전망1",
            "기상전망2",
            "기상전망3",
            "예상강수량",
        ],
        &["결정 항목", "지역"],
        true,
        true,
        |ctx, env, out| jaenan_reports::nature::meeting(ctx, env, &a, out).map(|_| ()),
    );
    let line = format!("※ 누적 평균강우량 : {}", climate::LOST_RAIN);
    let tables = got["tables"].to_string();
    assert!(tables.contains(&line), "{line}");
    // 강우 표 18칸 — 못 받은 칸이 '-'(비 없음)로 남지 않는다
    assert_eq!(tables.matches("미확인").count(), 18, "{tables}");
}

/// 그림 칸 — 못 받은 칸에 이름을 적고 알림은 한 줄. '넣지 않음'으로 고른 칸은 그대로 빈다
#[test]
fn 못_받은_그림은_그_칸에_적는다() {
    const PICS: [&str; 4] = ["nph-wrn7", "nph-sfc_obs_img", "sat_file", "nph-rdr"];
    let a = climate::ColdArgs {
        pics: vec!["alert".into(), "none".into(), "sat".into()],
        ..Default::default()
    };
    let (g, _, n) = lost("cold_202611261700", &PICS, |ctx, env, out| {
        climate::cold(ctx, env, &a, out).map(|_| ())
    });
    assert_eq!(g["그림1"], "특보 지도를 받지 못함 — 직접 확인");
    assert_eq!(g["그림2"].trim(), "", "고르지 않은 칸");
    assert_eq!(g["그림3"], "위성영상을 받지 못함 — 직접 확인");
    assert!(n.contains("그림을 받지 못함(특보 지도 · 위성영상)"), "{n}");
    assert_eq!(n.matches("그림을 받지 못함").count(), 1, "{n}");
    let (_, all, n) = lost("nature_202611261700", &PICS, |ctx, env, out| {
        jaenan_reports::nature::nature(ctx, env, &Default::default(), out).map(|_| ())
    });
    assert!(all.contains("레이더 영상을 받지 못함 — 직접 확인"), "{all}");
    assert!(n.contains("그림을 받지 못함("), "{n}");
}

/// 한파 · 대설 — 현재기온 · 단기예보 · 신적설을 못 받으면 '-'(눈 없음 · 발표 전) 가 아니라 '미확인', 기온 기준에 보고 시각을 적지 않는다
#[test]
fn 기온과_적설을_못_받으면_미확인() {
    const TEMP: [&str; 3] = ["awsh.php", "nph-aws2_min", "fct_afs_"];
    let (g, _, n) = lost("cold_202611261700", &TEMP, |ctx, env, out| {
        climate::cold(ctx, env, &Default::default(), out).map(|_| ())
    });
    for k in ["현재1", "현재18", "가1", "나18"] {
        assert_eq!(g[k], "미확인", "{k}");
    }
    assert_eq!(g["기온기준"], "현재기온 받지 못함");
    for w in ["현재기온을 받지 못함", "단기예보 기온을 받지 못함"] {
        assert_eq!(n.matches(w).count(), 1, "{w}: {n}");
    }
    let snow = |drop: &[&str]| {
        lost("snow_202611261700", drop, |ctx, env, out| {
            climate::snow(ctx, env, &climate::TitleArgs::default(), out).map(|_| ())
        })
    };
    let (g, _, n) = snow(&["kma_snow"]);
    assert_eq!(
        (g["적설1"].as_str(), g["적설18"].as_str()),
        ("미확인", "미확인")
    );
    assert!(n.contains("신적설을 받지 못함"), "{n}");
    assert_eq!(g["현재1"], "14.6", "받은 것은 그대로");
    let (g, _, n) = snow(&[]);
    assert_eq!(
        (g["적설1"].as_str(), n.contains("신적설")),
        ("-", false),
        "눈이 없던 날"
    );
}

/// 대설 — 표의 '24h신적설' 은 최근 24시간 값, '현재 강설 지역' 은 오늘 0시부터의 값. 밤새 온 눈이 표에서 빠지지 않는다(사용자 2026-12-28)
#[test]
fn 대설_표는_24시간_신적설() {
    let made = |h24: &str, day: &str| {
        let (rec, mut f) = without("snow_202611261700", &[]);
        for (span, cm) in [("sd=24h&", h24), ("sd=day&", day)] {
            let q = f
                .http
                .iter_mut()
                .find(|(k, _)| k.contains("kma_snow1") && k.contains(span));
            let line = format!("202611261700,   284, 거창, 127.9, 35.6, 000-----, {cm},=\n");
            q.unwrap().1[0]["body"] = base64::engine::general_purpose::STANDARD
                .encode(line)
                .into();
        }
        replayed("snow_202611261700_24h", &rec, f, |ctx, env, out| {
            climate::snow(ctx, env, &climate::TitleArgs::default(), out).map(|_| ())
        })
        .0
    };
    let g = made("3.4", "0.0"); // 어제 저녁에 그친 눈
    assert!(g["적설17"].starts_with("3.4"), "{}", g["적설17"]);
    assert!(
        g["강설지역"].contains("현재 강설 지역 없음"),
        "{}",
        g["강설지역"]
    );
    let g = made("3.4", "1.2"); // 밤새 이어진 눈
    assert!(g["적설17"].starts_with("3.4"), "{}", g["적설17"]);
    assert!(
        g["강설지역"].contains("1개 시군(거창)"),
        "{}",
        g["강설지역"]
    );
}

/// 기상전망 · 상세전망 — 단기예보 · 중기예보 기온을 못 받으면 글과 칸에 그렇게 적는다
#[test]
fn 전망_기온을_못_받으면_그렇게_적는다() {
    let (g, _, n) = lost("winter_202611261700", &["fct_afs_dl"], |ctx, env, out| {
        climate::winter(ctx, env, &climate::TitleArgs::default(), out).map(|_| ())
    });
    assert_eq!(g["가저1"], "미확인");
    assert!(n.contains("단기예보 기온을 받지 못함"), "{n}");
    let (g, _, n) = lost("winter5_202611261700", &["fct_afs_wc"], |ctx, env, out| {
        climate::winter5(ctx, env, &climate::TitleArgs::default(), out)
    });
    assert_eq!(g["가저1"], "9", "단기예보는 그대로");
    assert!(
        g["기온전망"].ends_with("30일 · 1일 중기예보 기온을 받지 못함 — 직접 확인"),
        "{}",
        g["기온전망"]
    );
    assert_eq!(
        (g["라저1"].as_str(), g["마고18"].as_str()),
        ("미확인", "미확인")
    );
    assert!(n.contains("중기예보 기온을 받지 못함"), "{n}");
}

/// 태풍 — 이번 발표를 못 받은 것은 '없다'가 아니고, 하루 앞 발표만 못 받으면 비교 왼쪽에 적는다
#[test]
fn 태풍_발표를_못_받으면_그렇게_적는다() {
    use jaenan_reports::{typhoon, typhoon_brief};
    const NAME: &str = "typhoon_202608011200";
    let (g, _, n) = lost(NAME, &["seq=16&"], |ctx, env, out| {
        typhoon::route(ctx, env, &typhoon_args(), out)
    });
    assert_eq!(g["비교시각1"], "하루 앞 발표 받지 못함");
    assert!(g["비교시각2"].contains("8.1."), "{}", g["비교시각2"]);
    assert!(n.contains("하루 앞 발표를 받지 못함"), "{n}");
    let (rec, mut f) = without(NAME, &["typ_data"]);
    let mut ctx = Ctx {
        tm: rec["tm"].as_str().unwrap().into(),
        now: chrono::NaiveDate::from_ymd_opt(2026, 8, 1)
            .unwrap()
            .and_hms_opt(12, 5, 0)
            .unwrap(),
        kind: Kind::Weather,
        fetch: &mut f,
    };
    let e = typhoon_brief::make(&mut ctx, &root(), &typhoon_args()).unwrap_err();
    assert!(e.contains("발표 자료를 기상청에서 받지 못했습니다"), "{e}");
}

/// 통보문을 못 받은 날 — '예상강수량 없음'(비 예보 없음) · 빈칸이 아니라 못 받았다고. 다섯 문서 모두 같은 글
#[test]
fn 통보문을_못_받으면_그렇게_적는다() {
    let (g, _, n) = lost("outlook_202611261700", &[NOTICE], |ctx, env, out| {
        climate::outlook(ctx, env, &climate::TitleArgs::default(), out)
    });
    assert_eq!(g["기상요약"], NO_NOTICE);
    assert_eq!(
        g["예상강수량"],
        "예상 강수량 확인 못 함 — 기상청 통보문을 받지 못함"
    );
    assert!(n.contains("통보문을 받지 못함"), "{n}");

    let (g, _, n) = lost("nature_202611261700", &[NOTICE], |ctx, env, out| {
        jaenan_reports::nature::nature(ctx, env, &Default::default(), out).map(|_| ())
    });
    assert_eq!(g["기상전망1"], NO_NOTICE);
    assert_eq!(
        g["예상강수량"],
        "예상강수량 확인 못 함 — 기상청 통보문을 받지 못함"
    );
    assert!(n.contains("통보문을 받지 못함"), "{n}");

    let (g, _, n) = lost(
        "typhoon_meeting_202608011200",
        &[NOTICE],
        |ctx, env, out| jaenan_reports::typhoon::meeting(ctx, env, &typhoon_args(), out),
    );
    assert_eq!(g["전망1"], NO_NOTICE);
    assert_eq!(
        g["예상강수량"],
        "예상강우량 확인 못 함 — 기상청 통보문을 받지 못함"
    );
    assert!(n.contains("통보문을 받지 못함"), "{n}");
}

/// 상황판단회의 — 특보 이력 · 하천 수위 · 통보문을 못 받으면 '특보 없음' · 까닭 없는 '-' 가 아니라 못 받았다고.
/// 못 받았다는 글은 기상 글 다듬기(AI)로 가지 않는다
#[test]
fn 회의_자료를_못_받으면_그렇게_적는다() {
    fn ai(
        g: &std::collections::BTreeMap<String, String>,
    ) -> Option<std::collections::BTreeMap<String, String>> {
        panic!("못 받은 글을 다듬기로 보냈다 — {g:?}")
    }
    let a = jaenan_reports::nature::MeetingArgs {
        river_url: Some("http://172.17.0.1:8000/api/river".into()),
        polish: Some(ai),
        ..Default::default()
    };
    let mut basis = vec![];
    let (g, all, n) = lost(
        "meeting_202611261700",
        &[NOTICE, "/wrn_met_data.php", "/api/river"],
        |ctx, env, out| {
            basis = jaenan_reports::nature::meeting(ctx, env, &a, out)?;
            Ok(())
        },
    );
    assert_eq!(g["특보지역"], "특보 이력을 받지 못함 — 직접 확인");
    assert!(!all.contains("특보 없음"), "{all}");
    assert!(
        all.contains("* 특보 이력을 받지 못함"),
        "개최 사유 아래 줄: {all}"
    );
    assert_eq!(g["종합"], NO_NOTICE);
    assert!(
        g["예상강수량"].contains("확인 못 함"),
        "{}",
        g["예상강수량"]
    );
    assert_eq!(g["현수위1"], "-");
    assert!(
        all.contains("※ 홍수통제소 수위를 받지 못함"),
        "수위 각주: {all}"
    );
    for k in ["특보 이력", "통보문", "하천 수위"] {
        assert!(
            n.contains(&format!("{k}을 받지 못함")) || n.contains(&format!("{k}를 받지 못함")),
            "{k}: {n}"
        );
    }
    assert!(basis[0].at.contains("받지 못함"), "{basis:?}");
    assert!(basis[1].at.contains("받지 못함"), "{basis:?}");

    // 수위를 묻지 않는 회의(주소 없음)는 지금처럼 각주 없이 비운다
    let (_, all, n) = lost("meeting_202611261700", &[], |ctx, env, out| {
        jaenan_reports::nature::meeting(ctx, env, &Default::default(), out).map(|_| ())
    });
    assert!(
        !all.contains("수위를 받지 못함") && !n.contains("수위"),
        "{n}"
    );
}

/// 강우예상 — 강수 표까지 하나도 못 받으면 '강우 없음' 이 아니라 못 받았다고
#[test]
fn 강수를_하나도_못_받으면_강우_없음이_아니다() {
    let (g, all, n) = lost("rainfc_202611261700", &["awsh.php"], |ctx, env, out| {
        climate::rainfc(ctx, env, &rainfc_args(), out)
    });
    assert_eq!(g["다우시군"], format!("다우 시군 : {}", climate::LOST_RAIN));
    assert_eq!(g["표_강수량"], climate::LOST_RAIN);
    assert!(!all.contains("강우 없음"), "{all}");
    assert!(n.contains("하나도 받지 못함"), "{n}");
}

/// 시군별 강우량 표 — 전날 총량(다음 날 00시) 하나를 못 받으면 그 열 · 총계 · 평균이 '결측' 이고 맨 아래에 한 줄. 오늘 칸은 그대로
#[test]
fn 전날_강수를_못_받으면_표에_결측() {
    let make = |ctx: &mut Ctx, env: &climate::Env, out: &std::path::Path| {
        jaenan_reports::nature::nature(ctx, env, &Default::default(), out).map(|_| ())
    };
    let (_, all, n) = lost("nature_202611261700", &["var=RN&tm=202611260000&"], make);
    assert!(all.contains("결측"), "{all}");
    assert!(
        all.contains("※ 강수 자료 일부(11.25.)를 받지 못함 — '결측' 칸은 직접 확인"),
        "{all}"
    );
    assert!(n.contains("강수 자료 일부(11.25.)를 받지 못함"), "{n}");
    // 다 받은 날에는 '결측' · 그 줄이 없다
    let (_, all, n) = lost("nature_202611261700", &[], make);
    assert!(!all.contains("결측") && !n.contains("강수 자료"), "{n}");
}
