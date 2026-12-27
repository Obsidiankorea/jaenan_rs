//! 보고서 줄 — 파이썬 `app.만들기` · `worker.py` 를 대신한다.
//!
//! - 같은 요청(작업 + 인자, token · image 빼고)은 `CACHE_SEC`(120초) 동안 만든 것을 다시 준다(파일이 남아 있을 때만)
//! - 같은 요청이 만드는 중이면 그 결과를 같이 받는다(두 번 만들지 않는다)
//! - 동시에 만들기(`jaenan_core::parallel`): `GN_REPORT_PARALLEL` > `launcher_prefs.json` 의 `report_parallel` > `REPORT_WORKERS`(3), 1~6,
//!   컨테이너 메모리 한도 / 800MB 를 넘지 않는다. 그 위는 차례를 기다린다. 만들거나 기다리는 수 = `/health` busy. `PUT /api/data-source {"parallel": n}` 로 바꾼다
//! - 같이 도는 보고서는 받은 자료를 나눠 쓴다(`Net::shared` — 같은 주소는 한 번 · 2분 기억), 작업 폴더는 작업마다 따로(`.work/<무작위>`)
//! - 보고서는 `spawn_blocking` 스레드 하나에서 처음부터 끝까지(보고서 코드의 스레드 지역 값이 섞이지 않게 — 파이썬은 일꾼 프로세스)
//! - 만든 파일은 출력 폴더로 `YYYYMMDD_HHMMSS_<작업>_<이름>` 으로 옮기고, 하루 지난 것 · 200개 넘는 옛것은 지운다

use crate::conf::Conf;
use crate::fetch::{Net, Progress};
use crate::jobs::{self, JobError};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 기다림까지 친 바깥 한도 = 시간 예산(`GN_REPORT_TIMEOUT`) + 이만큼(차례 기다림). 만들기 자체는 예산이 먼저 멈춘다
pub const WAIT_EXTRA: Duration = Duration::from_secs(1800);
pub const WORK_DIR: &str = ".work";
/// 도는 보고서의 진행 한 줄을 로그에 남기는 간격
pub const PROGRESS_LOG: Duration = Duration::from_secs(30);

/// 진행 한 줄 — '단계 특보 이력 12.3초 · 강수 표 40.1초(도는 중) · 부른 주소 812 · 마지막 자료 기상특보(2초 전)'
fn progress_line(p: &Progress) -> String {
    let calls: u32 = p.stat.values().map(|s| s.0 + s.1).sum();
    let fails: u32 = p.stat.values().map(|s| s.1).sum();
    format!(
        "단계 {} · 받은 자료 {calls}건(실패 {fails}){}",
        p.steps_line(),
        p.last
            .as_ref()
            .map(|(l, t)| format!(" · 마지막 자료 {l}({}초 전)", t.elapsed().as_secs()))
            .unwrap_or_default()
    )
}

#[derive(Clone, Debug)]
pub enum RunError {
    Waiting(String),
    NotPorted(String),
    Failed(String),
}

type Cell = Arc<tokio::sync::OnceCell<Result<Value, RunError>>>;

pub struct Queue {
    pub conf: Arc<Conf>,
    pub net: Arc<Net>,
    secrets: Vec<String>,
    cache: Mutex<HashMap<String, (Instant, Value)>>,
    inflight: Mutex<HashMap<String, Cell>>,
    pub busy: AtomicUsize,
    /// 동시에 만들기 문
    pub gate: jaenan_core::parallel::Gate,
    /// (고른 수, 어디서), 메모리로 막는 수
    par: Mutex<(usize, &'static str)>,
    pub mem_cap: usize,
    running: Mutex<Vec<Arc<Mutex<Progress>>>>,
    move_lock: Mutex<()>,
}

struct Busy<'a>(&'a AtomicUsize);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// 파일 이름만(경로 · 제어 문자 빼고)
pub fn safe_file(n: &str) -> String {
    let b = n.replace('\\', "/");
    let b = b
        .rsplit('/')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>();
    let b = b.trim_start_matches('.').to_string();
    if b.is_empty() { "file".into() } else { b }
}

/// 캐시 열쇠 — 작업 + 이름순 인자(글자는 그대로, 목록 · 객체는 JSON)
pub fn cache_key(job: &str, args: &Map<String, Value>) -> String {
    let mut kv: Vec<(String, String)> = args
        .iter()
        .filter(|(k, _)| k.as_str() != "token" && k.as_str() != "image")
        .map(|(k, v)| {
            (
                k.clone(),
                match v {
                    Value::String(s) => s.clone(),
                    v => v.to_string(),
                },
            )
        })
        .collect();
    kv.sort();
    format!("{job}?{}", serde_json::to_string(&kv).unwrap_or_default())
}

impl Queue {
    pub fn new(conf: Arc<Conf>, net: Arc<Net>, secrets: Vec<String>) -> Self {
        use jaenan_core::parallel as par;
        let p = crate::store::read_json(&conf.launcher_prefs);
        let env = std::env::var(par::ENV_KEY).ok();
        let chosen = par::resolve(env.as_deref(), &p, conf.workers);
        let mem_cap = par::mem_cap();
        let gate = par::Gate::new(par::effective(chosen.0, mem_cap));
        tracing::info!(
            "[동시에 만들기] {}개({}) · 메모리로 막는 수 {mem_cap}",
            gate.limit(),
            chosen.1
        );
        Queue {
            conf,
            net,
            secrets,
            cache: Mutex::default(),
            inflight: Mutex::default(),
            busy: AtomicUsize::new(0),
            gate,
            par: Mutex::new(chosen),
            mem_cap,
            running: Mutex::default(),
            move_lock: Mutex::new(()),
        }
    }

    /// 동시에 만들기 상태 — `{value: 고른 수, effective: 쓰는 수, from, mem_cap, max, running}`
    pub fn parallel_json(&self) -> Value {
        let (n, from) = *self.par.lock().unwrap_or_else(|e| e.into_inner());
        json!({"value": n, "effective": self.gate.limit(), "from": from, "mem_cap": self.mem_cap,
               "max": jaenan_core::parallel::MAX, "running": self.gate.running()})
    }

    /// 동시에 만들기 바꾸기 — 파일에 적고(다른 열쇠는 그대로) 바로 따른다. 환경변수가 있으면 그것이 이긴다
    pub fn set_parallel(&self, n: usize) -> Result<Value, String> {
        use jaenan_core::parallel as par;
        let n = n.clamp(1, par::MAX);
        let mut p = crate::store::read_json(&self.conf.launcher_prefs);
        p.insert(par::PREF_KEY.into(), json!(n));
        crate::store::write_json(&self.conf.launcher_prefs, &Value::Object(p))
            .map_err(|e| format!("저장 못 함: {e}"))?;
        let env = std::env::var(par::ENV_KEY).ok();
        let now = match env.as_deref().and_then(|e| par::parse(&json!(e))) {
            Some(e) => (e, "env"),
            None => (n, "file"),
        };
        *self.par.lock().unwrap_or_else(|e| e.into_inner()) = now;
        self.gate.set_limit(par::effective(now.0, self.mem_cap));
        tracing::info!(
            "[동시에 만들기] {n}개로 바꿈 — 지금 {}개",
            self.gate.limit()
        );
        Ok(self.parallel_json())
    }

    pub fn mask(&self, s: &str) -> String {
        crate::auth::mask(s, &self.secrets)
    }

    /// 설정 · 로고가 바뀌었다 — 만들어 둔 것은 다시
    pub fn clear_cache(&self) {
        if let Ok(mut c) = self.cache.lock() {
            c.clear();
        }
    }

    fn cached(&self, key: &str) -> Option<Value> {
        let c = self.cache.lock().ok()?;
        let (t, v) = c.get(key)?;
        let fresh = t.elapsed().as_secs() < self.conf.cache_sec;
        let files = v["names"].as_array().is_some_and(|a| {
            a.iter().all(|n| {
                n.as_str()
                    .is_some_and(|n| self.conf.output.join(n).is_file())
            })
        });
        (fresh && files).then(|| v.clone())
    }

    /// 지금 만드는 보고서들 — 먼저 받은 것부터
    pub fn progress(&self) -> Vec<Value> {
        let mut v: Vec<Value> = self
            .running
            .lock()
            .map(|r| {
                r.iter()
                    .filter_map(|p| p.lock().ok().map(|p| p.json()))
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by(|a, b| {
            a["받은때"]
                .as_f64()
                .unwrap_or(0.0)
                .partial_cmp(&b["받은때"].as_f64().unwrap_or(0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        v
    }

    /// 만들기 밖의 일(아침 자동의 보내기)도 busy 에 센다 — 배포는 busy 가 0 일 때 서버를 갈아 끼운다. 쥐고 있는 동안만
    pub(crate) fn hold(&self) -> impl Drop + '_ {
        self.busy.fetch_add(1, Ordering::SeqCst);
        Busy(&self.busy)
    }

    /// 작업 하나(캐시 · 합치기 · 차례 포함) → 결과 JSON(`cached` 포함)
    pub async fn make(
        self: &Arc<Self>,
        job: &str,
        args: Map<String, Value>,
    ) -> Result<Value, RunError> {
        let _b = self.hold();
        // 일일상황보고는 캐시 없이 늘 새로(손으로 바꾼 원자료 · 옵션 · 서식이 인자에 다 드러나지 않는다 — 사용자 2026-12-13)
        let key = if job == "daily" {
            format!(
                "{}#{}",
                cache_key(job, &args),
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
            )
        } else {
            cache_key(job, &args)
        };
        if let Some(v) = self.cached(&key) {
            return Ok(with_cached(v, true));
        }
        let (cell, mine) = {
            let mut inf = self
                .inflight
                .lock()
                .map_err(|_| RunError::Failed("잠금 실패".into()))?;
            if let Some(v) = self.cached(&key) {
                return Ok(with_cached(v, true));
            }
            match inf.get(&key) {
                Some(c) => (c.clone(), false),
                None => {
                    let c: Cell = Arc::default();
                    inf.insert(key.clone(), c.clone());
                    (c, true)
                }
            }
        };
        let me = self.clone();
        let (j, k) = (job.to_string(), key.clone());
        let fut = async move { me.run_once(&j, args, &k).await };
        let r = tokio::time::timeout(
            self.conf.report_timeout + WAIT_EXTRA,
            cell.get_or_init(|| fut),
        )
        .await;
        if mine && let Ok(mut inf) = self.inflight.lock() {
            inf.remove(&key);
        }
        match r {
            Err(_) => Err(RunError::Failed(if mine {
                "보고서가 너무 오래 걸립니다".into()
            } else {
                "같이 기다린 보고서가 너무 오래 걸립니다".into()
            })),
            Ok(Ok(v)) => Ok(with_cached(v.clone(), !mine)),
            Ok(Err(e)) => Err(e.clone()),
        }
    }

    async fn run_once(
        self: Arc<Self>,
        job: &str,
        args: Map<String, Value>,
        key: &str,
    ) -> Result<Value, RunError> {
        let _slot = self.gate.enter().await;
        let progress = Arc::new(Mutex::new(Progress::new(job)));
        if let Ok(mut r) = self.running.lock() {
            r.push(progress.clone());
        }
        let mut rnd = [0u8; 6];
        let _ = getrandom::getrandom(&mut rnd);
        let work = self
            .conf
            .output
            .join(WORK_DIR)
            .join(rnd.iter().map(|b| format!("{b:02x}")).collect::<String>());
        let env = jobs::Env {
            conf: self.conf.clone(),
            net: self.net.clone(),
            progress: progress.clone(),
            work: work.clone(),
        };
        let t0 = Instant::now();
        tracing::info!(
            "[서버] {job} 시작 {}",
            self.mask(&serde_json::Value::Object(args.clone()).to_string())
        );
        let j = job.to_string();
        let mut h = tokio::task::spawn_blocking(move || jobs::run(&j, &args, &env));
        // 시간 예산(GN_REPORT_TIMEOUT) — 넘으면 멈추라 표시하고(받기가 바로 실패해 일꾼이 곧 끝난다) 단계 이름과 함께 실패로.
        // 그동안 PROGRESS_LOG 마다 진행 한 줄(단계 · 부른 수 · 마지막 자료 — 키 · 주소는 싣지 않는다)
        let budget = self.conf.report_timeout;
        let deadline = tokio::time::Instant::now() + budget;
        let mut tick =
            tokio::time::interval_at(tokio::time::Instant::now() + PROGRESS_LOG, PROGRESS_LOG);
        let r = loop {
            tokio::select! {
                r = &mut h => break Some(r),
                _ = tokio::time::sleep_until(deadline) => break None,
                _ = tick.tick() => {
                    if let Ok(p) = progress.lock() {
                        tracing::info!("[서버] {job} 도는 중 {}초 · {}", p.t0.elapsed().as_secs(), progress_line(&p));
                    }
                }
            }
        };
        if let Ok(mut rr) = self.running.lock() {
            rr.retain(|p| !Arc::ptr_eq(p, &progress));
        }
        let Some(r) = r else {
            let (step, line) = progress
                .lock()
                .map(|mut p| {
                    p.cancelled = true;
                    let step = p.step_name();
                    let line = progress_line(&p);
                    p.end_step();
                    (step, line)
                })
                .unwrap_or_default();
            let mins = budget.as_secs().div_ceil(60);
            tracing::error!("[서버] {job} 시간 초과({mins}분) — '{step}' 단계에서 멈춤 · {line}");
            // 일꾼 스레드는 막는 일이라 끊을 수 없다 — 끝나면(받기가 바로 실패하니 곧) 작업 폴더를 치운다
            let j = job.to_string();
            tokio::spawn(async move {
                let _ = h.await;
                let _ = std::fs::remove_dir_all(&work);
                tracing::info!("[서버] {j} 멈춘 일꾼이 끝남");
            });
            return Err(RunError::Failed(format!(
                "시간 초과 — {mins}분이 넘어 멈췄습니다('{step}' 단계). 기상청 · 지도 서버가 느리면 기간을 줄이거나 잠시 뒤 다시 눌러 주세요"
            )));
        };
        let (warn, basis, step, steps, steps_line) = progress
            .lock()
            .map(|mut p| {
                let step = p.step_name();
                p.end_step();
                (
                    p.warn(),
                    p.basis.clone(),
                    step,
                    p.steps_json(),
                    p.steps_line(),
                )
            })
            .unwrap_or_default();
        let out = match r {
            Err(e) => {
                let _ = std::fs::remove_dir_all(&work);
                tracing::error!("[서버] {job} 일꾼 멈춤 — '{step}' 단계 · 단계 {steps_line}");
                return Err(RunError::Failed(if e.is_panic() {
                    format!("보고서 일꾼이 멈췄습니다(panic, '{step}' 단계) — 다시 눌러 주세요")
                } else {
                    "보고서 일꾼이 끊겼습니다".into()
                }));
            }
            Ok(Err(e)) => {
                let _ = std::fs::remove_dir_all(&work);
                tracing::warn!("[서버] {job} 실패 — '{step}' 단계 · 단계 {steps_line}");
                return Err(match e {
                    JobError::Waiting(s) => RunError::Waiting(self.mask(&s)),
                    JobError::NotPorted(s) => RunError::NotPorted(s),
                    JobError::Failed(s) => RunError::Failed(self.mask(&s)),
                });
            }
            Ok(Ok(o)) => o,
        };
        if !warn.is_empty() {
            tracing::warn!(
                "[서버] ⚠️ 기상청 조회 실패 — {}",
                crate::fetch::warn_line(&warn)
            );
        }
        let mut basis = basis;
        basis.extend(
            out.basis
                .iter()
                .map(|b| json!({"name": b.name, "at": self.mask(&b.at)})),
        );
        let names = self.move_out(job, &out.files);
        let _ = std::fs::remove_dir_all(&work);
        let log: Vec<String> = out
            .log
            .iter()
            .chain(out.notice.iter())
            .map(|l| self.mask(l))
            .collect();
        let marks = marks(&log);
        let tail = log.len().saturating_sub(15);
        let took = (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0;
        let res = json!({
            "ok": !names.is_empty(), "job": job, "names": names, "took": took, "base": out.base, "basis": basis, "steps": steps,
            "warn": warn, "left": out.left.len(), "notice": out.notice.iter().map(|l| self.mask(l)).collect::<Vec<_>>(), "marks": marks, "log": log[tail..].to_vec(),
        });
        tracing::info!(
            "[서버] {job} 끝 {took}초 · 파일 {} · 단계 {steps_line}",
            names.len()
        );
        if !names.is_empty()
            && job != "daily"
            && let Ok(mut c) = self.cache.lock()
        {
            let sec = self.conf.cache_sec;
            c.retain(|_, (t, _)| t.elapsed().as_secs() < sec); // 지난 것은 버린다(키가 끝없이 는다)
            c.insert(key.to_string(), (Instant::now(), res.clone()));
        }
        cleanup(&self.conf.output, 200, 86400);
        Ok(res)
    }

    fn move_out(&self, job: &str, files: &[PathBuf]) -> Vec<String> {
        let _g = self.move_lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = std::fs::create_dir_all(&self.conf.output);
        let mut names = vec![];
        for f in files.iter().filter(|f| f.is_file()) {
            let base = safe_file(
                &f.file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
            );
            let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
            let mut n = format!("{stamp}_{job}_{base}");
            let mut k = 1;
            while self.conf.output.join(&n).exists() {
                n = format!("{stamp}_{k}_{job}_{base}");
                k += 1;
            }
            let dst = self.conf.output.join(&n);
            if std::fs::rename(f, &dst)
                .or_else(|_| std::fs::copy(f, &dst).map(|_| ()))
                .is_ok()
            {
                names.push(n);
            }
        }
        names
    }
}

/// 로그 전체에서 사람에게 알릴 줄 — 소방 · 행안부에서 넣은 것과 📢 · ⚠ 알림.
/// `log` 는 끝 15줄만 실어 알림이 많은 날 앞쪽의 이 줄들이 잘리므로 따로 싣는다(아침 자동의 텔레그램 글이 쓴다)
fn marks(log: &[String]) -> Vec<String> {
    let head = ["[소방]", "[행안부]", "📢", "⚠"];
    log.iter()
        .filter(|l| head.iter().any(|h| l.starts_with(h)))
        .cloned()
        .collect()
}

fn with_cached(mut v: Value, cached: bool) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.insert("cached".into(), cached.into());
    }
    v
}

/// 출력 폴더 — 하루 지난 것과 `keep` 개 넘는 옛것을 지운다(작업 폴더 `.work` 는 건드리지 않는다)
pub fn cleanup(dir: &Path, keep: usize, max_age: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut fs: Vec<(PathBuf, std::time::SystemTime)> = rd
        .flatten()
        .filter(|e| e.file_name() != WORK_DIR)
        .filter_map(|e| Some((e.path(), e.metadata().ok()?.modified().ok()?)))
        .collect();
    fs.sort_by_key(|a| std::cmp::Reverse(a.1));
    let now = std::time::SystemTime::now();
    for (i, (p, t)) in fs.iter().enumerate() {
        if i >= keep
            || now
                .duration_since(*t)
                .map(|d| d.as_secs() > max_age)
                .unwrap_or(false)
        {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 동시에 만들기 — 가짜 느린 작업 8개가 한도(3)를 넘지 않고, 한도를 1로 줄이면 그 뒤로는 하나씩
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn gate_limits_parallel_jobs() {
        use std::sync::atomic::AtomicUsize;
        let gate = Arc::new(jaenan_core::parallel::Gate::new(3));
        let (now, top) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let run = |n: usize| {
            let hs: Vec<_> = (0..n)
                .map(|_| {
                    let (gate, now, top) = (gate.clone(), now.clone(), top.clone());
                    tokio::spawn(async move {
                        let _p = gate.enter().await;
                        let c = now.fetch_add(1, Ordering::SeqCst) + 1;
                        top.fetch_max(c, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(40)).await; // 느린 보고서
                        now.fetch_sub(1, Ordering::SeqCst);
                    })
                })
                .collect::<Vec<_>>();
            async move {
                for h in hs {
                    h.await.unwrap();
                }
            }
        };
        run(8).await;
        assert_eq!(top.load(Ordering::SeqCst), 3);
        assert_eq!(gate.running(), 0);
        gate.set_limit(1);
        top.store(0, Ordering::SeqCst);
        run(4).await;
        assert_eq!(top.load(Ordering::SeqCst), 1);
    }

    /// 같이 끝난 작업이 같은 이름 파일을 내도 출력에서 겹치지 않는다
    #[test]
    fn parallel_outputs_do_not_collide() {
        let c = Arc::new(crate::store::tests::conf("qpar"));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let net = Arc::new(Net::new(
            &crate::keys::Keys::default(),
            1,
            rt.handle().clone(),
        ));
        let q = Arc::new(Queue::new(c.clone(), net, vec![]));
        let hs: Vec<_> = (0..6)
            .map(|i| {
                let (q, c) = (q.clone(), c.clone());
                std::thread::spawn(move || {
                    let d = c.output.join(WORK_DIR).join(format!("w{i}")); // 작업마다 제 폴더
                    std::fs::create_dir_all(&d).unwrap();
                    let f = d.join("강수.png");
                    std::fs::write(&f, format!("{i}")).unwrap();
                    q.move_out("rain", &[f])
                })
            })
            .collect();
        let mut names: Vec<String> = hs.into_iter().flat_map(|h| h.join().unwrap()).collect();
        assert_eq!(names.len(), 6);
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 6, "{names:?}");
        let mut got: Vec<String> = names
            .iter()
            .map(|n| std::fs::read_to_string(c.output.join(n)).unwrap())
            .collect();
        got.sort();
        assert_eq!(got, ["0", "1", "2", "3", "4", "5"]);
    }

    #[test]
    fn parallel_setting_saved_and_capped() {
        let c = Arc::new(crate::store::tests::conf("qset"));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let net = Arc::new(Net::new(
            &crate::keys::Keys::default(),
            1,
            rt.handle().clone(),
        ));
        let q = Queue::new(c.clone(), net, vec![]);
        let v = q.set_parallel(5).unwrap();
        assert_eq!(v["value"], 5);
        assert_eq!(
            q.gate.limit(),
            jaenan_core::parallel::effective(5, q.mem_cap)
        );
        assert_eq!(
            crate::store::read_json(&c.launcher_prefs)["report_parallel"],
            5
        );
        assert_eq!(q.set_parallel(99).unwrap()["value"], 6);
    }

    /// 알림이 많아 `log` 가 끝 15줄로 잘려도 소방 · 행안부 줄은 `marks` 에 남는다
    #[test]
    fn marks_survive_long_log() {
        let mut log = vec!["[소방] a.hwpx — 상황처리 9건".to_string()];
        log.push("⚠️ [행안부] b.hwpx 을 읽지 못했습니다: x".into());
        log.extend((0..20).map(|i| format!("알림 {i}")));
        log.push("📢 [소방] 못 찾은 갈래".into());
        assert_eq!(
            marks(&log),
            [
                "[소방] a.hwpx — 상황처리 9건",
                "⚠️ [행안부] b.hwpx 을 읽지 못했습니다: x",
                "📢 [소방] 못 찾은 갈래"
            ]
        );
    }

    #[test]
    fn keys_ignore_token() {
        let a: Map<String, Value> =
            serde_json::from_value(json!({"b": 1, "a": "x", "token": "t", "image": "1"})).unwrap();
        let b: Map<String, Value> = serde_json::from_value(json!({"a": "x", "b": 1})).unwrap();
        assert_eq!(cache_key("gif", &a), cache_key("gif", &b));
        assert_ne!(cache_key("gif", &a), cache_key("rain", &b));
    }

    #[test]
    fn file_names() {
        assert_eq!(safe_file("../../etc/passwd"), "passwd");
        assert_eq!(safe_file("a\\b.png"), "b.png");
        assert_eq!(safe_file(".."), "file");
    }

    #[test]
    fn cleans_old() {
        let d = std::env::temp_dir().join(format!("gnrs-clean-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(WORK_DIR)).unwrap();
        for i in 0..5 {
            std::fs::write(d.join(format!("{i}.png")), b"x").unwrap();
        }
        cleanup(&d, 3, 86400);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 4); // 셋 + .work
    }
}

#[cfg(test)]
mod pipeline {
    //! 줄 전체(합치기 · 일꾼 스레드 · 지키미)를 가짜 지도 서버로 — 기상청이 모두 실패해도 멈추거나 패닉하지 않고 답한다
    use super::*;
    use axum::{Router, routing::get};

    #[tokio::test(flavor = "multi_thread")]
    async fn failing_kma_still_answers() {
        let fake = Router::new()
            .route(
                "/api/kma/pass",
                get(|| async {
                    (
                        axum::http::StatusCode::BAD_GATEWAY,
                        [("X-GN-Kma-Fail", "1")],
                        "fail",
                    )
                }),
            )
            .fallback(|| async { axum::http::StatusCode::NOT_FOUND });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gn = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
        let mut c = crate::store::tests::conf("pipe");
        c.root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."); // 저장소 뿌리(template/)
        let keys = crate::keys::Keys::from_pairs(&[("GN_URL", &gn), ("GN_API_KEY", "gk")]);
        let app = crate::App::new(c, keys, tokio::runtime::Handle::current());
        let a: Map<String, Value> = serde_json::from_value(json!({"tm": "202612071700"})).unwrap();
        let (r1, r2) = tokio::join!(app.queue.make("temp", a.clone()), app.queue.make("temp", a));
        for r in [r1, r2] {
            match r {
                Ok(v) => assert!(v["warn"].as_array().is_some_and(|w| !w.is_empty()), "{v}"),
                Err(RunError::Failed(e)) => assert!(!e.is_empty()),
                Err(e) => panic!("{e:?}"),
            }
        }
        assert_eq!(app.queue.busy.load(Ordering::SeqCst), 0);
        assert!(app.queue.progress().is_empty());
    }

    /// 시간 예산 — 지도 서버가 느리면 예산에서 멈추고 단계 이름과 함께 실패, 진행 목록에서 빠진다(98% 에 박혀 있지 않게)
    #[tokio::test(flavor = "multi_thread")]
    async fn over_budget_fails_with_step() {
        let fake = Router::new()
            .route(
                "/api/kma/pass",
                get(|| async {
                    tokio::time::sleep(Duration::from_secs(2)).await; // 느린 지도 서버
                    (
                        axum::http::StatusCode::BAD_GATEWAY,
                        [("X-GN-Kma-Fail", "1")],
                        "fail",
                    )
                }),
            )
            .fallback(|| async { axum::http::StatusCode::NOT_FOUND });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gn = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
        let mut c = crate::store::tests::conf("budget");
        c.root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        c.report_timeout = Duration::from_millis(500);
        let keys = crate::keys::Keys::from_pairs(&[("GN_URL", &gn), ("GN_API_KEY", "gk")]);
        let app = crate::App::new(c, keys, tokio::runtime::Handle::current());
        let a: Map<String, Value> = serde_json::from_value(json!({"tm": "202612071700"})).unwrap();
        let t0 = Instant::now();
        let r = app.queue.make("temp", a).await;
        assert!(t0.elapsed() < Duration::from_secs(2), "{:?}", t0.elapsed());
        match r {
            Err(RunError::Failed(e)) => {
                assert!(e.starts_with("시간 초과"), "{e}");
                assert!(e.contains("'만들기' 단계"), "{e}");
            }
            r => panic!("{r:?}"),
        }
        assert!(app.queue.progress().is_empty());
        assert_eq!(app.queue.busy.load(Ordering::SeqCst), 0);
    }
}

#[cfg(test)]
mod samples {
    //! 저장본(template/samples/긴급) 재현으로 실제 보고서를 끝까지 — 바깥에 묻지 않는다(지도 서버 · 기상청 키 없음)
    use super::*;

    /// 개발 빌드로 2분 걸린다 — `cargo test -p gn-report-server sample_reports -- --ignored`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn sample_reports_build() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        if !root
            .join("template/samples/긴급/202608170050/index.json")
            .is_file()
        {
            return; // 저장본이 없는 사본
        }
        let mut c = crate::store::tests::conf("samples");
        c.root = root;
        let app = crate::App::new(
            c,
            crate::keys::Keys::default(),
            tokio::runtime::Handle::current(),
        );
        for job in ["rain", "report"] {
            let a: Map<String, Value> =
                serde_json::from_value(json!({"sample": "202608170050"})).unwrap();
            let r = app.queue.make(job, a).await.unwrap();
            assert_eq!(r["ok"], true, "{job}: {r}");
            assert_eq!(r["base"], "202608170050");
            let n = r["names"][0].as_str().unwrap();
            assert!(app.conf.output.join(n).is_file(), "{n}");
        }
    }
}
