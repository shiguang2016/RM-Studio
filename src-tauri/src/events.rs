use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const INDEX_EVENT: &str = "index://event";
pub const EXPORT_EVENT: &str = "export://event";
pub const ASSET_DATA_EVENT: &str = "asset-data://event";

pub fn emit<R: tauri::Runtime>(app: &AppHandle<R>, event: &str, payload: impl Serialize + Clone) {
    if let Err(error) = app.emit(event, payload) {
        eprintln!("failed to emit {event}: {error}");
    }
}
