//! 4단계 기준 시험 — 태풍 4기관 브리핑(HTML). 서버판 녹화(fixtures/jobs/typhoon_brief_202608011200.json.gz, FORCE_TYP=13)를
//! 재생해 Rust 가 만든 HTML 의 자료(brief-data JSON)를 파이썬 것과 견준다. 바탕도(JPEG)는 바이트를 보지 않는다.
//! 바탕도 주소(WMS)의 BBOX 끝자리는 맥 · 리눅스 부동소수 차이로 다를 수 있어 WIDTH · HEIGHT 까지만 맞으면 그 그림을 준다.
//!
//!   cargo test -p jaenan-reports --test golden_pics_brief -- --nocapture

use base64::Engine;
use jaenan_core::{Ctx, Fetch, Kind};
use jaenan_reports::{typhoon::TyphoonArgs, typhoon_brief};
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
        let cut = |u: &str| u.split("&BBOX=").next().unwrap_or(u).to_string();
        let key = if self.http.contains_key(url) {
            Some(url.to_string())
        } else if url.contains("typgis") {
            self.http.keys().find(|k| cut(k) == cut(url)).cloned()
        } else {
            None
        };
        let Some(q) = key.and_then(|k| self.http.get_mut(&k)) else {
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

fn brief_json(html: &str) -> Value {
    let key = "type=\"application/json\" id=\"brief-data\">";
    let a = html.find(key).unwrap() + key.len();
    let b = html[a..].find("</script>").unwrap() + a;
    serde_json::from_str(&html[a..b].replace("<\\/", "</")).unwrap()
}

/// 값 견주기 — 숫자는 0.15 안(픽셀 좌표 소수 한 자리 끝자리), 나머지는 같게. 다른 곳을 path 로 모은다
fn diff(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                if k == "base" {
                    continue;
                }
                diff(
                    x.get(k).unwrap_or(&Value::Null),
                    y.get(k).unwrap_or(&Value::Null),
                    &format!("{path}.{k}"),
                    out,
                );
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                out.push(format!(
                    "{path}: 길이 파이썬 {} · Rust {}",
                    x.len(),
                    y.len()
                ));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                diff(p, q, &format!("{path}[{i}]"), out);
            }
        }
        (Value::Number(p), Value::Number(q)) => {
            let (p, q) = (p.as_f64().unwrap(), q.as_f64().unwrap());
            if (p - q).abs() > 0.15 {
                out.push(format!("{path}: 파이썬 {p} · Rust {q}"));
            }
        }
        _ if a != b => out.push(format!("{path}: 파이썬 {a} · Rust {b}")),
        _ => {}
    }
}

#[test]
fn typhoon_brief() {
    let rec = load("typhoon_brief_202608011200");
    let want_b64 = rec["files"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    let want_html = String::from_utf8(
        base64::engine::general_purpose::STANDARD
            .decode(want_b64)
            .unwrap(),
    )
    .unwrap();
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
    let html = typhoon_brief::make(
        &mut ctx,
        &root(),
        &TyphoonArgs {
            title: None,
            typ: Some(13),
            any_state: true,
        },
    )
    .unwrap();
    drop(ctx);
    let out = root().join("target/pics/typhoon_brief.rs.html");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    std::fs::write(&out, &html).unwrap();
    println!("== typhoon_brief: 녹화에 없는 주소 {:?}", f.missed);
    let (w, g) = (brief_json(&want_html), brief_json(&html));
    let mut bad = vec![];
    diff(&w, &g, "", &mut bad);
    for b in bad.iter().take(30) {
        println!("  ✗ {b}");
    }
    // 페이지 틀(자료 밖)은 글자까지 같아야 한다
    let strip = |h: &str| {
        let a = h.find("<script type=\"application/json\"").unwrap();
        let b = h[a..].find("</script>\n").unwrap() + a + "</script>\n".len();
        format!("{}{}", &h[..a], &h[b..])
    };
    let same_page = strip(&want_html) == strip(&html);
    println!(
        "  자료 칸 {} · 다른 곳 {} · 페이지 틀 {}",
        w.as_object().unwrap().len(),
        bad.len(),
        if same_page { "같음" } else { "다름" }
    );
    assert!(
        bad.is_empty() && same_page,
        "파이썬 서버판과 다른 곳이 있다(위 ✗)"
    );
}

#[test]
fn sample() {
    let html = typhoon_brief::brief_sample(&root()).unwrap();
    let j = brief_json(&html);
    assert_eq!(j["sample"], Value::Bool(true), "샘플 자료는 sample: true");
}
