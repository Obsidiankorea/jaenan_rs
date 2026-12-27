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
        daw_lost: false,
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
        example_rows(&mut want);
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

/// 소방 자료가 없는 날 1쪽 예시 4건 — 파이썬 판은 어제 날짜를 찍었다. 이제 '예시' 라고 적고 합계 0 도 '-'(사용자 2026-12-27).
/// 기준 문서의 그 자리만 바꿔 견준다(나머지 칸 · 표는 그대로)
fn example_rows(want: &mut Value) {
    let mut date = String::new();
    for f in want["fields"].as_array_mut().into_iter().flatten() {
        if f[0] == "상황날짜" {
            date = f[1].as_str().unwrap_or("").to_string();
            f[1] = Value::from("예시");
        }
    }
    assert!(!date.is_empty());
    for c in want["tables"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .flat_map(|t| t.as_array_mut().into_iter().flatten())
        .flat_map(|r| r.as_array_mut().into_iter().flatten())
    {
        let Some(t) = c.as_str() else { continue };
        let t = if let Some(rest) = t.strip_prefix(date.as_str()) {
            format!("예시{rest}")
        } else if t.starts_with("주요 사건") {
            format!("{t}\n{}", jaenan_reports::fire::EXAMPLE)
        } else if t.contains("상황처리현황 0건")
            || [
                "(화재 0",
                "구조 0,",
                "구급 0,",
                "생활안전 0,",
                "구급상담 0)",
            ]
            .iter()
            .any(|p| t.starts_with(p))
        {
            t.replace('0', "-")
        } else {
            continue;
        };
        *c = Value::from(t);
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
    // 옛 서식에 줄을 바꿔 남아 있던 예시 글 — 파이썬 판도 못 지워 기준에까지 들어갔다(2026-12-22 서식 교체로 없어짐)
    for row in want["tables"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .flat_map(|t| t.as_array_mut().into_iter().flatten())
    {
        for c in row.as_array_mut().into_iter().flatten() {
            if let Some(t) = c.as_str() {
                *c = Value::from(t.replace("\n 북서내륙에는 곳에 따라 소나기 ", ""));
            }
        }
    }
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
        daw_lost: false,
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
            daw_lost: false,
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
        daw_lost: false,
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
    // notice::fill 은 강수 줄이 있는 날 칸 값을 비워 둔다 — 줄을 끄면 본문이 다시 들어가야 한다(2026-12-18 통보문3 빈칸)
    fl.notice.days[0] = "흐리고 비".into();
    fl.v.insert("동네예보 통보문1".into(), String::new());
    let off = jaenan_reports::wx_text(&fl, Kind::Weather, &serde_json::Map::new(), &tm);
    assert!(off.notice.precip.iter().all(Vec::is_empty));
    assert_eq!(off.v["동네예보 통보문1"], "흐리고 비");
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

/// 쪽 그림(SVG)의 글자 — (빨간 글, 그 밖의 글). 빈칸은 뺀다
fn red_and_rest(svg: &str) -> (String, String) {
    let (mut red, mut rest) = (String::new(), String::new());
    for x in svg.split("<text").skip(1) {
        let Some((attr, t)) = x.split_once('>') else {
            continue;
        };
        let t = t.split('<').next().unwrap_or("");
        let to = if attr.contains("fill=\"#ff0000\"") {
            &mut red
        } else {
            &mut rest
        };
        to.extend(t.chars().filter(|c| !c.is_whitespace()));
    }
    (red, rest)
}

fn daily_opts() -> WeatherOpts {
    WeatherOpts {
        icons: false,
        icon_mm: 8.0,
        icon_dir: root().join("template/icons/weather"),
        logo: None,
        maps: vec![],
        daw: vec![],
        daw_lost: false,
        daw_off: false,
        alert_end: Default::default(),
        page2: None,
        fit: jaenan_reports::FIT_DEFAULT,
        page1: None,
    }
}

const DAILY_TPL: &str = "template/서버/재난상황과/02_일일상황보고.template";

/// 사건 · 사고 표 — (머리 줄 위 ~ 표 끝 높이, 그 쪽의 빨간 글, 나머지 글)
fn event_page(d: &Doc) -> (f64, String, String) {
    let svg = (0..d.page_count())
        .map(|i| d.page_svg(i).unwrap())
        .find(|s| {
            let (r, n) = red_and_rest(s);
            format!("{r}{n}").contains("비닐하우스내쓰러진채")
        })
        .expect("사건 · 사고 표가 있는 쪽");
    // 표 바깥 세로 폭 — '구분' 머리와 마지막 줄 글자의 y 차이
    let y = |mark: char| -> Vec<f64> {
        svg.split("<text")
            .skip(1)
            .filter(|x| x.split_once('>').is_some_and(|(_, t)| t.starts_with(mark)))
            .filter_map(|x| {
                // 장평이 있는 글자는 자리를 transform="…(x,y)" 에 적는다
                let a = x.split_once('>')?.0;
                match a.find("translate(") {
                    Some(i) => a[i..].split_once(')')?.0.rsplit(',').next()?.parse().ok(),
                    None => {
                        let a = &a[a.find(" y=\"")? + 4..];
                        a[..a.find('"')?].parse().ok()
                    }
                }
            })
            .collect()
    };
    let top = y('피').into_iter().fold(f64::INFINITY, f64::min); // '피해 현황'
    let end = y('을').into_iter().fold(0.0, f64::max); // '…그을림 등'
    let (r, n) = red_and_rest(&svg);
    (end - top, r, n)
}

/// 소방 자료가 없는 날(사용자 2026-12-27) — 예시 4건은 남고, 어제 날짜 대신 '예시', 글씨는 모두 빨강, 표 크기 · 쪽수는 서식 그대로
#[test]
fn 소방_자료가_없으면_예시라고_보인다() {
    let tpl = root().join(DAILY_TPL);
    let mut d = Doc::open_path(&tpl).unwrap();
    let (h0, _, _) = event_page(&d);
    let n0 = d.page_count();
    jaenan_reports::fire::example(&mut d).unwrap();
    // 저장했다가 다시 열어도 그대로 — 한글이 여는 파일(hwpx)로 본다
    let d = Doc::open(&d.export_hwpx().unwrap()).unwrap();
    assert_eq!(d.page_count(), n0, "쪽수가 바뀌면 안 된다");
    let (h1, red, rest) = event_page(&d);
    assert!((h1 - h0).abs() < 1.0, "표 높이 {h0} → {h1}");
    for w in [
        "※소방자료없음—아래는서식의예시입니다",
        "예시",
        "14:45",
        "온열질환",
        "양산시하북면",
        "6,157천원",
        "(남/40대)",
        "(화재-,구조-,구급-,생활안전-,구급상담-)",
    ] {
        assert!(red.contains(w), "빨간 글에 {w} 가 없다: {red}");
    }
    for w in ["온열질환", "하일면", "천원", "(인명)", "완진", "22:48"] {
        assert!(!rest.contains(w), "예시 줄인데 빨갛지 않다 {w}: {rest}");
    }
    assert!(!format!("{red}{rest}").contains("상황처리현황0건"));
    // 미리보기(고르기 창)도 같은 모양
    let pages = jaenan_reports::daily_preview(&tpl, None, None, None).unwrap();
    assert!(
        pages
            .iter()
            .any(|p| red_and_rest(p).0.contains("아래는서식의예시입니다"))
    );
}

struct Down;
impl Fetch for Down {
    fn get(&mut self, _: &str) -> Result<Vec<u8>, String> {
        Err("기상청 멈춤".into())
    }
}

/// 기상청이 하나도 답하지 않은 날 — 빈칸('특보 없음' · 0mm 로 읽힌다) 대신 빨간 글. 행안부도 못 받았으면 '특이사항 없음'을 적지 않는다
#[test]
fn 못_받은_칸은_빈칸이_아니라_빨간_글로() {
    let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
    let mut f = Down;
    let mut ctx = Ctx {
        tm: "202612270600".into(),
        now: day.and_hms_opt(6, 30, 0).unwrap(),
        kind: Kind::Daily,
        fetch: &mut f,
    };
    jaenan_core::temps::take_notes();
    let o = Opts {
        rain_rows: Some(vec![1, 5]),
        ..Default::default()
    };
    let fl = jaenan_reports::wx_text(
        &full(&mut ctx, &o),
        Kind::Daily,
        &Default::default(),
        &ctx.tm.clone(),
    );
    let mut wo = daily_opts();
    wo.page2 = Some(jaenan_reports::mois::Page2 {
        day: Some(day),
        ndms_kind: "한파".into(),
        ndms_time: "11:00".into(),
        missing: true,
        ..Default::default()
    });
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/daily_down.rs.hwp");
    let made = situation(&ctx, &fl, &root().join(DAILY_TPL), &out, &wo).unwrap();
    assert!(made.skipped.is_empty(), "{made:?}");
    let d = Doc::open_path(&out).unwrap();
    let red: String = (0..d.page_count())
        .map(|i| red_and_rest(&d.page_svg(i).unwrap()).0)
        .collect();
    for w in [
        "특보조회실패—날씨누리에서확인",
        "통보문을받지못함—직접확인",
        "예상강수량을받지못함—직접확인",
        "(기온미확인,",
        "행안부일일상황을받지못함",
    ] {
        assert!(red.contains(w), "{w} 가 없다: {red}");
    }
    let got = d.snapshot();
    let val = |k: &str| -> Vec<String> {
        got["fields"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x[0] == k)
            .map(|x| x[1].as_str().unwrap_or("").to_string())
            .collect()
    };
    for k in [
        "창원", "합천", "1강", "18강", "+0파고", "+1파고", "+2c", "+6w1",
    ] {
        assert_eq!(val(k), ["미확인"], "{k}");
    }
    // 둘째 줄(5일간)도
    let all = d.all_lines().join("|");
    assert!(all.matches("미확인").count() >= 18 * 3, "{all}");
    assert!(!all.contains("특이사항 없음"), "{all}");
    let notes = jaenan_core::temps::take_notes();
    let n: Vec<&String> = notes
        .iter()
        .filter(|n| n.starts_with("받지 못한 자료"))
        .collect();
    assert_eq!(n.len(), 1, "한 줄로 묶는다: {notes:?}");
    for w in [
        "기상특보",
        "통보문",
        "예상 강수량",
        "현재기온",
        "행안부 일일상황",
        "강수량",
    ] {
        assert!(n[0].contains(w), "{w}: {n:?}");
    }
    assert!(
        !notes.iter().any(|n| n.contains("요일 차례")),
        "날마다 나오는 훈련 짐작은 팝업이 아니라 기록 줄에만(mois::guess_note): {notes:?}"
    );
    assert!(
        !notes.iter().any(|n| n.contains("모든 시군")),
        "아침 자동을 미루게 하는 말: {notes:?}"
    );
}

/// 기상상황보고(17시) — 기상청이 하나도 답하지 않으면 아침 · 낮 기온 칸도 빈칸이 아니라 '미확인'
#[test]
fn 기상상황보고의_아침_낮_기온도_미확인() {
    let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
    let mut f = Down;
    let mut ctx = Ctx {
        tm: "202612271700".into(),
        now: day.and_hms_opt(17, 20, 0).unwrap(),
        kind: Kind::Weather,
        fetch: &mut f,
    };
    let fl = full(&mut ctx, &Opts::default());
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/weather_down.rs.hwp");
    let tpl = root().join("template/서버/재난상황과/01_기상상황보고.template");
    let made = situation(&ctx, &fl, &tpl, &out, &daily_opts()).unwrap();
    assert!(made.skipped.is_empty(), "{made:?}");
    let got = Doc::open_path(&out).unwrap().snapshot();
    let val = |k: &str| -> Vec<String> {
        got["fields"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x[0] == k)
            .map(|x| x[1].as_str().unwrap_or("").to_string())
            .collect()
    };
    for k in [
        "+0오전최저최고",
        "+0오후최저최고",
        "+1오전최저최고",
        "+2오후최저최고",
    ] {
        assert_eq!(val(k), ["미확인"], "{k}");
    }
}

/// 녹화(2026-11-17)에서 `drop` 이 참인 주소를 빼고 만든다 → (누름틀 {이름: 값}, 글 전부, 알림)
fn part(
    kind: Kind,
    template: &str,
    wo: &WeatherOpts,
    drop: impl Fn(&str) -> bool,
) -> (HashMap<String, String>, String, Vec<String>) {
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
            .filter(|(k, _)| !drop(k))
            .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
            .collect(),
    );
    let mut ctx = Ctx {
        tm: rec["tm"].as_str().unwrap().into(),
        now: chrono_now(rec["now"].as_str().unwrap()),
        kind,
        fetch: &mut f,
    };
    jaenan_core::temps::take_notes();
    let fl = full(&mut ctx, &Opts::default());
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../target/part_{n}.rs.hwp"));
    situation(&ctx, &fl, &root().join(template), &out, wo).unwrap();
    let d = Doc::open_path(&out).unwrap();
    let fields = d.snapshot()["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            let s = |i: usize| x[i].as_str().unwrap_or("").to_string();
            (s(0), s(1))
        })
        .collect();
    (
        fields,
        d.all_lines().join("\n"),
        jaenan_core::temps::take_notes(),
    )
}

/// 묶음 가운데 일부만 못 받은 날 — 그 칸만 '미확인', 알림에 이름. 받은 칸은 그대로
#[test]
fn 일부만_못_받아도_그_칸은_미확인() {
    let wtpl = "template/서버/재난상황과/01_기상상황보고.template";
    let miss = |n: &[String]| {
        n.iter()
            .find(|x| x.starts_with("받지 못한 자료"))
            .cloned()
            .unwrap_or_default()
    };
    // 다 받은 날 — 알림도 '미확인' 도 없다
    let (ok, _, n) = part(Kind::Weather, wtpl, &daily_opts(), |_| false);
    assert_eq!(miss(&n), "", "{n:?}");
    assert!(ok.values().all(|v| v != "미확인"), "{ok:?}");
    // 중기 기온만
    let (g, _, n) = part(Kind::Weather, wtpl, &daily_opts(), |u| {
        u.contains("fct_afs_wc")
    });
    assert_eq!(
        (g["+6c"].as_str(), g["+10c"].as_str()),
        ("미확인", "미확인")
    );
    assert_eq!((&g["+6w1"], &g["+2c"]), (&ok["+6w1"], &ok["+2c"]));
    assert!(miss(&n).contains("중기예보 기온"), "{n:?}");
    assert!(!miss(&n).contains("중기예보 날씨"), "{n:?}");
    // 오늘 아침 기온만
    let (g, _, n) = part(Kind::Weather, wtpl, &daily_opts(), |u| {
        u.contains("awsh") && u.contains("tm=202611170400")
    });
    assert_eq!(g["+0오전최저최고"], "미확인");
    assert_eq!(g["+0오후최저최고"], ok["+0오후최저최고"]);
    assert!(miss(&n).contains("오늘 아침 기온"), "{n:?}");
    // 강수 표를 못 받아 다우지점을 뽑지 못함 — 빈칸은 비 온 곳이 없던 것으로 읽힌다
    let (_, all, _) = part(Kind::Daily, DAILY_TPL, &daily_opts(), |_| false);
    assert!(!all.contains(jaenan_reports::climate::LOST_RAIN), "{all}");
    let wo = WeatherOpts {
        daw_lost: true,
        ..daily_opts()
    };
    let (g, _, n) = part(Kind::Daily, DAILY_TPL, &wo, |_| false);
    assert!(
        g["다우지점"].ends_with(jaenan_reports::climate::LOST_RAIN),
        "{}",
        g["다우지점"]
    );
    assert!(miss(&n).contains("다우지점"), "{n:?}");
}

/// 여름 보고인데 훈련 종류가 '한파' 로 남아 있으면 그 칸만 빨갛게 — 겨울은 그대로 검게. 문서 글은 같다
#[test]
fn 여름_한파_훈련은_빨갛게() {
    for (tm, y, mo, d, want) in [
        ("202607020600", 2026, 7, 2, true),
        ("202612270600", 2026, 12, 27, false),
    ] {
        let day = chrono::NaiveDate::from_ymd_opt(y, mo, d).unwrap();
        let mut f = Down;
        let mut ctx = Ctx {
            tm: tm.into(),
            now: day.and_hms_opt(6, 30, 0).unwrap(),
            kind: Kind::Daily,
            fetch: &mut f,
        };
        let fl = full(&mut ctx, &Opts::default());
        let mut wo = daily_opts();
        wo.page2 = Some(jaenan_reports::mois::Page2 {
            day: Some(day),
            ndms_kind: "한파".into(),
            ndms_time: "11:00".into(),
            ndms_sigun: "창원, 진주".into(),
            ..Default::default()
        });
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/daily_train.rs.hwp");
        situation(&ctx, &fl, &root().join(DAILY_TPL), &out, &wo).unwrap();
        let doc = Doc::open_path(&out).unwrap();
        let (mut red, mut rest) = (String::new(), String::new());
        for i in 0..doc.page_count() {
            let (r, n) = red_and_rest(&doc.page_svg(i).unwrap());
            red += &r;
            rest += &n;
        }
        let k = "한파/창원,진주";
        assert_eq!(red.contains(k), want, "{tm}");
        assert_eq!(rest.contains(k), !want, "{tm}");
    }
}

/// 06시 기온이 없어 05시 값을 넣었으면 표 위 글에 그 시각을 — 정상이면 글이 그대로
#[test]
fn 기온이_앞_정시_값이면_시각을_적는다() {
    let mut f = Down;
    let mut ctx = Ctx {
        tm: "202612270600".into(),
        now: chrono::NaiveDate::from_ymd_opt(2026, 12, 27)
            .unwrap()
            .and_hms_opt(6, 30, 0)
            .unwrap(),
        kind: Kind::Daily,
        fetch: &mut f,
    };
    let mut fl = full(&mut ctx, &Opts::default());
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/daily_hour.rs.hwp");
    for (used, want) in [
        ("202612270600", "12.26. ~ 27. 기상청 AWS 지점"),
        (
            "202612270500",
            "기온 05:00 관측, 강수량 12.26. ~ 27. 기상청 AWS 지점",
        ),
    ] {
        fl.temp_tm = Some(used.into());
        situation(&ctx, &fl, &root().join(DAILY_TPL), &out, &daily_opts()).unwrap();
        let got = Doc::open_path(&out).unwrap().snapshot();
        let v: Vec<&Value> = got["fields"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x[0] == "기준강수량")
            .map(|x| &x[1])
            .collect();
        assert_eq!(v, [want], "{used}");
    }
}
