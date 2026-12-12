use crate::core::model::{
    encrypted_real_ext, AssetEntry, AssetSource, MvmzHeaderConfig, MvmzHeaderOverrides,
};
use crate::core::mvmz::decrypter::{MvmzDecrypter, PNG_MAGIC_16};
use crate::core::path_safety::{prepare_output_path, prepare_output_root, OutputRoot};
use crate::core::payload::output_file_name;
use crate::core::rgss::decrypt::RgssDecryptor;
use crate::error::AppError;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const EXPORT_BUFFER_SIZE: usize = 1024 * 1024;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy)]
pub struct ExportOptions<'a> {
    pub encryption_key: Option<&'a str>,
    pub header_overrides: Option<&'a MvmzHeaderOverrides>,
    pub force_ignore_header: bool,
    /// Primarily useful for boundary testing. Values above 1 MiB are capped.
    pub buffer_size: usize,
}

impl Default for ExportOptions<'_> {
    fn default() -> Self {
        Self {
            encryption_key: None,
            header_overrides: None,
            force_ignore_header: false,
            buffer_size: EXPORT_BUFFER_SIZE,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportFailure {
    pub id: String,
    pub error: AppError,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportResult {
    pub ok: u64,
    pub failed: Vec<ExportFailure>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportProgress {
    pub done: u64,
    pub total: u64,
}

pub fn export_assets<F, P>(
    assets: &[AssetEntry],
    target_dir: &Path,
    options: ExportOptions<'_>,
    is_cancelled: F,
    mut on_progress: P,
) -> Result<ExportResult, AppError>
where
    F: Fn() -> bool,
    P: FnMut(ExportProgress),
{
    let total = assets.len() as u64;
    let mut result = ExportResult::default();
    if is_cancelled() {
        result.cancelled = true;
        return Ok(result);
    }
    if options.buffer_size == 0 {
        return Err(AppError::new(
            "invalid_argument",
            "export buffer size must be positive",
        ));
    }
    let root = prepare_output_root(target_dir)?;
    let mut buffer = vec![0u8; options.buffer_size.min(EXPORT_BUFFER_SIZE)];
    let mut done = 0u64;

    for asset in assets {
        if is_cancelled() {
            result.cancelled = true;
            break;
        }
        match export_one(asset, &root, &options, &is_cancelled, &mut buffer) {
            Ok(()) => result.ok += 1,
            Err(error) if error.code == "cancelled" => {
                result.cancelled = true;
                break;
            }
            Err(error) => result.failed.push(ExportFailure {
                id: asset.id.clone(),
                error,
            }),
        }
        done += 1;
        on_progress(ExportProgress { done, total });
        if is_cancelled() {
            result.cancelled = true;
            break;
        }
    }
    Ok(result)
}

fn export_one(
    asset: &AssetEntry,
    root: &OutputRoot,
    options: &ExportOptions<'_>,
    is_cancelled: &dyn Fn() -> bool,
    buffer: &mut [u8],
) -> Result<(), AppError> {
    let output_name = output_file_name(asset, true);
    match &asset.source {
        AssetSource::Fs { abs_path } => export_fs(
            asset,
            Path::new(abs_path),
            root,
            &output_name,
            options,
            is_cancelled,
            buffer,
        ),
        AssetSource::Rgssad {
            archive_path,
            offset,
            size,
            data_key,
        } => {
            let mut file = File::open(archive_path)?;
            let archive_size = file.metadata()?.len();
            let end = offset
                .checked_add(*size)
                .ok_or_else(|| AppError::archive("archive entry size overflow"))?;
            if end > archive_size {
                return Err(AppError::archive("archive entry extends beyond the file"));
            }
            file.seek(SeekFrom::Start(*offset))?;
            let mut decryptor = RgssDecryptor::new(*data_key);
            write_with_temp(
                root,
                &asset.container,
                &output_name,
                is_cancelled,
                |writer, buffer, cancelled| {
                    copy_chunks(&mut file, writer, *size, buffer, cancelled, |chunk, _| {
                        decryptor.decrypt_in_place(chunk);
                        Ok(())
                    })
                },
                buffer,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn export_fs(
    asset: &AssetEntry,
    path: &Path,
    root: &OutputRoot,
    output_name: &str,
    options: &ExportOptions<'_>,
    is_cancelled: &dyn Fn() -> bool,
    buffer: &mut [u8],
) -> Result<(), AppError> {
    let mut file = File::open(path)?;
    let file_size = file.metadata()?.len();
    let real_ext = encrypted_real_ext(&asset.ext);
    let header = options
        .header_overrides
        .cloned()
        .unwrap_or_default()
        .apply_to(MvmzHeaderConfig::default());

    if real_ext.is_some() {
        if let Some(key) = options.encryption_key {
            let decrypter = MvmzDecrypter::new(Some(key), header)?;
            if !decrypter.has_key() {
                return Err(AppError::new(
                    "missing_key",
                    "an encryption key is required",
                ));
            }
            let body_size = consume_fake_header(
                &mut file,
                file_size,
                &decrypter,
                !options.force_ignore_header,
            )?;
            return write_with_temp(
                root,
                &asset.container,
                output_name,
                is_cancelled,
                |writer, buffer, cancelled| {
                    copy_chunks(
                        &mut file,
                        writer,
                        body_size,
                        buffer,
                        cancelled,
                        |chunk, offset| decrypter.decrypt_body_chunk(chunk, offset),
                    )
                },
                buffer,
            );
        }

        if real_ext == Some("png") {
            if header.header_len != PNG_MAGIC_16.len() {
                return Err(AppError::new(
                    "invalid_header",
                    "PNG recovery requires a 16-byte MV/MZ header",
                ));
            }
            let decrypter = MvmzDecrypter::new(None, header.clone())?;
            let body_size = consume_fake_header(&mut file, file_size, &decrypter, true)?;
            let mut encrypted_header = [0u8; 16];
            read_exact(&mut file, &mut encrypted_header)?;
            return write_with_temp(
                root,
                &asset.container,
                output_name,
                is_cancelled,
                |writer, buffer, cancelled| {
                    writer.write_all(&PNG_MAGIC_16)?;
                    copy_chunks(
                        &mut file,
                        writer,
                        body_size - 16,
                        buffer,
                        cancelled,
                        |_, _| Ok(()),
                    )
                },
                buffer,
            );
        }

        return Err(AppError::new(
            "missing_key",
            "this encrypted asset requires an encryption key",
        ));
    }

    write_with_temp(
        root,
        &asset.container,
        output_name,
        is_cancelled,
        |writer, buffer, cancelled| {
            copy_chunks(&mut file, writer, file_size, buffer, cancelled, |_, _| {
                Ok(())
            })
        },
        buffer,
    )
}

fn consume_fake_header(
    file: &mut File,
    file_size: u64,
    decrypter: &MvmzDecrypter,
    verify_header: bool,
) -> Result<u64, AppError> {
    let header_len = decrypter.header.header_len;
    let required = (header_len as u64)
        .checked_mul(2)
        .ok_or_else(|| AppError::new("invalid_header", "header length overflow"))?;
    if file_size < required {
        return Err(AppError::truncated(
            "encrypted MV/MZ file is shorter than its header and XOR region",
        ));
    }
    let mut fake = vec![0u8; header_len];
    read_exact(file, &mut fake)?;
    if verify_header && !decrypter.verify_fake_header(&fake)? {
        return Err(AppError::new(
            "header_mismatch",
            "encrypted resource header does not match the configured signature/version/remain",
        ));
    }
    Ok(file_size - header_len as u64)
}

fn copy_chunks<R, T>(
    reader: &mut R,
    writer: &mut File,
    mut remaining: u64,
    buffer: &mut [u8],
    is_cancelled: &dyn Fn() -> bool,
    mut transform: T,
) -> Result<(), AppError>
where
    R: Read,
    T: FnMut(&mut [u8], u64) -> Result<(), AppError>,
{
    check_cancelled(is_cancelled)?;
    let mut offset = 0u64;
    while remaining > 0 {
        check_cancelled(is_cancelled)?;
        let wanted = remaining.min(buffer.len() as u64) as usize;
        let count = reader.read(&mut buffer[..wanted])?;
        if count == 0 {
            return Err(AppError::truncated("input ended during streaming export"));
        }
        transform(&mut buffer[..count], offset)?;
        writer.write_all(&buffer[..count])?;
        remaining -= count as u64;
        offset = offset
            .checked_add(count as u64)
            .ok_or_else(|| AppError::new("internal_error", "stream offset overflow"))?;
    }
    check_cancelled(is_cancelled)
}

fn write_with_temp<F>(
    root: &OutputRoot,
    container: &str,
    output_name: &str,
    is_cancelled: &dyn Fn() -> bool,
    write: F,
    buffer: &mut [u8],
) -> Result<(), AppError>
where
    F: FnOnce(&mut File, &mut [u8], &dyn Fn() -> bool) -> Result<(), AppError>,
{
    check_cancelled(is_cancelled)?;
    let output = prepare_output_path(root, container, output_name)?;
    let (temp_path, mut temp_file) =
        create_temp_file(output.absolute().parent().ok_or_else(|| {
            AppError::new("unsafe_export_path", "export destination has no parent")
        })?)?;
    let mut pending = PendingOutput {
        path: temp_path,
        committed: false,
    };

    let write_result = write(&mut temp_file, buffer, is_cancelled)
        .and_then(|_| temp_file.flush().map_err(AppError::io));
    drop(temp_file);
    write_result?;
    check_cancelled(is_cancelled)?;

    // Repeat link/containment checks immediately before replacing the destination.
    let verified_output = prepare_output_path(root, container, output_name)?;
    match fs::symlink_metadata(verified_output.absolute()) {
        Ok(metadata) if metadata.is_file() => fs::remove_file(verified_output.absolute())?,
        Ok(_) => {
            return Err(AppError::new(
                "unsafe_export_path",
                "export destination changed and is no longer a regular file",
            ))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(AppError::io(error)),
    }
    fs::rename(&pending.path, verified_output.absolute())?;
    pending.committed = true;
    Ok(())
}

fn create_temp_file(parent: &Path) -> Result<(PathBuf, File), AppError> {
    for _ in 0..128 {
        let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".rmstudio-{}-{sequence}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(AppError::io(error)),
        }
    }
    Err(AppError::new(
        "io_error",
        "could not allocate a unique export temporary file",
    ))
}

struct PendingOutput {
    path: PathBuf,
    committed: bool,
}

impl Drop for PendingOutput {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn check_cancelled(is_cancelled: &dyn Fn() -> bool) -> Result<(), AppError> {
    if is_cancelled() {
        Err(AppError::new("cancelled", "export was cancelled"))
    } else {
        Ok(())
    }
}

fn read_exact(reader: &mut File, buffer: &mut [u8]) -> Result<(), AppError> {
    reader.read_exact(buffer).map_err(|error| {
        if error.kind() == ErrorKind::UnexpectedEof {
            AppError::truncated("input ended while reading an encrypted header")
        } else {
            AppError::io(error)
        }
    })
}
