//! 4단계 기준 시험 — 카톡보고(글 · 그림) · 3일 기온표. 서버판 작업 녹화(fixtures/jobs/{kakao,temp}_<시각>.json.gz)를 재생해
//! 글은 파이썬이 만든 txt 와 **바이트까지 같게**, 그림은 **크기가 같게**(속은 target/pics/ 에 둘을 나란히 두고 눈으로).
//!
//!   cargo test -p jaenan-reports --test golden_pics_kakao -- --nocapture

use base64::Engine;
use jaenan_core::{Ctx, Fetch, Kind};
use jaenan_reports::{kakao, temp_table};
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
    let want = file(&rec, ".txt");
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
