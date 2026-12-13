pub mod commands;
pub mod config;
pub mod decoder;
pub mod fileops;
pub mod format;
pub mod mcp;
pub mod protocol;
pub mod scanner;
pub mod similar;
pub mod state;
pub mod usage;

use state::AppState;
use std::sync::atomic::Ordering;
use tauri::{Emitter, Manager, WindowEvent};

/// 閉じるボタンなどでウィンドウを閉じようとしたときに画面へ送るイベント
pub const CLOSE_REQUESTED_EVENT: &str = "lumiwake://close-requested";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_asynchronous_uri_scheme_protocol(protocol::SCHEME, protocol::handle)
        .setup(|app| {
            let config_path = app.path().app_config_dir()?.join("config.toml");
            let cache_path = app.path().app_cache_dir()?.join("similar-cache.json");
            let usage_path = app.path().app_data_dir()?.join("usage.json");
            app.manage(AppState::new(config_path, cache_path, usage_path));
            watch_config_file(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // 削除予定の確認が済むまでは閉じず、画面に確認ダイアログを出させる
                let allowed = window.state::<AppState>().allow_exit.load(Ordering::SeqCst);
                if !allowed {
                    api.prevent_close();
                    let _ = window.emit(CLOSE_REQUESTED_EVENT, ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::validate_config,
            commands::save_config,
            commands::reload_config,
            commands::forget_source,
            commands::set_view_mode,
            commands::set_show_paths,
            commands::open_config_file,
            commands::open_location,
            commands::list_subfolders,
            commands::start_session,
            commands::get_session,
            commands::perform,
            commands::resolve_conflict,
            commands::cancel_conflict,
            commands::undo,
            commands::navigate,
            commands::jump_to,
            commands::list_items,
            commands::start_similar_scan,
            commands::similar_status,
            commands::similar_groups,
            commands::delete_similar,
            commands::keep_only,
            commands::image_info,
            commands::pending_deletions,
            commands::finalize_and_exit,
            commands::exit_app,
            commands::save_similar_cache,
            commands::keep_reference,
        ])
        .run(tauri::generate_context!())
        .expect("Lumiwake の起動に失敗しました");
}

/// 設定ファイルが外部（AI の MCP など）で変更されたら、画面に知らせる（2 秒ごとに確かめる）。
/// 同じ変更では 1 回だけ知らせる
fn watch_config_file(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut notified: Option<String> = None;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            match app.state::<AppState>().external_config_change() {
                Some(text) if notified.as_ref() != Some(&text) => {
                    let _ = app.emit("lumiwake://config-changed", ());
                    notified = Some(text);
                }
                Some(_) => {}
                None => notified = None,
            }
        }
    });
}
