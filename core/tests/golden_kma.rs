//! 2단계 기준 시험 — 녹화한 기상청 응답(fixtures/kma_rec_*.json.gz, tests/kma_replay.py)을 주소로 돌려주고,
//! Rust 가 낸 칸 값이 파이썬이 그 녹화 때 낸 칸 값(golden 값)과 같은지 칸마다 본다.
//!
//!   cargo test -p jaenan-core --test golden_kma -- --nocapture     # 칸마다 맞음/틀림 보기
//!
//! 아직 옮기지 않은 칸은 '빠짐'으로 센다. MIN_SAME 은 지금까지 맞춘 칸 수 — 옮길수록 올린다(내려가면 실패 = 되돌아감).

use base64::Engine;
use jaenan_core::{Ctx, Fetch, Kind, Opts, values};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;

/// 파이썬 기준 값이 쓸모없는 칸 — 일일상황보고의 '+0오전최저최고' 는 서식에 없는 칸인데, 녹화가 기상상황보고 다음에 kp 를
/// reload 해서 앞 실행의 전역 값이 남은 것(reload 는 모듈 전역을 지우지 않는다). 문서에는 안 들어간다.
const IGNORE: [(&str, &str); 1] = [("일일상황보고", "+0오전최저최고")];

const MIN_SAME: [(&str, usize); 2] = [("기상상황보고", 122), ("일일상황보고", 122)];

struct Replay {
    http: HashMap<String, Vec<Value>>,
    missed: Vec<String>,
}

impl Fetch for Replay {
    fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
        let Some(q) = self.http.get_mut(url) else {
            self.missed.push(url.to_string());
            return Err(format!("녹화에 없는 주소: {url}"));
        };
        // 파이썬 replay 와 같다 — 여럿이면 차례로 꺼내고 마지막 하나는 남긴다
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

fn recordings() -> Vec<(String, Value)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures");
    let mut out = vec![];
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with("kma_rec_") && n.ends_with(".json.gz") {
            let mut s = String::new();
            flate2::read::GzDecoder::new(std::fs::File::open(e.path()).unwrap())
                .read_to_string(&mut s)
                .unwrap();
            out.push((n, serde_json::from_str(&s).unwrap()));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[test]
fn values_match_python() {
    let recs = recordings();
    assert!(!recs.is_empty(), "녹화본이 없다");
    let mut report = vec![];
    for (name, rec) in &recs {
        for (kind, min) in [(Kind::Weather, MIN_SAME[0].1), (Kind::Daily, MIN_SAME[1].1)] {
            let want = rec["golden"][kind.name()]["값"].as_object().unwrap();
            let http: HashMap<String, Vec<Value>> = rec["http"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
                .collect();
            let mut f = Replay {
                http,
                missed: vec![],
            };
            let now = chrono::NaiveDateTime::parse_from_str(
                rec["now"].as_str().unwrap(),
                "%Y-%m-%dT%H:%M:%S",
            )
            .unwrap();
            let mut ctx = Ctx {
                tm: rec["tm"].as_str().unwrap().to_string(),
                now,
                kind,
                fetch: &mut f,
            };
            let got = values(&mut ctx, &Opts::default());
            let (mut same, mut diff, mut miss) = (0, vec![], vec![]);
            for (k, w) in want {
                if IGNORE.contains(&(kind.name(), k.as_str())) {
                    continue;
                }
                let w = w.as_str().unwrap_or("");
                // 중기 예보 강수(+4~+10 g)는 개편(2026-12) 뒤 강수가능성 낱말 — 녹화 때 파이썬 값(%)도 같은 낱말로 바꿔 견준다
                let is_mid_g = k
                    .strip_prefix('+')
                    .and_then(|x| x.split_once('g'))
                    .is_some_and(|(n, _)| n.parse::<i64>().is_ok_and(|n| (4..=10).contains(&n)));
                let w_mid;
                let w = if is_mid_g && w != "none" {
                    w_mid = jaenan_core::mid::rpos_grade(w);
                    w_mid.as_str()
                } else {
                    w
                };
                match got.get(k) {
                    Some(g) if g == w => same += 1,
                    Some(g) => diff.push(format!("  ✗ {k}: 파이썬 {w:?} · Rust {g:?}")),
                    None => miss.push(k.clone()),
                }
            }
            println!(
                "== {name} {} — 같음 {same} / {} · 틀림 {} · 빠짐 {}",
                kind.name(),
                want.len(),
                diff.len(),
                miss.len()
            );
            for d in &diff {
                println!("{d}");
            }
            if !miss.is_empty() {
                println!("  빠짐: {}", miss.join(" "));
            }
            if !f.missed.is_empty() {
                println!("  녹화에 없는 주소: {:?}", f.missed);
            }
            report.push((kind.name(), same, diff.len(), min));
        }
    }
    for (k, same, ndiff, min) in report {
        assert_eq!(ndiff, 0, "{k}: 파이썬과 다른 칸이 있다(위 ✗)");
        assert!(
            same >= min,
            "{k}: 맞춘 칸이 {same} — 전에는 {min} 까지 맞았다"
        );
    }
}
