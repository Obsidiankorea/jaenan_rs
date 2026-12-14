//! 한글 조판 확장 — 한글(한컴오피스)이 깔린 윈도 PC 에서 COM 으로 한글을 조종한다.
//!
//! - 윈도: `HWPFrame.HwpObject` 를 IDispatch 늦은 바인딩으로 부른다
//!   (CLSIDFromProgID → CoCreateInstance(CLSCTX_LOCAL_SERVER) → GetIDsOfNames/Invoke).
//!   한글은 따로 도는 프로세스(`hwp.exe -Automation`)라 32비트 한글도 64비트 앱에서 부를 수 있다.
//! - 그 밖(리눅스 서버 · CI): 모든 함수가 [`Error::Unsupported`] 를 돌려주는 빈 판.
//!
//! 한 [`Hwp`] 는 만든 스레드에서만 쓴다(COM STA). 앱은 이 일을 따로 띄운 일꾼 프로세스에서 돌린다 —
//! 한글이 멈춰도 앱 본체가 멈추지 않게.
//!
//! 참고: 한컴 「HwpAutomation」 · 「Action Table」 · 「ParameterSet Table」 문서.

use std::fmt;
use std::path::Path;

pub mod probe;
pub mod tidy;

#[cfg(windows)]
mod win;
#[cfg(windows)]
use win as imp;

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
use stub as imp;

/// 보안 모듈을 등록할 때 쓰는 이름(레지스트리 `HKCU\Software\HNC\HwpAutomation\Modules` 의 값 이름).
/// 한컴 「보안승인모듈」(FilePathCheckerModule.dll)을 이 이름으로 등록해 두면 파일 열기 · 저장 승인 창이 뜨지 않는다.
pub const SECURITY_MODULE: &str = "FilePathCheckerModule";

#[derive(Debug)]
pub enum Error {
    /// 윈도가 아니다
    Unsupported,
    /// 한글이 깔려 있지 않다(ProgID 가 없다)
    NotInstalled,
    /// COM 호출이 실패했다 — 어디서(`what`), 무슨 오류
    Com { what: String, msg: String },
    /// 한글이 false 를 돌려줬다(열기 · 저장 · 액션 실패)
    Failed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unsupported => f.write_str("한글 조판 확장은 윈도우 전용입니다"),
            Error::NotInstalled => f.write_str("한글(HWPFrame.HwpObject)이 설치되어 있지 않습니다"),
            Error::Com { what, msg } => write!(f, "{what}: {msg}"),
            Error::Failed(what) => write!(f, "{what}: 한글이 실패를 돌려줬습니다"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// 저장 형식 — 한글 `SaveAs` 의 format 인자
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Hwp,
    Hwpx,
    Pdf,
}

impl Format {
    pub fn as_hwp_arg(self) -> &'static str {
        match self {
            Format::Hwp => "HWP",
            Format::Hwpx => "HWPX",
            Format::Pdf => "PDF",
        }
    }

    /// 파일 확장자로 고른다(hwp · hwpx · pdf, 대소문자 무관)
    pub fn from_path(p: &Path) -> Option<Format> {
        let ext = p.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "hwp" => Some(Format::Hwp),
            "hwpx" => Some(Format::Hwpx),
            "pdf" => Some(Format::Pdf),
            _ => None,
        }
    }
}

/// 인자 묶음(HParameterSet) 항목 값
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Int(i32),
    Bool(bool),
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::Str(s.to_owned())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::Str(s)
    }
}
impl From<i32> for Value {
    fn from(n: i32) -> Self {
        Value::Int(n)
    }
}
impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

/// 이 PC 에 한글 자동화(ProgID `HWPFrame.HwpObject`)가 등록돼 있나 — 한글을 띄우지는 않는다
pub fn installed() -> bool {
    imp::installed()
}

/// 지금 도는 `Hwp.exe` 의 PID 들(윈도 밖은 빈 목록)
pub fn hwp_pids() -> Vec<u32> {
    imp::hwp_pids()
}

/// 프로세스를 바로 끈다 — 시간이 넘은 일꾼 · 그 일꾼이 띄운 한글 정리용
pub fn kill_pid(pid: u32) -> bool {
    imp::kill_pid(pid)
}

/// 띄운 한글 하나. [`Hwp::quit`] 로 끈다(떨어뜨리면 끄기를 한 번 해 본다).
pub struct Hwp {
    inner: imp::Hwp,
}

impl Hwp {
    /// 한글을 띄운다. `visible` 이면 창을 보인다(기본은 숨김).
    pub fn start(visible: bool) -> Result<Hwp> {
        Ok(Hwp {
            inner: imp::Hwp::start(visible)?,
        })
    }

    /// 이 [`Hwp::start`] 로 새로 뜬 `Hwp.exe` PID — 멈췄을 때 밖에서 끄려고
    pub fn pids(&self) -> &[u32] {
        self.inner.pids()
    }

    /// 보안 모듈 등록 —`RegisterModule("FilePathCheckDLL", SECURITY_MODULE)`.
    /// 한글은 모듈이 없어도 오류 없이 false 를 줄 수 있다 → 그때는 [`Error::Failed`].
    pub fn register_security_module(&self) -> Result<()> {
        if self
            .inner
            .register_module("FilePathCheckDLL", SECURITY_MODULE)?
        {
            Ok(())
        } else {
            Err(Error::Failed("RegisterModule(FilePathCheckDLL)".into()))
        }
    }

    /// 메시지 상자 자동 응답(`SetMessageBoxMode`). [`MSGBOX_AUTO_YES`] 면 확인 · 예를 스스로 누른다.
    pub fn set_message_box_mode(&self, mode: i32) -> Result<()> {
        self.inner.set_message_box_mode(mode)
    }

    /// 파일 열기. 형식은 확장자로(hwp · hwpx), 모르면 한글이 알아서.
    pub fn open(&self, path: &Path) -> Result<()> {
        let fmt = Format::from_path(path)
            .map(Format::as_hwp_arg)
            .unwrap_or("");
        let p = abs(path);
        if self
            .inner
            .open(&p, fmt, "forceopen:true;suspendpassword:true")?
        {
            Ok(())
        } else {
            Err(Error::Failed(format!("열기 {p}")))
        }
    }

    /// 인자 없는 액션 실행(`HAction.Run`) — 예: "MoveDocBegin", "SelectAll"
    pub fn run(&self, action: &str) -> Result<()> {
        if self.inner.run(action)? {
            Ok(())
        } else {
            Err(Error::Failed(format!("액션 {action}")))
        }
    }

    /// 인자 묶음 액션 — `HAction.GetDefault(action, HParameterSet.<set>.HSet)` →
    /// 항목 넣기(`HSet.SetItem`) → `HAction.Execute(action, …HSet)`.
    /// 예: `action("InsertText", "HInsertText", &[("Text", "가나다".into())])`
    pub fn action(&self, action: &str, set: &str, items: &[(&str, Value)]) -> Result<()> {
        if self.inner.action(action, set, items)? {
            Ok(())
        } else {
            Err(Error::Failed(format!("액션 {action}({set})")))
        }
    }

    /// 누름틀 · 셀 필드 이름들 — 같은 이름이 여럿이면 `이름{{n}}`(0부터)
    pub fn field_list(&self) -> Result<Vec<String>> {
        Ok(self
            .inner
            .field_list()?
            .split('\u{2}')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// 누름틀로 캐럿을 옮긴다 — `start` 면 값 처음, 아니면 끝. `select` 면 값 전체를 고른다
    pub fn move_to_field(&self, name: &str, start: bool, select: bool) -> Result<()> {
        if self.inner.move_to_field(name, start, select)? {
            Ok(())
        } else {
            Err(Error::Failed(format!("누름틀 {name}")))
        }
    }

    /// 고른 영역의 글(`GetTextFile` UNICODE saveblock)
    pub fn selected_text(&self) -> Result<String> {
        self.inner.selected_text()
    }

    /// 다른 이름으로 저장. 형식은 `fmt`, 없으면 확장자로(모르면 hwp).
    pub fn save_as(&self, path: &Path, fmt: Option<Format>) -> Result<()> {
        let fmt = fmt
            .or_else(|| Format::from_path(path))
            .unwrap_or(Format::Hwp);
        let p = abs(path);
        if self.inner.save_as(&p, fmt.as_hwp_arg(), "")? {
            Ok(())
        } else {
            Err(Error::Failed(format!("저장 {p}")))
        }
    }

    /// 쪽 수(`PageCount`)
    pub fn page_count(&self) -> Result<i32> {
        self.inner.page_count()
    }

    /// 한글 판(`Version`)
    pub fn version(&self) -> Result<String> {
        self.inner.version()
    }

    /// 문서를 닫지 않고(저장 안 함) 한글을 끈다
    pub fn quit(self) -> Result<()> {
        self.inner.quit()
    }
}

/// `SetMessageBoxMode` 값 — 확인(0x1) · 확인/취소→확인(0x10) · 예/아니오/취소→예(0x1000) · 예/아니오→예(0x10000)
pub const MSGBOX_AUTO_YES: i32 = 0x0001_1011;

/// 한글은 상대 경로를 자기 작업 폴더 기준으로 읽는다 — 늘 절대 경로로 넘긴다
fn abs(p: &Path) -> String {
    let a = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let s = a.to_string_lossy().into_owned();
    // `\\?\` 머리는 한글이 못 읽는다
    s.strip_prefix(r"\\?\").map(str::to_owned).unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_from_extension() {
        assert_eq!(Format::from_path(Path::new("a/b.HWPX")), Some(Format::Hwpx));
        assert_eq!(Format::from_path(Path::new("b.hwp")), Some(Format::Hwp));
        assert_eq!(Format::from_path(Path::new("b.pdf")), Some(Format::Pdf));
        assert_eq!(Format::from_path(Path::new("b.template")), None);
    }

    #[test]
    fn abs_is_absolute_without_verbatim_prefix() {
        let s = abs(Path::new("x.hwp"));
        assert!(Path::new(&s).is_absolute());
        assert!(!s.starts_with(r"\\?\"));
    }

    #[cfg(not(windows))]
    #[test]
    fn stub_says_windows_only() {
        assert!(!installed());
        let e = Hwp::start(false).err().map(|e| e.to_string());
        assert_eq!(e.as_deref(), Some("한글 조판 확장은 윈도우 전용입니다"));
    }

    /// 실제 한글을 띄운다 — 손으로만: `cargo test -p jaenan-hwpauto -- --ignored`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_hwp_start_and_quit() {
        let h = Hwp::start(false).expect("한글 띄우기");
        assert!(!h.version().expect("판").is_empty());
        h.quit().expect("끄기");
    }

    /// 인자 묶음 액션(InsertText · HInsertText)으로 빈 문서에 글을 넣고 hwpx 로 저장 — 손으로만
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_hwp_parameter_set_action() {
        let out = std::env::temp_dir().join(format!("hwpauto_act_{}.hwpx", std::process::id()));
        let h = Hwp::start(false).expect("한글 띄우기");
        h.register_security_module().expect("보안 모듈");
        h.run("MoveDocBegin").expect("액션");
        h.action(
            "InsertText",
            "HInsertText",
            &[("Text", "한글 조판 확장 시험".into())],
        )
        .expect("인자 묶음 액션");
        h.save_as(&out, None).expect("저장");
        h.quit().expect("끄기");
        assert!(std::fs::metadata(&out).expect("저장한 파일").len() > 0);
        let _ = std::fs::remove_file(&out);
    }
}
