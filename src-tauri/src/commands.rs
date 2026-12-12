use crate::core::job::ExportJobOptions;
use crate::core::model::{AssetEntry, KeyDetectResult, MvmzHeaderOverrides};
use crate::core::mvmz::key_detect::detect_key_from_path;
use crate::core::payload::read_payload;
use crate::core::payload_stream::open_asset_payload;
use crate::error::AppError;
use crate::events;
use crate::state::{AppState, AssetDataOptions, MAX_ASSET_DATA_CHUNK};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use tauri::{ipc::Response, AppHandle, State};

const MAX_SAFE_INTEGER: u64 = (1u64 << 53) - 1;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexRequest {
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetRequest {
    pub asset: AssetEntry,
    pub encryption_key: Option<String>,
    pub header_config: Option<MvmzHeaderOverrides>,
    #[serde(default)]
    pub force_ignore_header: bool,
    pub max_bytes: Option<u64>,
}

impl AssetRequest {
    fn validate(&self) -> Result<(), AppError> {
        validate_asset(&self.asset)?;
        validate_max_bytes(self.max_bytes)
    }

    fn data_options(&self) -> AssetDataOptions {
        AssetDataOptions {
            encryption_key: self.encryption_key.clone(),
            header_overrides: self.header_config.clone(),
            force_ignore_header: self.force_ignore_header,
            max_bytes: self.max_bytes,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub assets: Vec<AssetEntry>,
    pub target_dir: String,
    pub encryption_key: Option<String>,
    pub header_config: Option<MvmzHeaderOverrides>,
    #[serde(default)]
    pub force_ignore_header: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetDataReadRequest {
    pub job_id: String,
    pub offset: u64,
    #[serde(default = "default_chunk_length")]
    pub length: usize,
}

fn default_chunk_length() -> usize {
    MAX_ASSET_DATA_CHUNK
}

fn required_path(value: &str, label: &str) -> Result<(), AppError> {
    if value.trim().is_empty() {
        Err(AppError::new(
            "invalid_path",
            format!("{label} must not be empty"),
        ))
    } else {
        Ok(())
    }
}

fn safe_integer(value: u64, label: &str) -> Result<(), AppError> {
    if value > MAX_SAFE_INTEGER {
        Err(AppError::new(
            "invalid_argument",
            format!("{label} exceeds JavaScript's safe integer range"),
        ))
    } else {
        Ok(())
    }
}

fn validate_max_bytes(max_bytes: Option<u64>) -> Result<(), AppError> {
    if let Some(max_bytes) = max_bytes {
        if max_bytes == 0 {
            return Err(AppError::new(
                "invalid_argument",
                "max_bytes must be positive",
            ));
        }
        safe_integer(max_bytes, "max_bytes")?;
    }
    Ok(())
}

fn validate_asset(asset: &AssetEntry) -> Result<(), AppError> {
    safe_integer(asset.size, "asset size")?;
    match &asset.source {
        crate::core::model::AssetSource::Fs { abs_path } => required_path(abs_path, "asset path"),
        crate::core::model::AssetSource::Rgssad {
            archive_path,
            offset,
            size,
            ..
        } => {
            required_path(archive_path, "archive path")?;
            safe_integer(*offset, "archive offset")?;
            safe_integer(*size, "archive entry size")?;
            offset.checked_add(*size).ok_or_else(|| {
                AppError::new("archive_format_error", "archive entry size overflow")
            })?;
            Ok(())
        }
    }
}

fn join_error(error: tauri::Error) -> AppError {
    AppError::new("internal_error", error.to_string())
}

#[tauri::command]
pub fn index_game<R: tauri::Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    request: IndexRequest,
) -> Result<String, AppError> {
    required_path(&request.path, "index path")?;
    state
        .index
        .start(PathBuf::from(request.path), move |event| {
            events::emit(&app, events::INDEX_EVENT, event);
        })
}

#[tauri::command]
pub fn cancel_index(state: State<'_, AppState>, job_id: String) -> bool {
    state.index.cancel(&job_id)
}

#[tauri::command]
pub async fn get_asset_bytes(request: AssetRequest) -> Result<Response, AppError> {
    let payload = tauri::async_runtime::spawn_blocking(move || {
        request.validate()?;
        read_payload(
            &request.asset,
            request.encryption_key.as_deref(),
            request.header_config.as_ref(),
            request.force_ignore_header,
            request.max_bytes,
        )
    })
    .await
    .map_err(join_error)??;
    Ok(Response::new(payload.data))
}

#[tauri::command]
pub async fn get_asset_descriptor(
    request: AssetRequest,
) -> Result<crate::core::model::AssetDescriptor, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        request.validate()?;
        open_asset_payload(
            &request.asset,
            request.encryption_key.as_deref(),
            request.header_config.as_ref(),
            request.force_ignore_header,
            request.max_bytes,
        )
        .map(|reader| reader.descriptor().clone())
    })
    .await
    .map_err(join_error)?
}

#[tauri::command]
pub async fn detect_key_from_file(path: String) -> Result<KeyDetectResult, AppError> {
    required_path(&path, "key source path")?;
    tauri::async_runtime::spawn_blocking(move || detect_key_from_path(Path::new(&path)))
        .await
        .map_err(join_error)?
}

#[tauri::command]
pub fn export_assets<R: tauri::Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    request: ExportRequest,
) -> Result<String, AppError> {
    required_path(&request.target_dir, "export directory")?;
    if request.assets.is_empty() {
        return Err(AppError::new(
            "invalid_argument",
            "at least one asset is required for export",
        ));
    }
    for asset in &request.assets {
        validate_asset(asset)?;
    }
    state.export.start_export(
        request.assets,
        PathBuf::from(request.target_dir),
        ExportJobOptions {
            encryption_key: request.encryption_key,
            header_overrides: request.header_config,
            force_ignore_header: request.force_ignore_header,
            buffer_size: None,
        },
        move |event| events::emit(&app, events::EXPORT_EVENT, event),
    )
}

#[tauri::command]
pub fn cancel_export(state: State<'_, AppState>, job_id: String) -> bool {
    state.export.cancel(&job_id)
}

#[tauri::command]
pub fn start_asset_data<R: tauri::Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    request: AssetRequest,
) -> Result<String, AppError> {
    request.validate()?;
    state.asset_data.start(
        request.asset.clone(),
        request.data_options(),
        move |event| events::emit(&app, events::ASSET_DATA_EVENT, event),
    )
}

#[tauri::command]
pub async fn read_asset_data(
    state: State<'_, AppState>,
    request: AssetDataReadRequest,
) -> Result<Response, AppError> {
    if request.job_id.trim().is_empty() {
        return Err(AppError::new(
            "invalid_argument",
            "job_id must not be empty",
        ));
    }
    safe_integer(request.offset, "asset data offset")?;
    let manager = state.asset_data.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        manager.read(&request.job_id, request.offset, request.length)
    })
    .await
    .map_err(join_error)??;
    Ok(Response::new(bytes))
}

#[tauri::command]
pub fn cancel_asset_data(state: State<'_, AppState>, job_id: String) -> bool {
    state.asset_data.cancel(&job_id)
}
