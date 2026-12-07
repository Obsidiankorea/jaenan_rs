//! 4단계 기준 시험 — 특보 지도 모자이크(서버판 작업 'alert' 녹화)를 재생해 Rust 가 같은 크기 · 같은 차림의 PNG 를 만드는지.
//! 그림 속은 눈으로 — target/pics/alert_mosaic.rs.png 와 .py.png 를 나란히.
//!
//!   cargo test -p jaenan-reports --test golden_pics_alert -- --nocapture

use base64::Engine;
use jaenan_core::{Ctx, Fetch, Kind};
use jaenan_reports::alert_img;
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

#[test]
fn alert_mosaic() {
    let name = "alert_202611261700";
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
    // 녹화 인자: wrn=R,W,C,D · include_empty(발효 없는 종류도 그린다). 서버는 'alert' 에 tm 을 넘기지 않아 '지금' 기준
    let a = alert_img::AlertImgArgs {
        wrn: "R,W,C,D".split(',').map(String::from).collect(),
        only_active: false,
        ..Default::default()
    };
    let mut log = vec![];
    let m = alert_img::make(&mut ctx, &a, &mut log)
        .unwrap()
        .expect("그림");
    drop(ctx);
    println!(
        "== {name}: 녹화에 없는 주소 {:?}\n{}",
        f.missed,
        log.join("\n")
    );
    let (pname, pb) = rec["files"].as_object().unwrap().iter().next().unwrap();
    let py = base64::engine::general_purpose::STANDARD
        .decode(pb.as_str().unwrap())
        .unwrap();
    let dir = root().join("target/pics");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("alert_mosaic.rs.png"), &m.png).unwrap();
    std::fs::write(dir.join("alert_mosaic.py.png"), &py).unwrap();
    let (gw, gh) = image::load_from_memory(&m.png)
        .unwrap()
        .to_rgb8()
        .dimensions();
    let (pw, ph) = image::load_from_memory(&py).unwrap().to_rgb8().dimensions();
    println!("  파이썬 {pname} {pw}x{ph} · Rust {} {gw}x{gh}", m.name);
    assert_eq!((gw, gh), (pw, ph), "그림 크기가 다르다");
    assert_eq!(&m.name, pname, "파일 이름이 다르다");
    assert!(f.missed.is_empty(), "녹화에 없는 주소를 불렀다");
}

#[test]
fn region_lines_pending() {
    use alert_img::{AlertImgArgs, Style};
    // 호우주의보 — 창원 · 산청 셋(발효 중) + 김해(내일 발효 예정)
    let mut al = alert_img::Alerts::new();
    let mut a = alert_img::Alert::default();
    for (r, ef) in [
        ("창원", "202611261500"),
        ("산청북부", "202611261500"),
        ("산청서남부", "202611261500"),
        ("산청동남부", "202611261500"),
        ("김해", "202611271100"),
    ] {
        a.detail.insert(r.into());
        a.meta.insert(
            r.into(),
            alert_img::Meta {
                tm_fc: "202611261400".into(),
                tm_ef: ef.into(),
                cmd: "발표".into(),
            },
        );
    }
    al.push(("호우주의".into(), a));
    let lines = alert_img::region_lines("R", &al, &AlertImgArgs::default(), "202611261730");
    let txt: Vec<String> = lines
        .iter()
        .map(|l| l.iter().map(|x| x.0.as_str()).collect())
        .collect();
    assert_eq!(
        txt,
        vec![
            "[주의보] (발표 11/26 14시 / 발효 11/26 15시)",
            "<2개시군 4개소> 창원, 산청",
            "*발효예정 11/27 11시~ 김해"
        ]
    );
    assert_eq!(lines[2][0].1, Style::PendMark);
    let lines = alert_img::region_lines("W", &al, &AlertImgArgs::default(), "202611261730");
    assert_eq!(lines[0][0].0, "(경남 발효 특보 없음)");
}
