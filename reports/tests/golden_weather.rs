//! 3단계 기준 시험 — 녹화한 기상청 응답으로 Rust 가 기상 · 일일상황보고 한글 파일을 처음부터 만들고,
//! 파이썬 서버판이 같은 녹화로 만든 파일과 견준다(golden/<weather|daily>_<녹화>.json = Doc::snapshot — 누름틀 값 · 표 글자 · 그림 수/크기).
//!
//!   cargo test -p jaenan-reports --test golden_weather -- --nocapture
//!
//! 녹화에 날씨누리 지도는 없다(파이썬도 못 받아 빠진 채 기준이 됐다) — 그래서 지도 없이 견준다.

use base64::Engine;
use jaenan_core::{Ctx, Fetch, Kind, Opts, full};
use jaenan_hwp::Doc;
use jaenan_reports::{WeatherOpts, situation};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;

struct Replay(HashMap<String, Vec<Value>>);
impl Fetch for Replay {
    fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
        let q = self.0.get_mut(url).ok_or("녹화에 없는 주소")?;
        let x = if q.len() > 1 {
            q.remove(0)
        } else {
            q[0].clone()
        };
        base64::engine::general_purpose::STANDARD
            .decode(x["body"].as_str().unwrap_or(""))
            .map_err(|e| e.to_string())
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn check(kind: Kind, golden: &str, template: &str) {
    let mut s = String::new();
    flate2::read::GzDecoder::new(
        std::fs::File::open(root().join("fixtures/kma_rec_20261117.json.gz")).unwrap(),
    )
    .read_to_string(&mut s)
    .unwrap();
    let rec: Value = serde_json::from_str(&s).unwrap();
    let mut f = Replay(
        rec["http"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
            .collect(),
    );
    let now = chrono_now(rec["now"].as_str().unwrap());
    let mut ctx = Ctx {
        tm: rec["tm"].as_str().unwrap().into(),
        now,
        kind,
        fetch: &mut f,
    };
    let fl = full(&mut ctx, &Opts::default());
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../target/{golden}.rs.hwp"));
    let o = WeatherOpts {
        icons: true,
        icon_mm: 8.0,
        icon_dir: root().join("template/icons/weather"),
        logo: Some(root().join("template/logos/도민과 함께 경남 대도약.png")),
        maps: vec![],
        daw: vec![],
        daw_off: false,
        alert_end: Default::default(),
        page2: None,
        fit: jaenan_reports::FIT_DEFAULT,
        page1: None,
    };
    let made = situation(&ctx, &fl, &root().join(template), &out, &o).unwrap();
    println!(
        "== {golden}: 아이콘 {} · 조각 {:?} · 못 넣음 {:?}",
        made.icons, made.rich, made.skipped
    );
    let got = Doc::open_path(&out).unwrap().snapshot();
    let want: Value = serde_json::from_slice(
        &std::fs::read(root().join(format!("golden/{golden}.json"))).unwrap(),
    )
    .unwrap();
    let mut want = modernize(want);
    if golden.starts_with("daily") {
        precip_to_field(&mut want, &got);
    }
    let mut got = got;
    grade_rain_row(&mut got);
    // 캡션 속 칸(일일상황보고 '기준강수량' — 글상자 속 그림 캡션)은 rhwp #10192 전까지 못 찾아 파이썬 판도 비워 두었다.
    // 그 수정이 든 rhwp 에서는 보이고 채워진다 — 파이썬 기준 문서에 없는 그 칸만 빼고 견준다
    let caption_only = ["기준강수량"];
    let wf_names: Vec<&str> = want["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f[0].as_str())
        .collect();
    let gf_kept: Vec<Value> = got["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| {
            let n = f[0].as_str().unwrap_or("");
            !(caption_only.contains(&n) && !wf_names.contains(&n))
        })
        .cloned()
        .collect();
    let (gf, wf) = (&gf_kept, want["fields"].as_array().unwrap());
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
    if got["tables"] != want["tables"] {
        bad += 1;
        println!("  ✗ 표 글자가 다르다");
        // 처음 다른 줄 몇 개 — 어디가 다른지 바로 보이게
        let rows = |v: &Value| -> Vec<Value> {
            v.as_array()
                .into_iter()
                .flatten()
                .flat_map(|t| t.as_array().cloned().unwrap_or_default())
                .collect()
        };
        let (g, w) = (rows(&got["tables"]), rows(&want["tables"]));
        for (i, (a, b)) in g
            .iter()
            .zip(&w)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .take(3)
        {
            println!("    줄 {i}: 파이썬 {b} · Rust {a}");
        }
    }
    if got["pictures"] != want["pictures"] {
        bad += 1;
        println!(
            "  ✗ 그림: 파이썬 {} · Rust {}",
            want["pictures"], got["pictures"]
        );
    }
    println!(
        "  칸 {} · 표 {} · 그림 {} — 다른 곳 {bad}",
        wf.len(),
        want["tables"].as_array().unwrap().len(),
        want["pictures"].as_array().unwrap().len()
    );
    assert_eq!(bad, 0, "{golden}: 파이썬 서버판과 다른 곳이 있다(위 ✗)");
}

/// 일일상황보고 예상 강수량은 다시 [강수량] 칸에(사용자 2026-12-15) — 파이썬 판은 오늘 · 내일 칸 아래에 붙였다.
/// 기준의 날짜 칸에서 '* 예상 …' 줄을 떼고, [강수량] 칸은 Rust 값이 '* ' 로 시작하면 그것으로 견준다
fn precip_to_field(want: &mut Value, got: &Value) {
    let got_precip = got["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|f| f[0] == "강수량")
        .map(|f| f[1].clone());
    for f in want["fields"].as_array_mut().into_iter().flatten() {
        let name = f[0].as_str().unwrap_or("").to_string();
        if name.starts_with("동네예보 통보문")
            && let Some(t) = f[1].as_str()
            && let Some(p) = t.find("\n* ")
        {
            f[1] = Value::String(t[..p].to_string());
        } else if name == "강수량"
            && let Some(g) = got_precip
                .as_ref()
                .filter(|g| g.as_str().is_some_and(|s| s.starts_with("* ")))
        {
            f[1] = g.clone();
        }
    }
}

/// 표 '강수확률' 줄은 단기(%) · 중기(낱말)가 한 줄에 섞인다 — 칸마다 어느 날인지 몰라 양쪽 다 낱말로 맞춰 견준다
fn grade_rain_row(v: &mut Value) {
    for t in v["tables"].as_array_mut().into_iter().flatten() {
        for row in t.as_array_mut().into_iter().flatten() {
            let Some(cells) = row.as_array_mut() else {
                continue;
            };
            if cells.first().and_then(Value::as_str) == Some("강수확률") {
                for c in cells.iter_mut().skip(1) {
                    if let Some(s) = c.as_str()
                        && s != "none"
                        && !s.is_empty()
                    {
                        *c = Value::from(jaenan_core::mid::rpos_grade(s));
                    }
                }
            }
        }
    }
}

/// 파이썬 기준 문서는 기상청 중기예보 개편(2026-12) 전 — 중기(+4~+10) 강수 칸(%)을 지금 모양(네 단계 낱말)으로 바꿔 견준다
fn modernize(mut want: Value) -> Value {
    let grade = |v: &mut Value| {
        if let Some(s) = v.as_str()
            && s != "none"
            && !s.is_empty()
        {
            *v = Value::from(jaenan_core::mid::rpos_grade(s));
        }
    };
    for f in want["fields"].as_array_mut().into_iter().flatten() {
        let is_g = f[0].as_str().is_some_and(|n| {
            n.strip_prefix('+')
                .and_then(|x| x.split_once('g'))
                .is_some_and(|(d, _)| d.parse::<u8>().is_ok_and(|d| (4..=10).contains(&d)))
        });
        if is_g {
            grade(&mut f[1]);
        }
    }
    grade_rain_row(&mut want);
    want
}

fn chrono_now(s: &str) -> chrono::NaiveDateTime {
    chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap()
}

#[test]
fn weather_matches_python() {
    check(
        Kind::Weather,
        "weather_20261117",
        "template/서버/재난상황과/01_기상상황보고.template",
    );
}

#[test]
fn daily_matches_python() {
    check(
        Kind::Daily,
        "daily_20261117",
        "template/서버/재난상황과/02_일일상황보고.template",
    );
}

/// 일일상황보고 [다우지점] — 앱이 고른 지점(스방 [강우/강풍] 3곳 · 기상청 AWS)을 서버판 _다우런 모양으로 넣는다.
/// 같은 녹화 · 같은 서식, 지점만 준다(2026-12-04 — 전에는 이 칸을 아예 채우지 않아 빈칸이었다)
#[test]
fn daily_daw_field_text() {
    let mut s = String::new();
    flate2::read::GzDecoder::new(
        std::fs::File::open(root().join("fixtures/kma_rec_20261117.json.gz")).unwrap(),
    )
    .read_to_string(&mut s)
    .unwrap();
    let rec: Value = serde_json::from_str(&s).unwrap();
    let mut f = Replay(
        rec["http"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
            .collect(),
    );
    let mut ctx = Ctx {
        tm: rec["tm"].as_str().unwrap().into(),
        now: chrono_now(rec["now"].as_str().unwrap()),
        kind: Kind::Daily,
        fetch: &mut f,
    };
    let fl = full(&mut ctx, &Opts::default());
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/daily_daw_test.rs.hwp");
    let o = WeatherOpts {
        icons: false,
        icon_mm: 8.0,
        icon_dir: root().join("template/icons/weather"),
        logo: None,
        maps: vec![],
        daw: vec![
            (5.5, "함양군".into(), "평정".into()),
            (4.5, "산청군".into(), "지리산".into()),
        ],
        daw_off: false,
        alert_end: Default::default(),
        page2: Some(jaenan_reports::mois::Page2 {
            ndms_kind: "한파".into(),
            ndms_time: "11:00".into(),
            etc: "교통안전 모니터링 철저".into(),
            ..Default::default()
        }),
        fit: jaenan_reports::FIT_DEFAULT,
        page1: Some({
            let fire = jaenan_reports::fire::parse(
                &[
                    "【2026. 12. 10.(목) 06:00 ~ 12. 11.(금) 06:00】",
                    " 화 재 : 7건(농막 1)  *창원 1",
                    "  (농막) 진주시 수곡면『거주용 농막』재산피해 21,375천원",
                    "   - 10:07~11:38, 전기적 요인(단락), 농막 1동 25㎡ 전소",
                    "  (비닐하우스) 창녕군 부곡면『비닐하우스(창고용)』재산피해 6,603천원",
                    "   - 01:58~03:05, 원인 조사중, 비닐하우스 15㎡ 전소",
                    " 구 조 : 62건*창원 15",
                    "  (교통사고) 08:41, 양산시 명  동『승용차와 SUV 충돌』경상 1명(여/60대)",
                    " 구 급 : 222건*창원 145",
                    " 생활안전 : 37건 *창원 12",
                    " 구급상담 : 125건*창원 31",
                ]
                .map(String::from),
            );
            let rows = jaenan_reports::fire::rows(&fire.items);
            jaenan_reports::fire::Page1 { fire, rows }
        }),
    };
    let made = situation(
        &ctx,
        &fl,
        &root().join("template/서버/재난상황과/02_일일상황보고.template"),
        &out,
        &o,
    )
    .unwrap();
    assert!(made.rich.contains(&"다우지점".to_string()), "{made:?}");
    assert!(made.rich.contains(&"예방활동".to_string()), "{made:?}");
    // 1쪽 — 소방 합계(창원 더함) · 사건 · 사고 표(교통사고 하나 + 화재 둘, 화재 칸 합침)
    assert!(made.rich.contains(&"상황처리현황".to_string()), "{made:?}");
    let d1 = jaenan_hwp::Doc::open_path(&out).unwrap();
    let all = d1.all_lines().join("|");
    // 합계 줄은 칸마다 조각(칸 사이 빈칸은 서식 몫) — 빈칸 없이 이어 붙여 본다
    let joined: String = all
        .chars()
        .filter(|c| *c != '|' && !c.is_whitespace())
        .collect();
    assert!(
        joined.contains("(화재8,구조77,구급367,생활안전49,구급상담156)"),
        "{all}"
    );
    assert!(joined.contains("상황처리현황657건"), "{all}");
    assert!(
        all.contains("양산시 명동") && all.contains("진주시 수곡면 (완진 : 11:38)"),
        "{all}"
    );
    assert!(
        !all.contains("고성군 하일면") && !all.contains("감전사고"),
        "견본 줄은 지운다: {all}"
    );
    let t = d1
        .tables()
        .into_iter()
        .find(|t| t.cols == 4 && d1.cell_text(t, 0, 3).contains("피해"))
        .unwrap();
    assert_eq!(t.rows, 4, "머리 + 3줄");
    // 2쪽 — 제목 상자 뒤 줄마다 문단(휴먼명조 13pt)
    let body = Doc::open_path(&out).unwrap().body_lines();
    assert!(
        body.iter()
            .any(|l| l.contains("(기타 조치사항) 교통안전 모니터링 철저")),
        "{body:?}"
    );
    assert!(
        body.iter()
            .any(|l| l.starts_with("\u{F02B3} 국내 주요 사고"))
    );
    let got = Doc::open_path(&out).unwrap().snapshot();
    let daw = got["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x[0] == "다우지점")
        .cloned()
        .unwrap();
    assert_eq!(daw[1], "※다우지점 : 함양평정 5.5mm, 산청지리산 4.5mm");
    let runs = jaenan_reports::daw_runs(&o.daw);
    assert!(runs[1].superscript && runs[1].text == "함양" && !runs[2].superscript);
    assert!(jaenan_reports::daw_runs(&[]).is_empty()); // 비면 칸을 건드리지 않는다
}

/// 특보 해제 표시(사용자 2026-12-14) — 덧말이면 해역 글 위에 '해제 …' 덧말 하나, 위첨자면 해제 글 전체를 작게
#[test]
fn daily_alert_end_ruby() {
    use jaenan_core::alerts::Run as AR;
    use jaenan_reports::AlertEnd;
    let mut s = String::new();
    flate2::read::GzDecoder::new(
        std::fs::File::open(root().join("fixtures/kma_rec_20261117.json.gz")).unwrap(),
    )
    .read_to_string(&mut s)
    .unwrap();
    let rec: Value = serde_json::from_str(&s).unwrap();
    let mut f = Replay(
        rec["http"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
            .collect(),
    );
    let mut ctx = Ctx {
        tm: rec["tm"].as_str().unwrap().into(),
        now: chrono_now(rec["now"].as_str().unwrap()),
        kind: Kind::Daily,
        fetch: &mut f,
    };
    let mut fl = full(&mut ctx, &Opts::default());
    let b = |t: &str| AR {
        text: t.into(),
        bold: true,
        ..Default::default()
    };
    fl.alert_lines = vec![vec![
        b("<풍랑주의보"),
        AR {
            text: "2개소".into(),
            sup: true,
            bold: true,
            ..Default::default()
        },
        b(">"),
        AR::plain(" "),
        AR::plain("남해동부바깥먼바다, 남해동부중간먼바다"),
        AR {
            end: true,
            ..AR::plain(" 해제 15일 밤(21~24)")
        },
    ]];
    for (how, n) in [
        (AlertEnd::Ruby { below: false }, 1),
        (AlertEnd::Ruby { below: true }, 1),
        (AlertEnd::Sup, 0),
    ] {
        let out =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/daily_alert_end.rs.hwp");
        let o = WeatherOpts {
            icons: false,
            icon_mm: 8.0,
            icon_dir: root().join("template/icons/weather"),
            logo: None,
            maps: vec![],
            daw: vec![],
            daw_off: false,
            alert_end: how,
            page2: None,
            fit: jaenan_reports::FIT_DEFAULT,
            page1: None,
        };
        let made = situation(
            &ctx,
            &fl,
            &root().join("template/서버/재난상황과/02_일일상황보고.template"),
            &out,
            &o,
        )
        .unwrap();
        assert!(!made.skipped.iter().any(|x| x.contains("덧말")), "{made:?}");
        let d = Doc::open_path(&out).unwrap();
        let rb = d.rubies();
        assert_eq!(rb.len(), n, "{how:?} {rb:?}");
        let all = d.all_lines().join("|");
        assert!(!all.contains('\u{E100}'), "표시 글자는 남지 않는다: {all}");
        if n == 1 {
            assert_eq!(rb[0].0, "남해동부바깥먼바다, 남해동부중간먼바다");
            assert_eq!(rb[0].1, "해제 15일 밤(21~24)");
            assert_eq!(rb[0].2, matches!(how, AlertEnd::Ruby { below: true }));
            assert!(!all.contains("해제 15일"), "해제 글은 덧말로만: {all}");
            d.page_svg(0).unwrap();
        } else {
            assert!(
                all.contains("남해동부중간먼바다 해제 15일 밤(21~24)"),
                "{all}"
            );
        }
    }
}

/// 특보 두 건 — 특보 표가 두 줄이 되고 줄마다 꼭지(동그라미) · 덧말(사용자 2026-12-15)
#[test]
fn daily_alert_two_rows() {
    use jaenan_core::alerts::Run as AR;
    use jaenan_reports::AlertEnd;
    let mut s = String::new();
    flate2::read::GzDecoder::new(
        std::fs::File::open(root().join("fixtures/kma_rec_20261117.json.gz")).unwrap(),
    )
    .read_to_string(&mut s)
    .unwrap();
    let rec: Value = serde_json::from_str(&s).unwrap();
    let mut f = Replay(
        rec["http"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
            .collect(),
    );
    let mut ctx = Ctx {
        tm: rec["tm"].as_str().unwrap().into(),
        now: chrono_now(rec["now"].as_str().unwrap()),
        kind: Kind::Daily,
        fetch: &mut f,
    };
    let mut fl = full(&mut ctx, &Opts::default());
    let b = |t: &str| AR {
        text: t.into(),
        bold: true,
        ..Default::default()
    };
    let line = |kind: &str, n: &str, area: &str, end: &str| {
        vec![
            b(&format!("<{kind}")),
            AR {
                text: n.into(),
                sup: true,
                bold: true,
                ..Default::default()
            },
            b(">"),
            AR::plain(" "),
            AR::plain(area),
            AR {
                end: true,
                ..AR::plain(&format!(" 해제 {end}"))
            },
        ]
    };
    fl.alert_lines = vec![
        line(
            "풍랑경보",
            "3개소",
            "남해동부바깥먼바다, 남해동부안쪽먼바다",
            "15일 밤(21~24)",
        ),
        {
            // 둘째 줄 아래 ※ 줄 — 칸 안 문단을 나눠 미리보기에서도 줄이 바뀐다(사용자 2026-12-15)
            let mut l = line(
                "풍랑주의",
                "2개소",
                "거제시동부앞바다, 남해동부안쪽먼바다",
                "16일 새벽(00~03)",
            );
            l.push(AR::plain("\n"));
            l.push(AR::plain("※ 12/15 7시 완화 예정 : 남해동부바깥먼바다"));
            l
        },
    ];
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/daily_alert_rows.hwpx");
    let o = WeatherOpts {
        icons: false,
        icon_mm: 8.0,
        icon_dir: root().join("template/icons/weather"),
        logo: None,
        maps: vec![],
        daw: vec![],
        daw_off: false,
        alert_end: AlertEnd::Ruby { below: false },
        page2: None,
        fit: jaenan_reports::FIT_DEFAULT,
        page1: None,
    };
    let made = situation(
        &ctx,
        &fl,
        &root().join("template/서버/재난상황과/02_일일상황보고.template"),
        &out,
        &o,
    )
    .unwrap();
    assert!(!made.skipped.iter().any(|x| x.contains("특보")), "{made:?}");
    let d = Doc::open_path(&out).unwrap();
    let rb = d.rubies();
    assert_eq!(rb.len(), 2, "줄마다 덧말: {rb:?}");
    assert_eq!(rb[1].0, "거제시동부앞바다, 남해동부안쪽먼바다");
    assert_eq!(rb[1].1, "해제 16일 새벽(00~03)");
    let all = d.all_lines();
    assert!(all.iter().any(|l| l.contains("<풍랑경보")), "{all:?}");
    assert!(
        all.iter().any(|l| l.contains("<풍랑주의보")),
        "주의 → 주의보, 둘째 줄은 새 표 줄: {all:?}"
    );
    assert!(
        !all.iter()
            .any(|l| l.contains("<풍랑경보") && l.contains("<풍랑주의보")),
        "한 칸에 몰지 않는다"
    );
    assert!(
        all.iter()
            .any(|l| l.trim_start().starts_with("※ 12/15 7시 완화 예정")),
        "※ 줄은 제 문단: {all:?}"
    );
    let dots = d.ellipse_count();
    assert!(dots >= 2, "꼭지 동그라미가 줄마다: {dots}");
    jaenan_reports::live_pages(&out).unwrap();
}

/// 기상상황보고 날마다 칸의 '* 예상 강수량' 줄은 옵션 prc_days 를 켤 때만(기본 끔, 사용자 2026-12-15)
#[test]
fn weather_precip_in_days_is_opt_in() {
    let mut s = String::new();
    flate2::read::GzDecoder::new(
        std::fs::File::open(root().join("fixtures/kma_rec_20261117.json.gz")).unwrap(),
    )
    .read_to_string(&mut s)
    .unwrap();
    let rec: Value = serde_json::from_str(&s).unwrap();
    let mut f = Replay(
        rec["http"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
            .collect(),
    );
    let tm: String = rec["tm"].as_str().unwrap().into();
    let mut ctx = Ctx {
        tm: tm.clone(),
        now: chrono_now(rec["now"].as_str().unwrap()),
        kind: Kind::Weather,
        fetch: &mut f,
    };
    let mut fl = full(&mut ctx, &Opts::default());
    fl.notice.precip[0] = vec!["* 예상 강수량(16~17일)- 경상남도: 5~30mm".into()];
    let off = jaenan_reports::wx_text(&fl, Kind::Weather, &serde_json::Map::new(), &tm);
    assert!(off.notice.precip.iter().all(Vec::is_empty));
    let mut p = serde_json::Map::new();
    p.insert("prc_days".into(), Value::Bool(true));
    let on = jaenan_reports::wx_text(&fl, Kind::Weather, &p, &tm);
    assert_eq!(on.notice.precip[0].len(), 1);
}

/// 조판 장평 · 자간 한도 — 전역 설정에서, 범위 밖은 자르고 없으면 85 · -15
#[test]
fn fit_limits_from_prefs() {
    let mut p = serde_json::Map::new();
    assert_eq!(jaenan_reports::fit_from(&p), (85, -15));
    p.insert("fit_min_ratio".into(), Value::from("70"));
    p.insert("fit_min_spacing".into(), Value::from(-80));
    assert_eq!(jaenan_reports::fit_from(&p), (70, -50));
    p.insert("fit_min_ratio".into(), Value::from(120));
    assert_eq!(jaenan_reports::fit_from(&p).0, 100);
}

#[test]
fn daily_wave_advisory_one_row() {
    struct Wave;
    impl Fetch for Wave {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            if !url.contains("wrn_now_data") {
                return Err("특보 외 자료 없음".into());
            }
            let rows = [
                ("바깥", "17일 밤(21~24)"),
                ("안쪽", "17일 늦은 오후(15~18)"),
                ("중간", "17일 밤(21~24)"),
            ];
            Ok(rows.iter().map(|(part,end)|format!("L0,남해동부전해상,X,남해동부{part}먼바다,202612160500,202612160700,풍랑,주의,발표,{end},=")).collect::<Vec<_>>().join("\n").into_bytes())
        }
    }
    let mut ctx = Ctx {
        tm: "202612170600".into(),
        now: chrono_now("2026-12-17T07:00:00"),
        kind: Kind::Daily,
        fetch: &mut Wave,
    };
    let fl = full(&mut ctx, &Opts::default());
    assert_eq!(fl.alert_lines.len(), 1);
    assert_eq!(fl.alert_lines[0][1].text, "3개소");
    let out = root().join("target/daily_wave_advisory.hwpx");
    let o = WeatherOpts {
        icons: false,
        icon_mm: 8.0,
        icon_dir: root().join("template/icons/weather"),
        logo: None,
        maps: vec![],
        daw: vec![],
        daw_off: false,
        alert_end: jaenan_reports::AlertEnd::Ruby { below: false },
        page2: None,
        fit: jaenan_reports::FIT_DEFAULT,
        page1: None,
    };
    situation(
        &ctx,
        &fl,
        &root().join("template/서버/재난상황과/02_일일상황보고.template"),
        &out,
        &o,
    )
    .unwrap();
    let doc = Doc::open_path(&out).unwrap();
    assert_eq!(doc.all_lines().join("").matches("풍랑주의보").count(), 1);
    assert_eq!(
        doc.rubies(),
        vec![(
            "남해동부먼바다(안쪽,중간,바깥)".into(),
            "해제 안쪽 17일 15~18시 / 중간·바깥 17일 21~24시".into(),
            false
        )]
    );
    let pages = jaenan_reports::live_pages(&out).unwrap();
    assert!(pages[0].contains("<svg"));
}
