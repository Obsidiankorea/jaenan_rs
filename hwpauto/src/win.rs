//! 윈도 — 한컴 COM(`HWPFrame.HwpObject`)을 IDispatch 늦은 바인딩으로 부른다.
//!
//! 이 파일만 `unsafe` 를 쓴다: COM 함수 호출, VARIANT 공용체, DISPPARAMS 포인터. 포인터가 가리키는 값
//! (인자 · 결과 · 이름)은 모두 호출이 끝날 때까지 이 함수의 지역 변수로 살아 있다.
//! windows 0.62 의 `VARIANT` 는 날것의 구조체라 [`Var`] 가 맡아 두고 떨어질 때 `VariantClear` 한다.

use crate::{Error, Result, Value};
use std::mem::ManuallyDrop;
use windows::Win32::Foundation::VARIANT_BOOL;
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CLSIDFromProgID, COINIT_APARTMENTTHREADED, CoCreateInstance,
    CoInitializeEx, CoUninitialize, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET,
    DISPATCH_PROPERTYPUT, DISPPARAMS, EXCEPINFO, IDispatch,
};
use windows::Win32::System::Ole::DISPID_PROPERTYPUT;
use windows::Win32::System::Variant::{
    VAR_CHANGE_FLAGS, VARENUM, VARIANT, VT_BOOL, VT_BSTR, VT_DISPATCH, VT_I4, VT_UNKNOWN,
    VariantChangeType, VariantClear, VariantCopy,
};
use windows::core::{BSTR, GUID, HSTRING, Interface, PCWSTR};

const PROGID: &str = "HWPFrame.HwpObject";
/// LOCALE_USER_DEFAULT
const LCID: u32 = 0x0400;

/// 지금 도는 `Hwp.exe` 의 PID 들(대소문자 무관)
pub fn hwp_pids() -> Vec<u32> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let mut out = vec![];
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return out;
    };
    let mut e = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut more = unsafe { Process32FirstW(snap, &mut e) }.is_ok();
    while more {
        let n = e
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(e.szExeFile.len());
        if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case("hwp.exe") {
            out.push(e.th32ProcessID);
        }
        more = unsafe { Process32NextW(snap, &mut e) }.is_ok();
    }
    let _ = unsafe { CloseHandle(snap) };
    out
}

/// 프로세스 하나를 바로 끈다(멈춘 한글 · 일꾼 정리용)
pub fn kill_pid(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    let Ok(h) = (unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) }) else {
        return false;
    };
    let ok = unsafe { TerminateProcess(h, 1) }.is_ok();
    let _ = unsafe { CloseHandle(h) };
    ok
}

pub fn installed() -> bool {
    // CLSIDFromProgID 는 레지스트리만 본다 — COM 초기화 없이 불러도 된다
    unsafe { CLSIDFromProgID(&HSTRING::from(PROGID)) }.is_ok()
}

fn com_err(what: impl Into<String>, e: windows::core::Error) -> Error {
    Error::Com {
        what: what.into(),
        msg: format!("{} (0x{:08X})", e.message().trim(), e.code().0 as u32),
    }
}

/// 이 스레드의 COM 초기화 — 우리가 켰을 때만 끝에 끈다
struct ComInit(bool);

impl ComInit {
    fn new() -> ComInit {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        // S_OK · S_FALSE 는 짝을 맞춰 끈다. RPC_E_CHANGED_MODE(다른 모드로 이미 켜짐)는 그대로 쓴다
        ComInit(hr.is_ok())
    }
}

impl Drop for ComInit {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// 가진 VARIANT — 떨어질 때 `VariantClear`(BSTR · 개체 참조를 놓는다)
#[repr(transparent)]
struct Var(VARIANT);

impl Var {
    fn empty() -> Var {
        Var(VARIANT::default()) // 0 = VT_EMPTY
    }

    fn with(
        vt: VARENUM,
        set: impl FnOnce(&mut windows::Win32::System::Variant::VARIANT_0_0_0),
    ) -> Var {
        let mut v = VARIANT::default();
        // 공용체 필드 쓰기 — 0 으로 채운 새 값이라 앞 값을 놓칠 것이 없다
        unsafe {
            let inner = &mut v.Anonymous.Anonymous;
            inner.vt = vt;
            set(&mut inner.Anonymous);
        }
        Var(v)
    }

    fn str(s: &str) -> Var {
        Var::with(VT_BSTR, |u| u.bstrVal = ManuallyDrop::new(BSTR::from(s)))
    }

    fn i4(n: i32) -> Var {
        Var::with(VT_I4, |u| u.lVal = n)
    }

    fn bool(b: bool) -> Var {
        Var::with(VT_BOOL, |u| {
            u.boolVal = VARIANT_BOOL(if b { -1 } else { 0 })
        })
    }

    fn vt(&self) -> VARENUM {
        unsafe { self.0.Anonymous.Anonymous.vt }
    }

    fn dup(&self) -> Result<Var> {
        let mut d = Var::empty();
        unsafe { VariantCopy(&mut d.0, &self.0) }.map_err(|e| com_err("VariantCopy", e))?;
        Ok(d)
    }

    /// 다른 형으로 바꾼 사본
    fn change(&self, vt: VARENUM, what: &str) -> Result<Var> {
        let mut d = Var::empty();
        unsafe { VariantChangeType(&mut d.0, &self.0, VAR_CHANGE_FLAGS(0), vt) }
            .map_err(|e| com_err(format!("{what} 결과"), e))?;
        Ok(d)
    }

    fn to_bool(&self, what: &str) -> Result<bool> {
        let b = self.change(VT_BOOL, what)?;
        Ok(unsafe { b.0.Anonymous.Anonymous.Anonymous.boolVal.0 } != 0)
    }

    fn to_i32(&self, what: &str) -> Result<i32> {
        let n = self.change(VT_I4, what)?;
        Ok(unsafe { n.0.Anonymous.Anonymous.Anonymous.lVal })
    }

    fn to_string(&self, what: &str) -> Result<String> {
        let s = self.change(VT_BSTR, what)?;
        Ok(unsafe { s.0.Anonymous.Anonymous.Anonymous.bstrVal.to_string() })
    }

    fn to_disp(&self, what: &str) -> Result<Disp> {
        let vt = self.vt();
        let d = unsafe {
            let u = &self.0.Anonymous.Anonymous.Anonymous;
            if vt == VT_DISPATCH {
                (*u.pdispVal).clone()
            } else if vt == VT_UNKNOWN {
                (*u.punkVal)
                    .as_ref()
                    .and_then(|k| k.cast::<IDispatch>().ok())
            } else {
                None
            }
        };
        d.map(Disp).ok_or_else(|| Error::Com {
            what: what.into(),
            msg: format!("개체가 아닙니다(vt={})", vt.0),
        })
    }
}

impl Drop for Var {
    fn drop(&mut self) {
        let _ = unsafe { VariantClear(&mut self.0) };
    }
}

impl From<&Value> for Var {
    fn from(v: &Value) -> Var {
        match v {
            Value::Str(x) => Var::str(x),
            Value::Int(n) => Var::i4(*n),
            Value::Bool(b) => Var::bool(*b),
        }
    }
}

/// IDispatch 하나 — 이름으로 부른다
struct Disp(IDispatch);

impl Disp {
    fn id(&self, name: &str) -> Result<i32> {
        let w = HSTRING::from(name);
        let names = [PCWSTR(w.as_ptr())];
        let mut id = 0i32;
        unsafe {
            self.0
                .GetIDsOfNames(&GUID::zeroed(), names.as_ptr(), 1, LCID, &mut id)
        }
        .map_err(|e| com_err(format!("이름 {name}"), e))?;
        Ok(id)
    }

    /// `args` 는 앞에서부터의 차례. 인자 값은 빌려 쓰고(Invoke 는 [in] 인자를 바꾸지 않는다) 결과는 가진다.
    fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, args: &[&Var]) -> Result<Var> {
        let id = self.id(name)?;
        // IDispatch 는 인자를 거꾸로 받는다 — 얕은 사본(소유는 args 쪽, 여기서는 지우지 않는다)
        let mut rev: Vec<VARIANT> = args.iter().rev().map(|v| v.0.clone()).collect();
        let mut put_id = DISPID_PROPERTYPUT;
        let is_put = flags == DISPATCH_PROPERTYPUT;
        let params = DISPPARAMS {
            rgvarg: if rev.is_empty() {
                std::ptr::null_mut()
            } else {
                rev.as_mut_ptr()
            },
            rgdispidNamedArgs: if is_put {
                &mut put_id
            } else {
                std::ptr::null_mut()
            },
            cArgs: rev.len() as u32,
            cNamedArgs: u32::from(is_put),
        };
        let mut result = Var::empty();
        let mut excep = EXCEPINFO::default();
        let mut arg_err = 0u32;
        let r = unsafe {
            self.0.Invoke(
                id,
                &GUID::zeroed(),
                LCID,
                flags,
                &params,
                Some(&mut result.0),
                Some(&mut excep),
                Some(&mut arg_err),
            )
        };
        let desc = excep.bstrDescription.to_string();
        // EXCEPINFO 의 BSTR 은 받은 쪽이 놓는다
        unsafe {
            ManuallyDrop::drop(&mut excep.bstrSource);
            ManuallyDrop::drop(&mut excep.bstrDescription);
            ManuallyDrop::drop(&mut excep.bstrHelpFile);
        }
        r.map(|()| result).map_err(|e| {
            let mut err = com_err(name, e);
            if let Error::Com { msg, .. } = &mut err
                && !desc.trim().is_empty()
            {
                *msg = format!("{} — {msg}", desc.trim());
            }
            err
        })
    }

    fn call(&self, name: &str, args: &[&Var]) -> Result<Var> {
        self.invoke(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, args)
    }

    fn get(&self, name: &str) -> Result<Var> {
        self.invoke(name, DISPATCH_PROPERTYGET, &[])
    }

    fn put(&self, name: &str, v: &Var) -> Result<()> {
        self.invoke(name, DISPATCH_PROPERTYPUT, &[v]).map(drop)
    }

    fn obj(&self, name: &str) -> Result<Disp> {
        self.get(name)?.to_disp(name)
    }
}

pub struct Hwp {
    // 떨어뜨리는 차례: 한글 개체 먼저, COM 끄기는 나중(필드 차례대로 떨어진다)
    disp: Option<Disp>,
    _com: ComInit,
    pids: Vec<u32>,
}

impl Hwp {
    pub fn start(visible: bool) -> Result<Hwp> {
        let com = ComInit::new();
        let clsid =
            unsafe { CLSIDFromProgID(&HSTRING::from(PROGID)) }.map_err(|_| Error::NotInstalled)?;
        let before = hwp_pids();
        let d: IDispatch = unsafe { CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER) }
            .map_err(|e| com_err("한글 띄우기(CoCreateInstance)", e))?;
        // 이 호출로 새로 뜬 Hwp.exe — 그 사이에 사람이 한글을 켰다면 같이 잡힐 수 있다(드묾)
        let pids = hwp_pids()
            .into_iter()
            .filter(|p| !before.contains(p))
            .collect();
        let h = Hwp {
            disp: Some(Disp(d)),
            _com: com,
            pids,
        };
        if visible {
            let wins = h.d().obj("XHwpWindows")?;
            let w0 = wins
                .call("Item", &[&Var::i4(0)])?
                .to_disp("XHwpWindows.Item(0)")?;
            w0.put("Visible", &Var::bool(true))?;
        }
        Ok(h)
    }

    pub fn pids(&self) -> &[u32] {
        &self.pids
    }

    fn d(&self) -> &Disp {
        // quit(self) 만 None 으로 만들고, 그 뒤로는 쓸 수 없다(self 를 가져간다)
        self.disp.as_ref().expect("한글 개체는 quit 전까지 있다")
    }

    pub fn register_module(&self, kind: &str, name: &str) -> Result<bool> {
        self.d()
            .call("RegisterModule", &[&Var::str(kind), &Var::str(name)])?
            .to_bool("RegisterModule")
    }

    pub fn set_message_box_mode(&self, mode: i32) -> Result<()> {
        self.d()
            .call("SetMessageBoxMode", &[&Var::i4(mode)])
            .map(drop)
    }

    pub fn open(&self, path: &str, fmt: &str, arg: &str) -> Result<bool> {
        self.d()
            .call("Open", &[&Var::str(path), &Var::str(fmt), &Var::str(arg)])?
            .to_bool("Open")
    }

    pub fn run(&self, action: &str) -> Result<bool> {
        let ha = self.d().obj("HAction")?;
        ha.call("Run", &[&Var::str(action)])?.to_bool(action)
    }

    pub fn action(&self, action: &str, set: &str, items: &[(&str, Value)]) -> Result<bool> {
        let ha = self.d().obj("HAction")?;
        let pset = self.d().obj("HParameterSet")?.obj(set)?;
        let hset = pset.get("HSet")?;
        let name = Var::str(action);
        if !ha
            .call("GetDefault", &[&name, &hset])?
            .to_bool("GetDefault")?
        {
            return Ok(false);
        }
        let hs = hset.dup()?.to_disp("HSet")?;
        for (k, v) in items {
            hs.call("SetItem", &[&Var::str(k), &Var::from(v)])
                .map_err(|e| Error::Com {
                    what: format!("{set}.{k}"),
                    msg: e.to_string(),
                })?;
        }
        ha.call("Execute", &[&name, &hset])?.to_bool(action)
    }

    pub fn field_list(&self) -> Result<String> {
        // GetFieldList(1 = 같은 이름은 '이름{{n}}' 으로 번호, 0 = 누름틀 · 셀 필드 모두)
        self.d()
            .call("GetFieldList", &[&Var::i4(1), &Var::i4(0)])?
            .to_string("GetFieldList")
    }

    pub fn move_to_field(&self, name: &str, start: bool, select: bool) -> Result<bool> {
        self.d()
            .call(
                "MoveToField",
                &[
                    &Var::str(name),
                    &Var::bool(true),
                    &Var::bool(start),
                    &Var::bool(select),
                ],
            )?
            .to_bool("MoveToField")
    }

    pub fn selected_text(&self) -> Result<String> {
        self.d()
            .call(
                "GetTextFile",
                &[&Var::str("UNICODE"), &Var::str("saveblock")],
            )?
            .to_string("GetTextFile")
    }

    pub fn save_as(&self, path: &str, fmt: &str, arg: &str) -> Result<bool> {
        self.d()
            .call("SaveAs", &[&Var::str(path), &Var::str(fmt), &Var::str(arg)])?
            .to_bool("SaveAs")
    }

    pub fn page_count(&self) -> Result<i32> {
        self.d().get("PageCount")?.to_i32("PageCount")
    }

    pub fn version(&self) -> Result<String> {
        self.d().get("Version")?.to_string("Version")
    }

    pub fn quit(mut self) -> Result<()> {
        let r = self.close();
        self.disp = None;
        r
    }

    /// 문서를 버리고(Clear 1 = 저장 안 함) 한글을 끈다
    fn close(&self) -> Result<()> {
        if let Some(d) = &self.disp {
            let _ = d.call("Clear", &[&Var::i4(1)]);
            d.call("Quit", &[])?;
        }
        Ok(())
    }
}

impl Drop for Hwp {
    fn drop(&mut self) {
        if self.disp.is_some() {
            let _ = self.close();
            self.disp = None;
        }
    }
}
