//! 보고서 서버(report.gisang.day — 언레이드 파이썬 서버판) 부르기. 1단계는 보고서를 전부 여기에 맡긴다.
//!
//! `POST /api/run/<작업>`(본문 JSON = 인자, 인증 `Authorization: Bearer <WEATHER_SERVER_TOKEN>`) →
//! `{ok, names, files: ["/files/<이름>"], took, base, basis, warn, log}` → `/files/<이름>` 을 받아 output/ 에 둔다.
//! ⚠️ 서버 `/api/run` 꼴을 바꾸면 여기도(docs/Rust 리빌드 계획.md '서버는').

use crate::home;
use serde_json::{Value, json};
use std::time::Duration;

pub fn client(timeout_s: u64) -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_s))
        .user_agent(concat!("JaenanGisang/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("http client")
}

fn auth(rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    let t = home::key("WEATHER_SERVER_TOKEN");
    if t.is_empty() { rb } else { rb.bearer_auth(t) }
}

/// GET 주소 → JSON(실패면 Err 글)
pub async fn get_json(path: &str, timeout_s: u64) -> Result<Value, String> {
    let r = auth(client(timeout_s).get(format!("{}{}", home::server_url(), path)))
        .send()
        .await
        .map_err(|e| format!("서버에 닿지 않음 — {}", short(&e)))?;
    let st = r.status();
    let v: Value = r
        .json()
        .await
        .map_err(|e| format!("서버 답을 못 읽음 — {}", short(&e)))?;
    if !st.is_success() && v.get("ok") != Some(&json!(true)) {
        return Err(v["error"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| format!("서버 {st}")));
    }
    Ok(v)
}

/// POST 주소 · JSON 본문 → JSON(실패면 Err 글)
pub async fn post_json(path: &str, body: &Value, timeout_s: u64) -> Result<Value, String> {
    let r = auth(client(timeout_s).post(format!("{}{}", home::server_url(), path)))
        .json(body)
        .send()
        .await
        .map_err(|e| format!("서버에 닿지 않음 — {}", short(&e)))?;
    let st = r.status();
    let v: Value = r
        .json()
        .await
        .map_err(|e| format!("서버 답을 못 읽음 — {}", short(&e)))?;
    if !st.is_success() || v.get("ok") != Some(&json!(true)) {
        return Err(v["error"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| format!("서버 {st}")));
    }
    Ok(v)
}

/// POST 주소 · JSON 본문 → (상태 번호, JSON) — 409 같은 답도 그대로(닿지 않을 때만 Err)
pub async fn post_raw(path: &str, body: &Value, timeout_s: u64) -> Result<(u16, Value), String> {
    let r = auth(client(timeout_s).post(format!("{}{}", home::server_url(), path)))
        .json(body)
        .send()
        .await
        .map_err(|e| format!("서버에 닿지 않음 — {}", short(&e)))?;
    let st = r.status().as_u16();
    let v: Value = r
        .json()
        .await
        .map_err(|e| format!("서버 답을 못 읽음 — {}", short(&e)))?;
    Ok((st, v))
}

/// GET 주소 → (상태 번호, JSON) — 404 같은 답도 그대로(닿지 않을 때만 Err)
pub async fn get_raw(path: &str, timeout_s: u64) -> Result<(u16, Value), String> {
    let r = auth(client(timeout_s).get(format!("{}{}", home::server_url(), path)))
        .send()
        .await
        .map_err(|e| format!("서버에 닿지 않음 — {}", short(&e)))?;
    let st = r.status().as_u16();
    let v: Value = r
        .json()
        .await
        .map_err(|e| format!("서버 답을 못 읽음 — {}", short(&e)))?;
    Ok((st, v))
}

/// 서버 상태(/health) — (닿나, 걸린 초)
pub async fn health() -> (bool, f64) {
    let t0 = std::time::Instant::now();
    let ok = client(8)
        .get(format!("{}/health", home::server_url()))
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false);
    (ok, (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0)
}

/// 작업 하나를 서버에서 만든다 → 서버 답(그대로)
pub async fn run(job: &str, args: &Value, mut on_wait: impl FnMut(u32)) -> Result<Value, String> {
    // 바깥 주소(report.gisang.day)는 Cloudflare 를 거친다 — 100초 안에 답이 없으면 524 로 끊는다.
    // 서버는 그 뒤에도 계속 만들고, 같은 인자로 다시 부르면 만드는 중인 것에 붙거나(_도는중) 다 된 것을 캐시로 준다 → 기다렸다 다시.
    let mut tries = 0;
    let (st, body) = loop {
        let r = auth(client(20 * 60).post(format!("{}/api/run/{job}", home::server_url())))
            .json(args)
            .send()
            .await
            .map_err(|e| format!("서버에 닿지 않음 — {}", short(&e)))?;
        let st = r.status();
        if st.as_u16() == 524 && tries < 12 {
            tries += 1;
            on_wait(tries);
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        }
        break (st, r.bytes().await.map_err(|e| short(&e))?);
    };
    let Ok(v) = serde_json::from_slice::<Value>(&body) else {
        // 서버가 '만든 파일 없음'을 502 로 답하면 Cloudflare 가 본문을 제 오류 글('error code: 502')로 바꾼다
        return Err(match st.as_u16() {
            502 => "서버가 만든 파일이 없습니다 — 만들 것이 없었거나(예: 발효 중인 특보가 없으면 특보이미지는 안 만듦) 서버에서 실패. 서버 로그를 보세요".into(),
            524 => "서버가 너무 오래 걸립니다(Cloudflare 100초 × 여러 번) — 잠시 뒤 다시 누르면 다 된 것을 바로 받습니다".into(),
            _ => format!("서버 답을 못 읽음({st})"),
        });
    };
    if st == reqwest::StatusCode::UNAUTHORIZED {
        return Err("서버 토큰이 없거나 틀렸습니다 — api_keys.txt 의 WEATHER_SERVER_TOKEN".into());
    }
    if v.get("waiting") == Some(&json!(true)) {
        return Err(format!(
            "아직 발표 전 — {}",
            v["status"].as_str().unwrap_or("")
        ));
    }
    if v.get("ok") != Some(&json!(true)) {
        return Err(v["error"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| format!("서버가 만들지 못했습니다({st})")));
    }
    Ok(v)
}

/// 서버 파일(/files/…)을 받아 바이트로
pub async fn download(url_path: &str) -> Result<Vec<u8>, String> {
    let r = auth(client(5 * 60).get(format!("{}{}", home::server_url(), url_path)))
        .send()
        .await
        .map_err(|e| format!("파일을 못 받음 — {}", short(&e)))?;
    if !r.status().is_success() {
        return Err(format!("파일을 못 받음 — {}", r.status()));
    }
    r.bytes().await.map(|b| b.to_vec()).map_err(|e| short(&e))
}

/// 오류 글 — 주소의 토큰이 새지 않게 줄인다
fn short(e: &reqwest::Error) -> String {
    let mut s = e.to_string();
    if let Some(u) = e.url() {
        s = s.replace(u.as_str(), "(주소)");
    }
    s.chars().take(160).collect()
}
