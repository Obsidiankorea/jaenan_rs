//! 오른쪽 칸 특보 목록 — 읽기 · 목록 꼴은 `jaenan_ui::alerts`(웹 입구와 같은 한 벌), 받기만 여기.
//!
//! - 받는 길은 `crate::kma::get`(기상 서버 중계 · 기상청 직접, 설정 '데이터 받는 곳')

use serde_json::Value;

/// 경남 특보 목록 — webui Api.alerts(tm) 와 같은 답 {ok, items} · 못 받으면 {ok: false, items: [], err}
pub async fn list(tm: &str) -> Value {
    jaenan_ui::alerts(tm, |url| async move {
        crate::kma::get(&url)
            .await
            .map(|b| jaenan_core::kma::text(&b))
    })
    .await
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
