pub mod commands;
pub mod core;
pub mod error;
pub mod events;
pub mod state;

use crate::error::AppError;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tauri::{ipc::Response, AppHandle, Emitter, State};

#[derive(Default)]
struct ProbeState {
    cancelled: Arc<AtomicBool>,
}

#[tauri::command]
async fn read_binary(path: String) -> Result<Response, AppError> {
    let bytes = tauri::async_runtime::spawn_blocking(move || std::fs::read(path))
        .await
        .map_err(|error| AppError::new("internal_error", error.to_string()))?
        .map_err(AppError::io)?;
    Ok(Response::new(bytes))
}

#[tauri::command]
fn start_probe_job<R: tauri::Runtime>(
    app: AppHandle<R>,
    state: State<'_, ProbeState>,
) -> Result<(), AppError> {
    state.cancelled.store(false, Ordering::SeqCst);
    let cancelled = Arc::clone(&state.cancelled);
    std::thread::spawn(move || {
        for done in 1..=100u64 {
            if cancelled.load(Ordering::SeqCst) {
                let _ = app.emit("probe://cancelled", ());
                return;
            }
            let _ = app.emit("probe://progress", done);
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        let _ = app.emit("probe://complete", ());
    });
    Ok(())
}

#[tauri::command]
fn cancel_probe_job(state: State<'_, ProbeState>) -> bool {
    state.cancelled.store(true, Ordering::SeqCst);
    true
}

pub fn configure<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder
        .manage(ProbeState::default())
        .manage(state::AppState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            read_binary,
            start_probe_job,
            cancel_probe_job,
            commands::index_game,
            commands::cancel_index,
            commands::get_asset_bytes,
            commands::get_asset_descriptor,
            commands::detect_key_from_file,
            commands::export_assets,
            commands::cancel_export,
            commands::start_asset_data,
            commands::read_asset_data,
            commands::cancel_asset_data
        ])
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    configure(tauri::Builder::default())
        .run(tauri::generate_context!())
        .expect("error while running RM Studio");
}
