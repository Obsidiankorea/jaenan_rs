//! 보고서 단계 — 보고서 코드가 `step("특보 이력")` 으로 지금 하는 일을 알린다. 받는 쪽(서버 진행 · PC 앱 로그)은
//! 그 스레드에 [`watch`] 로 걸어 둔 함수 — 단계마다 걸린 시간 · 멈춘 단계 이름을 보인다.
//!
//! 보고서는 스레드 하나에서 처음부터 끝까지 만든다(서버 `spawn_blocking` · 앱 일꾼) — 그래서 스레드 지역 값.
//! 걸어 둔 것이 없으면 아무 일도 하지 않는다(시험 · 다른 길).

use std::cell::RefCell;

type Hook = Box<dyn FnMut(&str)>;

thread_local! {
    static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
}

/// 이 스레드의 단계 알림을 `f` 로 — [`Watch`] 가 사라지면 풀린다
pub fn watch(f: impl FnMut(&str) + 'static) -> Watch {
    HOOK.with(|h| *h.borrow_mut() = Some(Box::new(f)));
    Watch(())
}

/// [`watch`] 가 돌려주는 것 — 버리면 걸어 둔 함수를 푼다(같은 일꾼 스레드의 다음 작업에 남지 않게)
#[must_use]
pub struct Watch(());
impl Drop for Watch {
    fn drop(&mut self) {
        HOOK.with(|h| h.borrow_mut().take());
    }
}

/// 새 단계 시작 — 앞 단계는 여기서 끝난 것으로 본다
pub fn step(name: &str) {
    HOOK.with(|h| {
        // 받는 함수 안에서 다시 step 을 불러도(빌린 채) 멈추지 않게 — 그때는 버린다
        if let Ok(mut h) = h.try_borrow_mut()
            && let Some(f) = h.as_mut()
        {
            f(name)
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn hook_and_release() {
        step("걸린 것 없음"); // 아무 일 없음
        let got = Arc::new(Mutex::new(vec![]));
        let g = got.clone();
        {
            let _w = watch(move |s| g.lock().unwrap().push(s.to_string()));
            step("특보 이력");
            step("강수 표");
        }
        step("푼 뒤");
        assert_eq!(*got.lock().unwrap(), vec!["특보 이력", "강수 표"]);
    }
}
