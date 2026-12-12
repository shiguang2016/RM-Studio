use crate::core::indexer::decrypted_file_name;
use crate::core::model::{AssetEntry, AssetPayload, MvmzHeaderOverrides};
use crate::core::payload_stream::open_asset_payload;
use crate::error::AppError;

/// Read a complete payload for compatibility with APIs that explicitly require it.
/// Incremental preview sessions use `open_asset_payload` to avoid this allocation.
pub fn read_payload(
    asset: &AssetEntry,
    key: Option<&str>,
    header_overrides: Option<&MvmzHeaderOverrides>,
    force_ignore_header: bool,
    max_bytes: Option<u64>,
) -> Result<AssetPayload, AppError> {
    open_asset_payload(asset, key, header_overrides, force_ignore_header, max_bytes)?.read_all()
}

pub fn mime_for_ext(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "mid" | "midi" => "audio/midi",
        "webm" => "video/webm",
        "mp4" => "video/mp4",
        "ogv" => "video/ogg",
        "json" => "application/json",
        "txt" | "ini" => "text/plain",
        "csv" => "text/csv",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

pub fn output_file_name(asset: &AssetEntry, decrypted: bool) -> String {
    if decrypted
        && matches!(
            asset.ext.as_str(),
            "rpgmvp" | "png_" | "rpgmvm" | "m4a_" | "rpgmvo" | "ogg_"
        )
    {
        decrypted_file_name(&asset.name)
    } else {
        asset.name.clone()
    }
}
