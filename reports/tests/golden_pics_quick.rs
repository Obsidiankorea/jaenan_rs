//! 4단계 기준 시험 — 긴급보고서 빠른 단추 그림(실측 · 예측 · 종합 · 움짤). 서버판 작업 녹화(fixtures/jobs/{rain,forecast,combo,gif}_<시각>.json.gz)를
//! 재생해 그림 **크기 · 장 수**가 파이썬과 같은지 보고, 속은 target/pics/ 에 둘을 나란히 두고 눈으로.
//!
//!   cargo test -p jaenan-reports --test golden_pics_quick -- --nocapture

use base64::Engine;
use jaenan_core::{Ctx, Fetch, Kind};
use jaenan_reports::quick;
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

fn file(rec: &Value) -> (String, Vec<u8>) {
    let (k, v) = rec["files"].as_object().unwrap().iter().next().unwrap();
    (
        k.clone(),
        base64::engine::general_purpose::STANDARD
            .decode(v.as_str().unwrap())
            .unwrap(),
    )
}

fn size(b: &[u8]) -> (u32, u32) {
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

fn save(name: &str, ext: &str, py: &[u8], rs: &[u8]) {
    let d = root().join("target/pics");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join(format!("{name}.py.{ext}")), py).unwrap();
    std::fs::write(d.join(format!("{name}.rs.{ext}")), rs).unwrap();
}

fn check_png(job: &str, name: &str, (rn, rs): (String, Vec<u8>), rec: &Value) {
    let (pn, py) = file(rec);
    save(job, "png", &py, &rs);
    println!("  파이썬 {pn} {:?} · Rust {rn} {:?}", size(&py), size(&rs));
    assert_eq!(rn, pn, "{name} 파일 이름");
    assert_eq!(size(&rs), size(&py), "{name} 그림 크기");
}

#[test]
fn rain() {
    let (rec, r) = run("rain_202611261700", |ctx| quick::rain(ctx, &root()));
    let mut v = r.unwrap();
    assert_eq!(v.len(), 1, "실측 기본은 시군별 표 한 장");
    check_png("rain", "실측", v.remove(0), &rec);
}

#[test]
fn forecast() {
    let (rec, r) = run("forecast_202611261700", |ctx| {
        quick::forecast(ctx, &root(), 3)
    });
    check_png("forecast", "예측", r.unwrap(), &rec);
}

#[test]
fn gif() {
    use image::AnimationDecoder;
    let (rec, r) = run("gif_202611261700", |ctx| quick::gif(ctx, &root()));
    let (rn, rs) = r.unwrap();
    let (pn, py) = file(&rec);
    let frames = |b: &[u8]| -> Vec<(u32, u32, u32, image::RgbaImage)> {
        image::codecs::gif::GifDecoder::new(std::io::Cursor::new(b.to_vec()))
            .unwrap()
            .into_frames()
            .collect_frames()
            .unwrap()
            .into_iter()
            .map(|f| {
                let (n, d) = f.delay().numer_denom_ms();
                let im = f.into_buffer();
                (im.width(), im.height(), n / d, im)
            })
            .collect()
    };
    let (fp, fr) = (frames(&py), frames(&rs));
    let d = root().join("target/pics");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("gif.rs.gif"), &rs).unwrap();
    fr[0].3.save(d.join("gif.rs.f0.png")).unwrap();
    fr[fr.len() - 1].3.save(d.join("gif.rs.f5.png")).unwrap();
    let meta = |v: &Vec<(u32, u32, u32, image::RgbaImage)>| {
        v.iter().map(|x| (x.0, x.1, x.2)).collect::<Vec<_>>()
    };
    println!("  파이썬 {pn} {:?}\n  Rust {rn} {:?}", meta(&fp), meta(&fr));
    assert_eq!(rn, pn);
    assert_eq!(meta(&fr), meta(&fp), "움짤 장 수 · 크기 · 머무는 시간");
}

#[test]
fn combo() {
    let (rec, r) = run("combo_202611261700", |ctx| {
        quick::combo(ctx, &root(), &quick::ComboArgs::default())
    });
    let v = r.unwrap();
    assert_eq!(v.len(), 1, "종합 한 장");
    check_png("combo", "종합", v.into_iter().next().unwrap(), &rec);
}

/// 종합 2장 · 단위(시군별 N개소 · 다우지점 순위) — 같은 녹화로 끝까지 그린다. 비 없는 시각('전부 · 0mm')이라 한 장에 다 들어간다 —
/// 장 수는 고른 수 이하, 모두 휴대폰 화면 크기 · 이름이 다르다. 2장 나누기 자체는 quick.rs `split_pages` 가 본다
#[test]
fn combo_units_pages() {
    for unit in ["sigun", "sigun_daw", "daw"] {
        for pages in [1, 2] {
            let a = quick::ComboArgs {
                unit: unit.into(),
                scope: "all".into(),
                wet_mm: 0.0,
                daw_n: 0,
                per_sigun: 3,
                pages,
                ..Default::default()
            };
            let (_, r) = run("combo_202611261700", |ctx| quick::combo(ctx, &root(), &a));
            let v = r.unwrap_or_else(|e| panic!("{unit} {pages}장: {e}"));
            assert!(
                (1..=pages as usize).contains(&v.len()),
                "{unit} {pages}장 → {}장",
                v.len()
            );
            for (n, png) in &v {
                assert_eq!(size(png), (1080, 2340), "{unit} {pages}장 {n}");
            }
            let mut names: Vec<&String> = v.iter().map(|x| &x.0).collect();
            names.dedup();
            assert_eq!(names.len(), v.len(), "{unit}: 이름이 겹침");
            println!(
                "  {unit} {pages}장 → {:?}",
                v.iter().map(|x| &x.0).collect::<Vec<_>>()
            );
        }
    }
}
