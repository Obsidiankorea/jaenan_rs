//! 보고서 서버 Rust 판(`gn-report-server`) — 파이썬 `server/`(`python -m server`, 언레이드 `jaenan-weather` :8765)를 대신한다.
//!
//! 경로 · 답 꼴은 파이썬 판과 같다(`server/app.py`). 옮기지 않은 것은 501 + 무엇인지 — 가짜 결과를 내지 않는다.
//! 무엇이 옮겨졌나: `docs/서버 Rust 이관.md` 상태 표.

mod auth;
mod autodaily;
mod botcmd;
mod conf;
mod crypto;
mod daily_ai;
mod fetch;
mod jobs;
mod keys;
mod logos;
mod queue;
mod release;
mod river;
mod routes;
mod sample;
mod store;
mod telegram;
mod tpl;
mod ui;
mod watch;
mod wiki;
mod wiki_ai;
mod zipfile;

use std::sync::Arc;

pub struct App {
    pub conf: Arc<conf::Conf>,
    pub keys: keys::Keys,
    pub net: Arc<fetch::Net>,
    pub queue: Arc<queue::Queue>,
    pub bot: Arc<telegram::Bot>,
    pub watch: Arc<watch::Watch>,
    pub wiki: Arc<wiki::Wiki>,
    pub ai: wiki_ai::Jobs,
    /// 웹 입구(`/api/ui` — PC 앱 화면을 브라우저로) 진행 소식 · 최근 파일
    pub ui: ui::Ui,
}

impl App {
    pub fn new(conf: conf::Conf, keys: keys::Keys, handle: tokio::runtime::Handle) -> Arc<Self> {
        let conf = Arc::new(conf);
        let net = Arc::new(fetch::Net::new(&keys, conf.kma_slots, handle));
        net.load_mode(conf.launcher_prefs.clone()); // 자료 받는 곳(GN_DATA_SOURCE → launcher_prefs.json → auto)
        let queue = Arc::new(queue::Queue::new(conf.clone(), net.clone(), keys.secrets()));
        let watch = Arc::new(watch::Watch::new(&conf));
        let wiki = Arc::new(wiki::Wiki::new(&conf));
        let app = Arc::new(App {
            conf,
            keys,
            net,
            queue,
            bot: Arc::new(telegram::Bot::new()),
            watch,
            wiki,
            ai: wiki_ai::Jobs::default(),
            ui: ui::Ui::default(),
        });
        ui::load_boxes(&app); // 웹 [범위] 로 고른 그림 범위
        jaenan_reports::set_my_dir(app.conf.config.join(jaenan_reports::MY_TPL_DIR)); // 웹 관리자가 올린 서식(tpl.rs)
        app
    }

    /// 로그 · 응답에서 가릴 값 — API 키들 + 서버 토큰
    pub fn mask(&self, s: &str) -> String {
        let mut sec = self.keys.secrets();
        let t = self.conf.token();
        if t.len() >= 8 {
            sec.push(t);
        }
        let b = telegram::token();
        if !b.is_empty() {
            sec.push(b);
        }
        auth::mask(s, &sec)
    }
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with_target(false)
        .init();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(serve())
}

async fn serve() -> anyhow::Result<()> {
    let conf = conf::Conf::from_env();
    let keys = keys::Keys::load(&conf.root);
    std::fs::create_dir_all(&conf.output).ok();
    let _ = std::fs::remove_dir_all(conf.output.join(queue::WORK_DIR)); // 지난번에 끊긴 작업 폴더
    let app = App::new(conf, keys, tokio::runtime::Handle::current());
    tracing::info!(
        "[서버] 보고서 서버(Rust) {} · 판 {} · 출력 {} · 토큰 {} · 지도 서버 {}",
        app.conf.bind,
        app.conf.version,
        app.conf.output.display(),
        if app.conf.token().is_empty() {
            "없음(막힘)"
        } else {
            "있음"
        },
        if app.net.has_gn() {
            app.net.gn_url.as_str()
        } else {
            "안 씀(GN_API_KEY 없음)"
        }
    );
    app.watch.start(app.clone()); // 꺼 두면(enabled false) 확인만 건너뛴다
    app.bot.start(app.clone());
    // 배포 거울 — GitHub 릴리즈를 /config/release 에 받아 /release/ 로 내준다(행망 PC 업데이트 · 런처가 NAS 먼저)
    tokio::spawn(release::run(app.conf.config.clone()));
    // 일일상황보고 아침 자동 — 06:15 부터 소방 · 행안부 게시판을 보고 07:05 에 만들어 텔레그램으로(끄기 AUTO_DAILY=0)
    tokio::spawn(autodaily::run(app.clone()));
    // 위키 자동 올리기 — NAS 에 원본 볼트가 연결돼 있으면 10분마다 새 판
    let w = app.wiki.clone();
    tokio::spawn(async move {
        loop {
            let w2 = w.clone();
            match tokio::task::spawn_blocking(move || w2.auto_once()).await {
                Ok(Some(Ok(d))) if d["same"] != true => tracing::info!(
                    "[위키] 자동 새 판 {} · 글 {}개(NAS 원본)",
                    d["ver"],
                    d["files"]
                ),
                Ok(Some(Err(e))) => tracing::warn!("[위키] 자동 올리기 실패: {e}"),
                _ => {}
            }
            tokio::time::sleep(std::time::Duration::from_secs(600)).await;
        }
    }); // 토큰이 있을 때만 켜진다(config/telegram_bot_token.txt)
    let listener = tokio::net::TcpListener::bind(&app.conf.bind).await?;
    let router = routes::router(app);
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown())
    .await?;
    Ok(())
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
}
