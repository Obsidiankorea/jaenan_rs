//! 윈도가 아닌 곳 — 모든 함수가 '윈도우 전용' 오류만 돌려준다(서버 · CI 에 영향 없게)

use crate::{Error, Result, Value};

pub fn installed() -> bool {
    false
}

pub fn hwp_pids() -> Vec<u32> {
    vec![]
}

pub fn kill_pid(_pid: u32) -> bool {
    false
}

pub struct Hwp(());

impl Hwp {
    pub fn pids(&self) -> &[u32] {
        &[]
    }
    pub fn start(_visible: bool) -> Result<Hwp> {
        Err(Error::Unsupported)
    }
    pub fn register_module(&self, _kind: &str, _name: &str) -> Result<bool> {
        Err(Error::Unsupported)
    }
    pub fn set_message_box_mode(&self, _mode: i32) -> Result<()> {
        Err(Error::Unsupported)
    }
    pub fn open(&self, _path: &str, _fmt: &str, _arg: &str) -> Result<bool> {
        Err(Error::Unsupported)
    }
    pub fn run(&self, _action: &str) -> Result<bool> {
        Err(Error::Unsupported)
    }
    pub fn action(&self, _action: &str, _set: &str, _items: &[(&str, Value)]) -> Result<bool> {
        Err(Error::Unsupported)
    }
    pub fn field_list(&self) -> Result<String> {
        Err(Error::Unsupported)
    }
    pub fn move_to_field(&self, _name: &str, _start: bool, _select: bool) -> Result<bool> {
        Err(Error::Unsupported)
    }
    pub fn selected_text(&self) -> Result<String> {
        Err(Error::Unsupported)
    }
    pub fn save_as(&self, _path: &str, _fmt: &str, _arg: &str) -> Result<bool> {
        Err(Error::Unsupported)
    }
    pub fn page_count(&self) -> Result<i32> {
        Err(Error::Unsupported)
    }
    pub fn version(&self) -> Result<String> {
        Err(Error::Unsupported)
    }
    pub fn quit(self) -> Result<()> {
        Err(Error::Unsupported)
    }
}
