//! 오른쪽 칸 특보 목록 — 받기만 여기, 읽기(경남 구역 · 시군 롤업 · 상향 예고 복원)는 `jaenan_core::alerts`.
//!
//! - 받는 길은 `crate::kma::get`(기상 서버 중계 · 기상청 직접, 설정 '데이터 받는 곳')

use jaenan_core::alerts::{data_lines, items, pending, restore};
use serde_json::{Value, json};

async fn fetch_via(tm: &str) -> Result<String, String> {
    let url = format!(
        "{}/api/typ01/url/wrn_now_data.php?fe=f&tm={tm}&disp=0&help=0&authKey=",
        jaenan_core::kma::HOST
    );
    crate::kma::get(&url)
        .await
        .map(|b| jaenan_core::kma::text(&b))
}

/// 경남 특보 목록 — webui Api.alerts(tm) 와 같은 답 {ok, items} · 못 받으면 {ok: false, items: [], err}
pub async fn list(tm: &str) -> Value {
    let tm: String = tm.chars().filter(|c| c.is_ascii_digit()).take(12).collect();
    let text = match fetch_via(&tm).await {
        Ok(t) => t,
        Err(e) => {
            return json!({"ok": false, "items": [], "err": e.chars().take(120).collect::<String>()});
        }
    };
    let mut lines = data_lines(&text);
    let base = if tm.is_empty() {
        chrono::Local::now().format("%Y%m%d%H%M").to_string()
    } else {
        tm.clone()
    };
    for (before, keys) in pending(&lines, &base) {
        if let Ok(t) = fetch_via(&before).await {
            let add = restore(&data_lines(&t), &keys, &base);
            lines.extend(add);
        }
    }
    json!({"ok": true, "items": items(&lines)})
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 실제로 받아 보기 — `ALERT_LIVE=<tm 또는 now> cargo test -p jaenan-app live_fetch -- --nocapture`
    #[test]
    fn live_fetch() {
        let Ok(tm) = std::env::var("ALERT_LIVE") else {
            return;
        };
        let tm = if tm == "now" { String::new() } else { tm };
        let r = tauri::async_runtime::block_on(list(&tm));
        println!("LIVE {tm}: {r}");
    }
}
