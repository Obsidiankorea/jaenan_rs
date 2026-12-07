//! 동시에 만들기 — 보고서를 몇 개까지 같이 만드나. 보고서 서버(`gn-report-server` 줄)와 PC 앱(`jaenan-app` 실행)이 같이 쓴다.
//!
//! - 설정 열쇠 [`PREF_KEY`](`main_prefs.json` · 서버는 `launcher_prefs.json`), 환경변수 [`ENV_KEY`] 가 이긴다. 1 = 하나씩 ~ [`MAX`].
//! - 기본: 서버 3(옛 `REPORT_WORKERS`), PC 1(예전처럼 하나씩 — 한글 · 행망 PC 가 버거울 수 있다).
//! - 메모리: 보고서 하나에 [`PER_JOB_MB`] 를 잡고, 컨테이너(cgroup) 메모리 한도로 나눈 수를 넘지 않는다(`--memory 6g` → 6, `2g` → 2).
//! - [`Gate`] — 런타임에 매이지 않는 작은 비동기 문(도는 수 < 한도면 들어간다). 한도는 도는 중에도 바꿀 수 있다(줄이면 끝나는 대로 줄어든다).

use serde_json::{Map, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

pub const PREF_KEY: &str = "report_parallel";
pub const ENV_KEY: &str = "GN_REPORT_PARALLEL";
pub const MAX: usize = 6;
/// 보고서 하나가 잡을 수 있는 메모리(어림 — HWP 서식 · 그림 몇 장 · 받은 자료). 메모리 한도를 이것으로 나눠 동시 수를 막는다
pub const PER_JOB_MB: u64 = 800;

/// 설정 값 → 1..=MAX(숫자 · 숫자 글자)
pub fn parse(v: &Value) -> Option<usize> {
    let n = v
        .as_u64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))?;
    Some((n as usize).clamp(1, MAX))
}

/// 메모리로 막는 수 — cgroup 한도(v2 `memory.max`, v1 `memory.limit_in_bytes`)가 있으면 그것 / [`PER_JOB_MB`], 없으면 MAX
pub fn mem_cap() -> usize {
    let read = |p: &str| {
        std::fs::read_to_string(p)
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
    };
    let lim = read("/sys/fs/cgroup/memory.max")
        .or_else(|| read("/sys/fs/cgroup/memory/memory.limit_in_bytes"))
        .filter(|b| *b < (1 << 60)); // v1 은 한도 없음을 아주 큰 수로 적는다
    cap_for(lim)
}

pub fn cap_for(limit_bytes: Option<u64>) -> usize {
    match limit_bytes {
        Some(b) => ((b / (PER_JOB_MB << 20)) as usize).clamp(1, MAX),
        None => MAX,
    }
}

/// (고른 수, 어디서: env · file · default) — 메모리 한도는 [`effective`] 에서
pub fn resolve(env: Option<&str>, p: &Map<String, Value>, default: usize) -> (usize, &'static str) {
    if let Some(n) = env.and_then(|e| parse(&Value::String(e.into()))) {
        return (n, "env");
    }
    if let Some(n) = p.get(PREF_KEY).and_then(parse) {
        return (n, "file");
    }
    (default.clamp(1, MAX), "default")
}

/// 실제로 쓸 수 — 고른 수와 메모리 한도 중 작은 것
pub fn effective(chosen: usize, cap: usize) -> usize {
    chosen.min(cap).clamp(1, MAX)
}

/// 동시에 도는 수를 막는 문
pub struct Gate {
    m: Mutex<GateIn>,
}

struct GateIn {
    limit: usize,
    running: usize,
    waiting: Vec<Waker>,
}

impl Gate {
    pub fn new(limit: usize) -> Self {
        Gate {
            m: Mutex::new(GateIn {
                limit: limit.max(1),
                running: 0,
                waiting: vec![],
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, GateIn> {
        self.m.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn limit(&self) -> usize {
        self.lock().limit
    }

    pub fn running(&self) -> usize {
        self.lock().running
    }

    /// 한도 바꾸기 — 늘리면 기다리던 것이 바로 들어온다
    pub fn set_limit(&self, n: usize) {
        let mut g = self.lock();
        g.limit = n.max(1);
        for w in g.waiting.drain(..) {
            w.wake();
        }
    }

    /// 들어가기 — 나올 때(돌려받은 것을 버릴 때) 자리를 내준다
    pub fn enter(&self) -> Enter<'_> {
        Enter { gate: self }
    }
}

pub struct Enter<'a> {
    gate: &'a Gate,
}

impl<'a> Future for Enter<'a> {
    type Output = Pass<'a>;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Pass<'a>> {
        let mut g = self.gate.lock();
        if g.running < g.limit {
            g.running += 1;
            return Poll::Ready(Pass { gate: self.gate });
        }
        g.waiting.push(cx.waker().clone());
        Poll::Pending
    }
}

/// 들어간 자리 — 버리면 나온다
pub struct Pass<'a> {
    gate: &'a Gate,
}

impl Drop for Pass<'_> {
    fn drop(&mut self) {
        let mut g = self.gate.lock();
        g.running -= 1;
        for w in g.waiting.drain(..) {
            w.wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn settings() {
        let p = |v: Value| v.as_object().cloned().unwrap();
        assert_eq!(resolve(None, &p(json!({})), 3), (3, "default"));
        assert_eq!(
            resolve(None, &p(json!({"report_parallel": "2"})), 3),
            (2, "file")
        );
        assert_eq!(
            resolve(Some("9"), &p(json!({"report_parallel": 2})), 3),
            (MAX, "env")
        );
        assert_eq!(
            resolve(Some("x"), &p(json!({"report_parallel": 0})), 1),
            (1, "file")
        );
        assert_eq!(cap_for(Some(6 << 30)), 6);
        assert_eq!(cap_for(Some(2 << 30)), 2);
        assert_eq!(cap_for(Some(100 << 20)), 1);
        assert_eq!(effective(4, cap_for(Some(2 << 30))), 2);
    }
}
