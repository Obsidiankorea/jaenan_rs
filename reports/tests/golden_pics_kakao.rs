//! 4단계 기준 시험 — 카톡보고(글 · 그림) · 3일 기온표. 서버판 작업 녹화(fixtures/jobs/{kakao,temp}_<시각>.json.gz)를 재생해
//! 글은 파이썬이 만든 txt 와 **바이트까지 같게**, 그림은 **크기가 같게**(속은 target/pics/ 에 둘을 나란히 두고 눈으로).
//!
//!   cargo test -p jaenan-reports --test golden_pics_kakao -- --nocapture

use base64::Engine;
use jaenan_core::{Ctx, Fetch, Kind};
use jaenan_reports::{climate, kakao, temp_table};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;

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
    serde_json::from_str(&s).unwrap()
}

fn file(rec: &Value, ext: &str) -> Vec<u8> {
    let (_, v) = rec["files"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(k, _)| k.ends_with(ext))
        .unwrap();
    base64::engine::general_purpose::STANDARD
        .decode(v.as_str().unwrap())
        .unwrap()
}

fn png_size(b: &[u8]) -> (u32, u32) {
    let im = image::load_from_memory(b).unwrap();
    (im.width(), im.height())
}

fn run<T>(name: &str, make: impl FnOnce(&mut Ctx) -> T) -> (Value, T) {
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
    let out = make(&mut ctx);
    println!("== {name}: 녹화에 없는 주소 {:?}", f.missed);
    (rec, out)
}

fn save(name: &str, py: &[u8], rs: &[u8]) {
    let d = root().join("target/pics");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join(format!("{name}.py.png")), py).unwrap();
    std::fs::write(d.join(format!("{name}.rs.png")), rs).unwrap();
}

#[test]
fn kakao() {
    let (rec, r) = run("kakao_202611261700", |ctx| {
        kakao::make(
            ctx,
            &root(),
            // 파이썬 판엔 글 다듬기가 없다 — 다듬기는 kakao::tidy_tests 가 본다
            &kakao::KakaoArgs {
                tidy: false,
                ..Default::default()
            },
        )
    });
    let (txt, png) = r.unwrap();
    // 이 녹화는 진주의 전날 하루 총량(11.26. 00시)이 -99(값 없음)다. 파이썬 판은 오늘 누계만으로 '0.0' 이라 적었다 —
    // 조각이 빠진 시군은 일일상황보고처럼 '-' 로 적기로 해서(2026-12-27) 그 칸만 다르다
    let want = String::from_utf8(file(&rec, ".txt"))
        .unwrap()
        .replace("진주 0.0, 통영", "진주 -, 통영")
        .into_bytes();
    let got = kakao::file_text(&txt);
    if got != want {
        println!(
            "--- 파이썬\n{}\n--- Rust\n{}",
            String::from_utf8_lossy(&want),
            String::from_utf8_lossy(&got)
        );
    }
    assert_eq!(got, want, "카톡 글이 파이썬과 다르다");
    let py = file(&rec, ".png");
    save("kakao", &py, &png);
    println!(
        "  글 {}바이트 같음 · 그림 파이썬 {:?} · Rust {:?}",
        got.len(),
        png_size(&py),
        png_size(&png)
    );
    assert_eq!(png_size(&png), png_size(&py), "카톡 그림 크기가 다르다");
}

#[test]
fn temp() {
    let (rec, r) = run("temp_202611261700", |ctx| {
        temp_table::make(ctx, &root(), &temp_table::TempArgs::default())
    });
    let png = r.unwrap();
    let py = file(&rec, ".png");
    save("temp", &py, &png);
    println!(
        "  기온표 파이썬 {:?} · Rust {:?}",
        png_size(&py),
        png_size(&png)
    );
    let (g, w) = (png_size(&png), png_size(&py));
    if cfg!(windows) {
        // 기준 그림은 서버(리눅스 글꼴) — 윈도 맑은 고딕은 제목이 표보다 넓어 그림이 넓어진다(파이썬도 윈도에서 442, 2026-11-26)
        assert!(
            g.1 == w.1 && g.0 >= w.0,
            "기온표 그림 크기가 다르다 {g:?} · {w:?}"
        );
    } else {
        assert_eq!(g, w, "기온표 그림 크기가 다르다");
    }
}

/// 스방 평균강수량을 넘기면 그 값으로 — 병기면 기상청 AWS 를 괄호로(사용자 2026-12-14). 바깥은 부르지 않는다(빈 녹화)
#[test]
fn 카톡_강수_스방_평균() {
    let mut f = Replay {
        http: HashMap::new(),
        missed: vec![],
    };
    let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 14)
        .unwrap()
        .and_hms_opt(16, 0, 0)
        .unwrap();
    let mut ctx = Ctx {
        tm: "202612141600".into(),
        now,
        kind: Kind::Weather,
        fetch: &mut f,
    };
    let m: HashMap<String, f64> = [("창원시".to_string(), 12.5), ("거창군".to_string(), 0.0)]
        .into_iter()
        .collect();
    let a = kakao::precip_line_with(&mut ctx, "202612141600", None, Some(&m), false);
    assert!(
        a.contains("스방 평균강수량") && a.contains("창원 12.5") && a.contains("거창 0.0"),
        "{a}"
    );
    assert!(a.contains("진주 -"), "없는 시군은 -: {a}");
    let b = kakao::precip_line_with(&mut ctx, "202612141600", None, Some(&m), true);
    assert!(b.contains("창원 12.5(-)"), "{b}");
    let c = kakao::precip_line(&mut ctx, "202612141600", None);
    assert!(
        c.contains("기상청 AWS 대표지점") && c.contains("창원 -"),
        "{c}"
    );
}

/// 정시 뒤 10분 안(17:07 · [05시 대기]의 05시 몇 분) — 그 정시 자료가 벌써 와 있으면 그것까지, 아직이면 한 시간 앞까지.
/// 카톡 누적강수와 시군 강우(호우 대처 · 강우예상 · 대처상황)가 같은 셈이다
#[test]
fn 정시_뒤_10분_안에도_온_자료까지_센다() {
    /// 18개 대표지점 모두 — 전날 총량 2.0, 16시까지 1.0, (왔으면) 17시까지 1.5
    struct Awsh(bool);
    impl Fetch for Awsh {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            let (t, v) = [
                ("202612270000", 2.0),
                ("202612271600", 1.0),
                ("202612271700", 1.5),
            ]
            .into_iter()
            .find(|(t, _)| url.contains(&format!("tm={t}&")))
            .ok_or("HTTP 504")?;
            let head = "#START7777\n".to_string();
            if t == "202612271700" && !self.0 {
                return Ok(head.into_bytes());
            }
            Ok(jaenan_core::REP_STN
                .iter()
                .fold(head, |s, n| s + &format!("{t} {n} 5.0 0 0 {v} 0\n"))
                .into_bytes())
        }
    }
    let at = |h: u32, m: u32| {
        chrono::NaiveDate::from_ymd_opt(2026, 12, 27)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    };
    let start = at(0, 0) - chrono::Duration::days(1);
    for (now, came, hour, mm) in [
        (at(17, 7), true, 17, "3.5"),
        (at(17, 7), false, 16, "3.0"),
        (at(17, 0), true, 17, "3.5"),
        (at(16, 55), false, 16, "3.0"), // 아직 안 온 시각
    ] {
        let mut f = Awsh(came);
        let mut ctx = Ctx {
            tm: "202612271700".into(),
            now,
            kind: Kind::Weather,
            fetch: &mut f,
        };
        let line = kakao::precip_line(&mut ctx, "202612271700", None);
        assert!(
            line.contains(&format!("~ 27. {hour}시 : 창원 {mm}, 진주 {mm}")),
            "{now} {came}: {line}"
        );
        let r = climate::sigun_rain(&mut ctx, start, at(17, 0), None);
        assert_eq!(
            (r.end, r.vals[0].as_str()),
            (at(hour, 0), mm),
            "{now} {came}"
        );
    }
}

/// 도 평균 글 — 몇 곳 빠져도 괄호는 하나(둘이면 좁은 칸에서 두 줄로 꺾인다). 다 받은 날은 예전 글 그대로
#[test]
fn 평균강우량_괄호는_하나() {
    let at = |d: u32, h: u32| {
        chrono::NaiveDate::from_ymd_opt(2026, 11, d)
            .unwrap()
            .and_hms_opt(h, 0, 0)
            .unwrap()
    };
    let text = |vals: Vec<&str>| {
        climate::SigunRain {
            vals: vals.into_iter().map(String::from).collect(),
            end: at(26, 17),
        }
        .avg_text(at(25, 0))
    };
    let mut v = vec!["2.0"; 18];
    assert_eq!(
        text(v.clone()).unwrap(),
        "2.0㎜ (11.25. 00:00 ~ 11.26. 17:00 기준)"
    );
    v[1] = "none";
    assert_eq!(
        text(v).unwrap(),
        "2.0㎜ (11.25. 00:00 ~ 11.26. 17:00, 17곳 기준)"
    );
    assert_eq!(text(vec!["none"; 18]), None);
}

/// 카톡보고 글 — 녹화에서 자료를 빼거나 바꿔 만든다 → (글, 알림)
fn kakao_with(change: impl FnOnce(&mut HashMap<String, Vec<Value>>)) -> (String, String) {
    jaenan_core::temps::take_notes();
    let rec = load("kakao_202611261700");
    let mut http: HashMap<String, Vec<Value>> = rec["http"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
        .collect();
    change(&mut http);
    let mut f = Replay {
        http,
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
    let made = kakao::make_ex(
        &mut ctx,
        &root(),
        &kakao::KakaoArgs {
            do_precip: true,
            ..Default::default()
        },
    )
    .unwrap();
    (made.text, jaenan_core::temps::take_notes().join("\n"))
}

/// 통보문을 못 받거나 종합 글만 없으면 '도내 대체로 맑음' 을 지어 쓰지 않는다 — 기온은 그대로 뒤에
#[test]
fn 종합이_없으면_날씨를_지어_쓰지_않는다() {
    let (ok, n) = kakao_with(|_| {});
    assert!(
        ok.contains(" - 종합: 도내 내일까지") && !n.contains("통보문"),
        "{ok}\n{n}"
    );

    let (t, n) = kakao_with(|h| h.retain(|k, _| !k.contains("VilageFcstMsgService")));
    assert!(
        t.contains(" - 종합: 통보문을 받지 못함 — 직접 확인, 오늘 아침 기온("),
        "{t}"
    );
    assert!(!t.contains("맑음"), "{t}");
    assert!(n.contains("통보문을 받지 못함"), "{n}");

    // '□ (종합)' 표시만 빠진 통보문 — 전망은 멀쩡하다
    let (t, n) = kakao_with(|h| {
        let e = base64::engine::general_purpose::STANDARD;
        for (k, v) in h.iter_mut() {
            if k.contains("VilageFcstMsgService") {
                let b = e.decode(v[0]["body"].as_str().unwrap()).unwrap();
                let x = String::from_utf8(b).unwrap().replace("□ (종합)", "");
                *v = vec![serde_json::json!({"status": 200, "body": e.encode(x)})];
            }
        }
    });
    assert!(
        t.contains(" - 종합: 통보문에 도내 종합 글이 없음 — 직접 확인"),
        "{t}"
    );
    assert!(!t.contains("대체로 맑음, 오늘 아침"), "{t}");
    assert!(t.contains(" - 전망: ○ (오늘, 26일)"), "{t}");
    assert!(n.contains("종합 글이 없음"), "{n}");
}

/// 누적강수 — 조각(전날 총량) 하나를 못 받으면 있는 것만 더하지 않고 '-', 줄 끝에 까닭
#[test]
fn 누적강수는_조각이_다_있을_때만() {
    let row = |t: &str| {
        t.lines()
            .find(|l| l.contains("누적강수량"))
            .unwrap()
            .to_string()
    };
    // 녹화 그대로 — 전날 총량이 없는 진주만 '-'. 두어 곳은 거의 늘 비어 팝업으로는 띄우지 않는다(로그 줄로만)
    let (t, n) = kakao_with(|_| {});
    let line = row(&t);
    assert!(line.contains("창원 0.0, 진주 -, 통영 0.0"), "{line}");
    assert!(!line.contains("받지 못함"), "{line}");
    assert!(!n.contains("누적강수량"), "{n}");

    let (t, n) = kakao_with(|h| h.retain(|k, _| !k.contains("awsh.php?tm=202611260000&")));
    let line = row(&t);
    assert!(line.contains("창원 -, 진주 -"), "{line}");
    assert!(
        line.ends_with("(강수 자료를 받지 못함 — 직접 확인)"),
        "{line}"
    );
    assert!(n.contains("모든 시군 기상청 강수 자료를 받지 못함"), "{n}");

    // 17시 자료만 아직 없는 때(정시 직후) — 16시까지로 셈하고 그 시각을 적는다. 팝업은 없다
    let (t, n) = kakao_with(|h| {
        let now = h.keys().find(|k| k.contains("awsh.php?tm=202611261700&"));
        let now = now.unwrap().clone();
        let v = h.remove(&now).unwrap();
        h.insert(now.replace("202611261700", "202611261600"), v);
    });
    let line = row(&t);
    assert!(line.contains("~ 26. 16시 :"), "{line}");
    assert!(
        line.contains("창원 0.0, 진주 -, 통영 0.0") && !line.contains("받지 못함"),
        "{line}"
    );
    assert!(!n.contains("누적강수량"), "{n}");
}

/// 아침기온 · 특보를 못 받음 — 숫자 자리 · '없음' 이 아니라 못 받았다고. 기준 줄도 '못 받음'
#[test]
fn 카톡도_못_받은_것을_적는다() {
    let (t, n) = kakao_with(|h| {
        h.retain(|k, _| {
            !["wrn_now_data", "awsh.php", "nph-aws2_min"]
                .iter()
                .any(|x| k.contains(x))
        })
    });
    assert!(t.contains("특보 조회 실패 — 날씨누리에서 확인"), "{t}");
    assert!(!t.contains("발효중인 특보 없음"), "{t}");
    let line = t.lines().find(|l| l.contains("아침기온")).unwrap();
    assert!(line.contains("받지 못함"), "{line}");
    for w in ["특보 조회 실패", "아침기온"] {
        assert!(n.contains(w), "{w}: {n}");
    }
}
