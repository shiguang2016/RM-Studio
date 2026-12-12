use crate::core::detect::{detect_engine, detect_engine_from_archive};
use crate::core::model::{
    asset_type_for_ext, encrypted_real_ext, AssetEntry, AssetSource, IndexResult, MvmzHeaderConfig,
    Warning,
};
use crate::core::mvmz::decrypter::MvmzDecrypter;
use crate::core::mvmz::key_detect::{key_from_rpg_core, key_from_system_json};
use crate::core::rgss::archive::parse_archive_with_cancel;
use crate::error::AppError;
use sha1::{Digest, Sha1};
use std::fs;
use std::io::Read;
use std::path::Path;

pub fn index_path(target: &Path) -> Result<IndexResult, AppError> {
    index_path_with_cancel(target, || false, |_| {})
}

/// Cooperative cancellation belongs to the pure Core; the command layer only
/// owns the atomic flag and translates progress into task events.
pub fn index_path_with_cancel(
    target: &Path,
    is_cancelled: impl Fn() -> bool,
    mut on_progress: impl FnMut(u64),
) -> Result<IndexResult, AppError> {
    if is_cancelled() {
        return Err(AppError::new("cancelled", "indexing was cancelled"));
    }
    let metadata = fs::metadata(target)?;
    let root = path_utf8(target)?;
    if metadata.is_file() {
        let ext = extension(target);
        if matches!(ext.as_str(), "rgssad" | "rgss2a" | "rgss3a") {
            return index_archive(target, root, &is_cancelled, &mut on_progress);
        }
        return Err(AppError::new(
            "unsupported_file",
            "only RGSSAD/RGSS2A/RGSS3A archives can be indexed directly",
        ));
    }
    if !metadata.is_dir() {
        return Err(AppError::new(
            "unsupported_file",
            "target is not a regular file or directory",
        ));
    }
    index_directory(target, root, &is_cancelled, &mut on_progress)
}

fn index_directory(
    root_path: &Path,
    root: String,
    is_cancelled: &dyn Fn() -> bool,
    on_progress: &mut dyn FnMut(u64),
) -> Result<IndexResult, AppError> {
    let engine = detect_engine(root_path);
    let encryption_key = key_from_system(root_path);
    let mut first_encrypted_image = None;
    let mut warnings = Vec::new();
    let mut assets = Vec::new();
    let mut directories = vec![root_path.to_path_buf()];
    while let Some(directory) = directories.pop() {
        if is_cancelled() {
            return Err(AppError::new("cancelled", "indexing was cancelled"));
        }
        let mut children = fs::read_dir(&directory)?.collect::<Result<Vec<_>, _>>()?;
        children.sort_by_key(|entry| entry.file_name());
        for entry in children.into_iter().rev() {
            if is_cancelled() {
                return Err(AppError::new("cancelled", "indexing was cancelled"));
            }
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                directories.push(path);
            } else if file_type.is_file() {
                if encryption_key.is_none()
                    && first_encrypted_image.is_none()
                    && matches!(extension(&path).as_str(), "rpgmvp" | "png_")
                {
                    first_encrypted_image = Some(path.clone());
                }
                assets.push(make_fs_entry(root_path, &path, entry.metadata()?.len())?);
                on_progress(assets.len() as u64);
            }
        }
    }
    let encryption_key = encryption_key
        .or_else(|| detect_key_after_scan(root_path, first_encrypted_image.as_deref()));
    if encryption_key.is_none() && assets.iter().any(|asset| asset.encrypted) {
        warnings.push(Warning::new("missing_key"));
    }
    Ok(IndexResult {
        engine,
        root,
        assets,
        encryption_key,
        warnings,
    })
}

fn index_archive(
    path: &Path,
    root: String,
    is_cancelled: &dyn Fn() -> bool,
    on_progress: &mut dyn FnMut(u64),
) -> Result<IndexResult, AppError> {
    let archive = parse_archive_with_cancel(path, is_cancelled)?;
    let archive_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| AppError::new("invalid_path", "archive path is not valid UTF-8"))?
        .to_owned();
    let abs_path = path_utf8(path)?;
    let ext = extension(path);
    let mut warnings = Vec::new();
    if archive.version.number() == 2 {
        warnings.push(Warning::new("archive_v2_unverified"));
    }
    let mut assets = Vec::with_capacity(archive.entries.len());
    for entry in archive.entries {
        let ext = entry
            .name
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_lowercase())
            .unwrap_or_default();
        let name = entry
            .name
            .rsplit('/')
            .next()
            .unwrap_or(&entry.name)
            .to_owned();
        let container = format!(
            "{archive_name}{}",
            entry
                .name
                .rsplit_once('/')
                .map(|(parent, _)| format!("/{parent}"))
                .unwrap_or_default()
        );
        assets.push(make_asset(
            name,
            container,
            ext,
            entry.size,
            true,
            AssetSource::Rgssad {
                archive_path: abs_path.clone(),
                offset: entry.offset,
                size: entry.size,
                data_key: entry.data_key,
            },
            Some(&entry.name),
        ));
        on_progress(assets.len() as u64);
    }
    if is_cancelled() {
        return Err(AppError::new("cancelled", "indexing was cancelled"));
    }
    Ok(IndexResult {
        engine: detect_engine_from_archive(&ext),
        root,
        assets,
        encryption_key: None,
        warnings,
    })
}

fn make_fs_entry(root: &Path, path: &Path, size: u64) -> Result<AssetEntry, AppError> {
    let ext = extension(path);
    let abs_path = path_utf8(path)?;
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| AppError::new("invalid_path", "file name is not valid UTF-8"))?
        .to_owned();
    let relative_parent = path
        .parent()
        .and_then(|parent| parent.strip_prefix(root).ok())
        .map(path_utf8)
        .transpose()?
        .unwrap_or_default()
        .replace('\\', "/");
    let container = if relative_parent.is_empty() {
        ".".into()
    } else {
        relative_parent
    };
    let encrypted = encrypted_real_ext(&ext).is_some();
    Ok(make_asset(
        name,
        container,
        ext,
        size,
        encrypted,
        AssetSource::Fs { abs_path },
        None,
    ))
}

fn make_asset(
    name: String,
    container: String,
    ext: String,
    size: u64,
    encrypted: bool,
    source: AssetSource,
    archive_entry_name: Option<&str>,
) -> AssetEntry {
    AssetEntry {
        id: source_id(&source, archive_entry_name),
        name,
        container,
        asset_type: asset_type_for_ext(&ext),
        ext,
        size,
        encrypted,
        source,
    }
}

pub fn source_id(source: &AssetSource, archive_entry_name: Option<&str>) -> String {
    let input = match source {
        AssetSource::Fs { abs_path } => format!("fs:{abs_path}"),
        AssetSource::Rgssad { archive_path, .. } => {
            format!(
                "rgssad:{archive_path}:{}",
                archive_entry_name.unwrap_or_default()
            )
        }
    };
    let digest = Sha1::digest(input.as_bytes());
    digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn key_from_system(root: &Path) -> Option<String> {
    for candidate in [
        root.join("data/System.json"),
        root.join("www/data/System.json"),
    ] {
        if candidate.is_file() {
            if let Ok(Some(data)) = read_limited(&candidate, 16 * 1024 * 1024) {
                if let Some(key) = key_from_system_json(&data) {
                    return Some(key);
                }
            }
        }
    }
    None
}

fn detect_key_after_scan(root: &Path, image: Option<&Path>) -> Option<String> {
    if let Some(image) = image {
        if let Ok(data) = read_prefix(image, 32) {
            if let Ok(key) = MvmzDecrypter::key_from_png(&data, &MvmzHeaderConfig::default()) {
                return Some(key);
            }
        }
    }
    for candidate in [root.join("js/rpg_core.js"), root.join("www/js/rpg_core.js")] {
        if candidate.is_file() {
            if let Ok(Some(data)) = read_limited(&candidate, 16 * 1024 * 1024) {
                if let Some(key) = key_from_rpg_core(&data) {
                    return Some(key);
                }
            }
        }
    }
    None
}

fn read_prefix(path: &Path, max_bytes: u64) -> std::io::Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    let mut data = Vec::new();
    file.take(max_bytes).read_to_end(&mut data)?;
    Ok(data)
}

fn read_limited(path: &Path, max_bytes: u64) -> std::io::Result<Option<Vec<u8>>> {
    let file = fs::File::open(path)?;
    if file.metadata()?.len() > max_bytes {
        return Ok(None);
    }
    let mut data = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut data)?;
    Ok(Some(data))
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_lowercase()
}

fn path_utf8(path: &Path) -> Result<String, AppError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| AppError::new("invalid_path", "path is not valid UTF-8"))
}

pub fn decrypted_file_name(name: &str) -> String {
    let lower = name.to_lowercase();
    if lower.ends_with("_") {
        return name[..name.len() - 1].to_owned();
    }
    if lower.ends_with(".rpgmvp") {
        return format!("{}.png", &name[..name.len() - ".rpgmvp".len()]);
    }
    if lower.ends_with(".rpgmvm") {
        return format!("{}.m4a", &name[..name.len() - ".rpgmvm".len()]);
    }
    if lower.ends_with(".rpgmvo") {
        return format!("{}.ogg", &name[..name.len() - ".rpgmvo".len()]);
    }
    name.to_owned()
}

pub fn real_extension(ext: &str) -> &str {
    encrypted_real_ext(ext).unwrap_or(ext)
}
