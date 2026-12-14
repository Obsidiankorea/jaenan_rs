//! 한글 조판 확장 — 한글(한컴오피스)이 깔린 윈도 PC 에서 보고서를 한글로 다시 조판한다(jaenan-hwpauto).
//!
//! 한글 COM 은 같은 실행 파일의 **일꾼 모드**(`JaenanGisang --hwp-job <json>`)로 따로 띄워 부른다 —
//! 한글이 멈추거나 대화 상자를 띄워도 앱 본체는 멈추지 않는다. 시간이 넘으면 일꾼과 그 일꾼이 띄운
//! `Hwp.exe` 를 끄고, 보고서는 rhwp 결과 그대로 둔다.
//!
//! - 켜기: 설정 › 한글 조판 확장(prefs `hwpauto`, 기본 꺼짐) — 한글이 설치된 PC 에서만 판이 보인다.
//! - 보고서 뒤(`after_report`): 만든 hwp · hwpx 를 한글로 열어 hwp 로 저장 — hwp 는 그 자리에, hwpx 는 옆에 .hwp.
//! - [한글 연결 시험]: `probe::probe` 단계별 결과(cargo run -p jaenan-hwpauto --example hwp_probe 와 같다).

use jaenan_hwpauto::probe::{self, Step};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 일꾼 모드 인자
pub const ARG: &str = "--hwp-job";
/// prefs 키 — 켜기
const PREF: &str = "hwpauto";
/// 다시 조판 한 번에 줄 시간(띄우기 5초 · 열기 · 저장 몇 초 — 넉넉히)
const RELAYOUT_TIMEOUT: Duration = Duration::from_secs(120);
const PROBE_TIMEOUT: Duration = Duration::from_secs(180);
/// 일꾼이 결과를 적는 줄의 머리
const OUT_TAG: &str = "HWPJOB ";

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Job {
    /// src(hwp · hwpx) → dst(hwp)
    Relayout {
        src: PathBuf,
        dst: PathBuf,
        pid_file: PathBuf,
    },
    /// 연결 시험 — src 를 열어 out 폴더에 hwp · pdf
    Probe {
        src: PathBuf,
        out: PathBuf,
        pid_file: PathBuf,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StepOut {
    name: String,
    ok: bool,
    msg: String,
    ms: u64,
}

impl From<&Step> for StepOut {
    fn from(s: &Step) -> Self {
        StepOut {
            name: s.name.to_string(),
            ok: s.ok,
            msg: s.msg.clone(),
            ms: u64::try_from(s.ms).unwrap_or(u64::MAX),
        }
    }
}

/// 한글이 설치된 PC 인가(설정 판을 보일지)
pub fn available() -> bool {
    jaenan_hwpauto::installed()
}

/// 켜져 있나 — 한글이 없으면 늘 꺼짐
pub fn enabled() -> bool {
    crate::home::prefs()
        .get(PREF)
        .and_then(Value::as_bool)
        .unwrap_or(false)
        && available()
}

// ── 일꾼 ────────────────────────────────────────────────────────────

/// `main` 맨 앞에서 — 일꾼 모드면 일을 하고 끝낼 종료 코드를 돌려준다
pub fn worker_from_args() -> Option<i32> {
    let mut a = std::env::args().skip(1);
    if a.next().as_deref() != Some(ARG) {
        return None;
    }
    let job: Job = match a.next().map(|j| serde_json::from_str(&j)) {
        Some(Ok(j)) => j,
        _ => {
            println!(
                "{OUT_TAG}{}",
                json!({"ok": false, "err": "일꾼 인자를 읽지 못했습니다"})
            );
            return Some(2);
        }
    };
    // 일꾼이 띄운 Hwp.exe PID 를 적어 둔다 — 시간이 넘으면 앱이 이것으로 한글을 끈다
    fn write_pids(f: &Path) -> impl FnOnce(&[u32]) + '_ {
        move |p: &[u32]| {
            let s: Vec<String> = p.iter().map(u32::to_string).collect();
            let _ = std::fs::write(f, s.join(" "));
        }
    }
    let (steps, ok) = match &job {
        Job::Relayout { src, dst, pid_file } => {
            let st = probe::relayout(src, dst, write_pids(pid_file));
            let ok = probe::saved(&st);
            (st, ok)
        }
        Job::Probe { src, out, pid_file } => {
            let st = probe::probe(src, out, false, write_pids(pid_file));
            let ok = st.iter().all(|s| s.ok);
            (st, ok)
        }
    };
    let steps: Vec<StepOut> = steps.iter().map(StepOut::from).collect();
    println!("{OUT_TAG}{}", json!({"ok": ok, "steps": steps}));
    Some(if ok { 0 } else { 1 })
}

/// 한 번에 한글 하나만 — 같이 만든 보고서끼리 한글을 겹쳐 띄우지 않게
static ONE: Mutex<()> = Mutex::new(());

/// 일꾼을 띄워 `job` 을 맡기고 결과(단계들)를 받는다. 시간이 넘으면 일꾼과 그 한글을 끈다. (막는 함수)
fn run_worker(job: Job, timeout: Duration) -> Result<(bool, Vec<StepOut>), String> {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let pid_file = match &job {
        Job::Relayout { pid_file, .. } | Job::Probe { pid_file, .. } => pid_file.clone(),
    };
    let _ = std::fs::remove_file(&pid_file);
    let exe = std::env::current_exe().map_err(|e| format!("앱 경로를 모릅니다 — {e}"))?;
    let arg = serde_json::to_string(&job).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.arg(ARG)
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW — 개발판(콘솔 exe)에서 검은 창이 뜨지 않게
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("일꾼을 띄우지 못했습니다 — {e}"))?;
    let mut out = child.stdout.take().expect("stdout 은 piped");
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if t0.elapsed() < timeout => std::thread::sleep(Duration::from_millis(200)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                let killed = kill_hwp(&pid_file);
                let _ = std::fs::remove_file(&pid_file);
                return Err(format!(
                    "한글이 {}초 안에 끝내지 못해 껐습니다{}",
                    timeout.as_secs(),
                    if killed > 0 {
                        format!("(한글 {killed}개 정리)")
                    } else {
                        String::new()
                    }
                ));
            }
        }
    }
    let _ = std::fs::remove_file(&pid_file);
    let text = reader.join().unwrap_or_default();
    let line = text
        .lines()
        .find_map(|l| l.strip_prefix(OUT_TAG))
        .ok_or("일꾼이 결과를 남기지 않고 끝났습니다")?;
    let v: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
    if let Some(e) = v["err"].as_str() {
        return Err(e.to_string());
    }
    let steps: Vec<StepOut> = serde_json::from_value(v["steps"].clone()).unwrap_or_default();
    Ok((v["ok"].as_bool().unwrap_or(false), steps))
}

/// 일꾼이 적어 둔 한글 PID 들을 끈다 — 끈 수
fn kill_hwp(pid_file: &Path) -> usize {
    std::fs::read_to_string(pid_file)
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|p| p.parse::<u32>().ok())
        .filter(|&p| jaenan_hwpauto::kill_pid(p))
        .count()
}

fn pid_file() -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    std::env::temp_dir().join(format!(
        "jaenan_hwpjob_{}_{}.pid",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ))
}

/// '띄우기 4.7초 · 열기 0.2초 · …' — 0.1초 못 되는 단계는 뺀다
fn step_times(steps: &[StepOut]) -> String {
    steps
        .iter()
        .filter(|s| s.ms >= 100)
        .map(|s| format!("{} {:.1}초", s.name, s.ms as f64 / 1000.0))
        .collect::<Vec<_>>()
        .join(" · ")
}

// ── 보고서 뒤 ───────────────────────────────────────────────────────

/// 보고서를 만든 뒤 — 켜져 있으면 hwp · hwpx 를 한글로 다시 조판해 hwp 로 저장한다.
/// 바뀐 파일 목록과 로그 줄을 돌려준다. 실패하면 rhwp 결과를 그대로 둔다(보고서는 늘 나간다).
pub async fn after_report(files: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<String>) {
    if !enabled() {
        return (files, vec![]);
    }
    tauri::async_runtime::spawn_blocking(move || relayout_all(files))
        .await
        .unwrap_or_else(|e| (vec![], vec![format!("[한글] 다시 조판 못 함 — {e}")]))
}

fn relayout_all(files: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<String>) {
    let mut lines = vec![];
    let out = files
        .into_iter()
        .map(|f| {
            let ext = f
                .extension()
                .and_then(|x| x.to_str())
                .map(str::to_ascii_lowercase);
            if !matches!(ext.as_deref(), Some("hwp" | "hwpx")) {
                return f;
            }
            let t0 = Instant::now();
            let tmp = f.with_extension("hwpauto.tmp.hwp");
            let r = run_worker(
                Job::Relayout {
                    src: f.clone(),
                    dst: tmp.clone(),
                    pid_file: pid_file(),
                },
                RELAYOUT_TIMEOUT,
            );
            let took = t0.elapsed().as_secs_f64();
            let name = f
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match r {
                Ok((true, steps)) => {
                    // hwp 는 그 자리에, hwpx 는 옆에 새 .hwp(같은 이름이 있으면 (2))
                    let dst = if ext.as_deref() == Some("hwp") {
                        f.clone()
                    } else {
                        let dir = f.parent().unwrap_or(Path::new("."));
                        let stem = f
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        crate::api::unique(dir, &format!("{stem}.hwp"))
                    };
                    match std::fs::rename(&tmp, &dst) {
                        Ok(()) => {
                            // 줄맞춤으로 고친 라벨 누름틀 — '(특보현황) · (기상전망)' 처럼 한 줄 더
                            if let Some(s) = steps.iter().find(|s| s.name == "줄맞춤") {
                                lines.push(if s.ok {
                                    if s.msg.is_empty() {
                                        "[한글] 줄맞춤 — 고칠 라벨 칸 없음".to_string()
                                    } else {
                                        format!(
                                            "[한글] 줄맞춤 — {} (둘째 줄 맞춤 · 값 굵기 뺌)",
                                            s.msg
                                        )
                                    }
                                } else {
                                    format!("[한글] 줄맞춤 못 함 — {}", s.msg)
                                });
                            }
                            lines.push(format!(
                                "[한글] 다시 조판 {name} → {} — {took:.1}초 ({})",
                                dst.file_name()
                                    .map(|n| n.to_string_lossy())
                                    .unwrap_or_default(),
                                step_times(&steps)
                            ));
                            dst
                        }
                        Err(e) => {
                            let _ = std::fs::remove_file(&tmp);
                            lines.push(format!(
                                "[한글] 다시 조판한 파일을 옮기지 못함 — {e} · rhwp 결과 그대로"
                            ));
                            f
                        }
                    }
                }
                Ok((false, steps)) => {
                    let _ = std::fs::remove_file(&tmp);
                    let why = steps
                        .iter()
                        .find(|s| !s.ok)
                        .map(|s| format!("{}: {}", s.name, s.msg))
                        .unwrap_or_default();
                    lines.push(format!(
                        "[한글] 다시 조판 못 함 {name} — {why} · rhwp 결과 그대로 ({took:.1}초)"
                    ));
                    f
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&tmp);
                    lines.push(format!(
                        "[한글] 다시 조판 못 함 {name} — {e} · rhwp 결과 그대로 ({took:.1}초)"
                    ));
                    f
                }
            }
        })
        .collect();
    (out, lines)
}

// ── 설정 판(set_hwpauto) ────────────────────────────────────────────

pub async fn panel(f: &str, a: &[Value]) -> Result<Value, String> {
    match f {
        "읽기" => Ok(json!({
            "installed": available(),
            "on": crate::home::prefs().get(PREF).and_then(Value::as_bool).unwrap_or(false),
        })),
        "켜기" => {
            let on = a.first().and_then(Value::as_bool).unwrap_or(false);
            crate::panels::save(Map::from_iter([(PREF.to_string(), json!(on))]))?;
            Ok(json!({"on": on}))
        }
        "시험" => {
            let src = crate::home::root().join("template/서버/풍수해/02_상황판단회의.template");
            let out = std::env::temp_dir().join("jaenan_hwp_probe");
            let t0 = Instant::now();
            let r = tauri::async_runtime::spawn_blocking({
                let out = out.clone();
                move || {
                    run_worker(
                        Job::Probe {
                            src,
                            out,
                            pid_file: pid_file(),
                        },
                        PROBE_TIMEOUT,
                    )
                }
            })
            .await
            .map_err(|e| e.to_string())?;
            let ms = t0.elapsed().as_millis() as u64;
            Ok(match r {
                Ok((ok, steps)) => json!({"ok": ok, "steps": steps, "ms": ms, "out": out}),
                Err(e) => json!({"ok": false, "err": e, "ms": ms, "out": out}),
            })
        }
        _ => Err(format!("set_hwpauto.{f} 은 없습니다")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_round_trips_as_json() {
        let j = Job::Relayout {
            src: "a.hwpx".into(),
            dst: "b.hwp".into(),
            pid_file: "p".into(),
        };
        let s = serde_json::to_string(&j).unwrap();
        assert!(s.contains(r#""op":"relayout""#));
        assert!(matches!(
            serde_json::from_str::<Job>(&s).unwrap(),
            Job::Relayout { .. }
        ));
    }

    #[test]
    fn step_times_skip_short_steps() {
        let s = |name: &str, ms| StepOut {
            name: name.into(),
            ok: true,
            msg: String::new(),
            ms,
        };
        assert_eq!(
            step_times(&[s("한글 띄우기", 4700), s("메시지", 0), s("열기", 216)]),
            "한글 띄우기 4.7초 · 열기 0.2초"
        );
    }
}
