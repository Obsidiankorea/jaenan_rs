//! 기상재난관리 — Rust 판(Tauri 2). 1단계: webui/static 을 그대로 띄우고 보고서는 서버에 맡긴다.
//! docs/Rust 리빌드 계획.md
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alerts;
mod api;
mod bangjae;
mod daily;
mod dailysrc;
mod dashlocal;
mod home;
mod hwpjob;
mod kma;
mod live;
mod local;
mod notice;
mod panels;
mod panels2;
mod rain265;
mod relsrc;
mod sample;
mod server;
mod shelf;
mod tpl;
mod update;
mod wiki;

use tauri::{WebviewUrl, WebviewWindowBuilder};

fn main() {
    if let Some(code) = hwpjob::worker_from_args() {
        std::process::exit(code); // 한글 조판 일꾼(--hwp-job) — 창 없이 한글 일만 하고 끝난다
    }
    update::startup(); // Velopack 신호(설치 · 업데이트 · 제거)면 여기서 끝난다 · 넘겨받은 설정 되가져오기
    home::make_keys_dir(); // 키 파일을 넣을 설치 폴더 .gisang\
    home::sync_bundle(); // 맥 설치판 — 앱 묶음에 실린 서식 · 견본을 쓰는 자리(~/Library/Application Support)로
    jaenan_core::rtable::set_prefs_dir(home::root()); // 실측 매분 창(min_window) · logs/매분지연.csv
    tauri::Builder::default()
        // 두 번째로 켜면 새로 뜨지 않고 이미 떠 있는 창을 앞으로(맨 먼저 등록해야 한다)
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            use tauri::Manager;
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(api::State::default())
        .invoke_handler(tauri::generate_handler![api::api])
        .setup(|app| {
            wiki::start(app.handle().clone()); // 위키 — 고친 글 올리기(30초) · 새 판 받기(5분)
            // 화면(app.js)이 파이썬 pywebview 를 기대한다 — 같은 모양을 먼저 깔아 둔다(src/shim.js)
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("기상재난관리")
                .inner_size(1280.0, 720.0)
                .min_inner_size(1100.0, 640.0)
                .center()
                .decorations(false)
                .background_color(tauri::window::Color(0xf3, 0xf5, 0xf8, 0xff))
                .initialization_script(include_str!("shim.js"))
                .build()?;
            // 대시보드를 받아 둔 PC 면 켤 때 같이 띄운다(설정 › 대시보드 '앱을 켤 때 띄우기', 기본 켜짐)
            panels2::autostart(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("기상재난관리를 띄우지 못했습니다")
        .run(|_, e| {
            if let tauri::RunEvent::Exit = e {
                dashlocal::stop(); // 이 앱이 띄운 PC 대시보드도 내린다
            }
        });
}
