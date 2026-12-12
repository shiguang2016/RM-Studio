use crate::core::indexer::real_extension;
use crate::core::model::{
    encrypted_real_ext, AssetDescriptor, AssetEntry, AssetPayload, AssetSource, MvmzHeaderConfig,
    MvmzHeaderOverrides,
};
use crate::core::mvmz::decrypter::{MvmzDecrypter, PNG_MAGIC_16};
use crate::core::payload::mime_for_ext;
use crate::core::rgss::archive::detect_version;
use crate::core::rgss::decrypt::RgssDecryptor;
use crate::error::AppError;
use serde_json::Value;
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

/// A sequential, bounded-memory view of a decrypted asset.
///
/// Opening a reader validates metadata and encryption headers, but does not read the
/// asset body. Consumers explicitly request bounded chunks. `read_payload` remains
/// available for callers that genuinely need one contiguous allocation.
pub struct AssetPayloadReader {
    descriptor: AssetDescriptor,
    source: PayloadSource,
    remaining: u64,
    offset: u64,
}

enum PayloadSource {
    Copy {
        file: File,
        decryptor: Option<RgssDecryptor>,
    },
    Mvmz {
        file: File,
        decrypter: MvmzDecrypter,
    },
    PngRestore {
        file: File,
        prefix_offset: usize,
    },
}

pub fn open_asset_payload(
    asset: &AssetEntry,
    key: Option<&str>,
    header_overrides: Option<&MvmzHeaderOverrides>,
    force_ignore_header: bool,
    max_bytes: Option<u64>,
) -> Result<AssetPayloadReader, AppError> {
    let overrides = header_overrides.cloned().unwrap_or_default();
    let customized_header = overrides.is_customized();
    let header = overrides.apply_to(MvmzHeaderConfig::default());

    match &asset.source {
        AssetSource::Fs { abs_path } => {
            let mut file = File::open(abs_path)?;
            let original_size = file.metadata()?.len();
            let raw_limit = max_bytes.unwrap_or(original_size).min(original_size);
            let truncated = raw_limit < original_size;
            let real_ext = encrypted_real_ext(&asset.ext);

            if let Some(real_ext) = real_ext {
                if let Some(key) = key {
                    let decrypter = MvmzDecrypter::new(Some(key), header)?;
                    let header_len = decrypter.header.header_len;
                    let required = header_len
                        .checked_mul(2)
                        .ok_or_else(|| AppError::new("invalid_header", "header length overflow"))?;
                    if raw_limit < required as u64 {
                        return Err(AppError::truncated(
                            "encrypted MV/MZ file is shorter than its header and XOR region",
                        ));
                    }
                    let mut fake = vec![0u8; header_len];
                    read_exact(&mut file, &mut fake)?;
                    if !force_ignore_header && !decrypter.verify_fake_header(&fake)? {
                        return Err(AppError::new(
                            "header_mismatch",
                            "encrypted resource header does not match the configured signature/version/remain",
                        ));
                    }
                    let mut descriptor = descriptor_for(
                        asset,
                        original_size,
                        raw_limit - header_len as u64,
                        truncated,
                    );
                    if customized_header {
                        descriptor
                            .meta
                            .insert("custom_header".into(), Value::Bool(true));
                    }
                    descriptor
                        .meta
                        .insert("encryption".into(), Value::String("mvmz_aes_xor".into()));
                    descriptor
                        .meta
                        .insert("header_verified".into(), Value::Bool(!force_ignore_header));
                    Ok(AssetPayloadReader {
                        descriptor,
                        source: PayloadSource::Mvmz { file, decrypter },
                        remaining: raw_limit - header_len as u64,
                        offset: 0,
                    })
                } else if real_ext == "png" {
                    // Keep the original validation and error behavior without reading
                    // the rest of the PNG into memory.
                    let prefix_length = header
                        .header_len
                        .checked_mul(2)
                        .ok_or_else(|| AppError::new("invalid_header", "header length overflow"))?;
                    if raw_limit < prefix_length as u64 {
                        return Err(AppError::truncated(
                            "encrypted PNG is shorter than 32 bytes",
                        ));
                    }
                    let mut prefix = vec![0u8; prefix_length];
                    read_exact(&mut file, &mut prefix)?;
                    MvmzDecrypter::restore_png_header(&prefix, &header)?;
                    let mut descriptor = descriptor_for(
                        asset,
                        original_size,
                        raw_limit - header.header_len as u64,
                        truncated,
                    );
                    if customized_header {
                        descriptor
                            .meta
                            .insert("custom_header".into(), Value::Bool(true));
                    }
                    descriptor
                        .meta
                        .insert("encryption".into(), Value::String("mvmz_png_header".into()));
                    descriptor
                        .meta
                        .insert("key_source".into(), Value::String("png_header".into()));
                    Ok(AssetPayloadReader {
                        descriptor,
                        source: PayloadSource::PngRestore {
                            file,
                            prefix_offset: 0,
                        },
                        remaining: raw_limit - header.header_len as u64,
                        offset: 0,
                    })
                } else {
                    Err(AppError::new(
                        "missing_key",
                        "this encrypted asset requires an encryption key",
                    ))
                }
            } else {
                Ok(AssetPayloadReader {
                    descriptor: descriptor_for(asset, original_size, raw_limit, truncated),
                    source: PayloadSource::Copy {
                        file,
                        decryptor: None,
                    },
                    remaining: raw_limit,
                    offset: 0,
                })
            }
        }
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
            let raw_limit = max_bytes.map_or(*size, |max| max.min(*size));
            let mut descriptor = descriptor_for(asset, *size, raw_limit, raw_limit < *size);
            descriptor
                .meta
                .insert("encryption".into(), Value::String("rgssad".into()));
            descriptor.meta.insert(
                "archive_version".into(),
                Value::Number(detect_version(Path::new(archive_path))?.number().into()),
            );
            descriptor
                .meta
                .insert("archive_entry_size".into(), Value::Number((*size).into()));
            descriptor
                .meta
                .insert("archive_data_key".into(), Value::Number((*data_key).into()));
            Ok(AssetPayloadReader {
                descriptor,
                source: PayloadSource::Copy {
                    file,
                    decryptor: Some(RgssDecryptor::new(*data_key)),
                },
                remaining: raw_limit,
                offset: 0,
            })
        }
    }
}

impl AssetPayloadReader {
    pub fn descriptor(&self) -> &AssetDescriptor {
        &self.descriptor
    }

    #[cfg(test)]
    pub(crate) fn remaining(&self) -> u64 {
        self.remaining
    }

    pub fn is_finished(&self) -> bool {
        self.remaining == 0
    }

    pub fn read_chunk(&mut self, length: usize) -> Result<Vec<u8>, AppError> {
        if length == 0 {
            return Err(AppError::new(
                "invalid_argument",
                "asset data chunk length must be positive",
            ));
        }
        let wanted = (length as u64).min(self.remaining) as usize;
        if wanted == 0 {
            return Ok(Vec::new());
        }
        let mut bytes = vec![0u8; wanted];
        match &mut self.source {
            PayloadSource::Copy { file, decryptor } => {
                read_exact(file, &mut bytes)?;
                if let Some(decryptor) = decryptor {
                    decryptor.decrypt_in_place(&mut bytes);
                }
            }
            PayloadSource::Mvmz { file, decrypter } => {
                read_exact(file, &mut bytes)?;
                decrypter.decrypt_body_chunk(&mut bytes, self.offset)?;
            }
            PayloadSource::PngRestore {
                file,
                prefix_offset,
            } => {
                let prefix_count = (PNG_MAGIC_16.len() - *prefix_offset).min(wanted);
                let prefix_end = *prefix_offset + prefix_count;
                bytes[..prefix_count].copy_from_slice(&PNG_MAGIC_16[*prefix_offset..prefix_end]);
                *prefix_offset = prefix_end;
                if prefix_count < wanted {
                    read_exact(file, &mut bytes[prefix_count..])?;
                }
            }
        }
        self.remaining -= wanted as u64;
        self.offset = self
            .offset
            .checked_add(wanted as u64)
            .ok_or_else(|| AppError::new("internal_error", "asset data offset overflow"))?;
        Ok(bytes)
    }

    /// Compatibility path for APIs that explicitly require a complete payload.
    /// Preview sessions should call `read_chunk` instead.
    pub(crate) fn read_all(mut self) -> Result<AssetPayload, AppError> {
        let capacity = usize::try_from(self.descriptor.loaded_size).map_err(|_| {
            AppError::new(
                "invalid_argument",
                "asset payload is too large for this platform",
            )
        })?;
        let mut data = Vec::with_capacity(capacity);
        while !self.is_finished() {
            data.extend(self.read_chunk(1024 * 1024)?);
        }
        Ok(AssetPayload {
            data,
            descriptor: self.descriptor,
        })
    }
}

fn descriptor_for(
    asset: &AssetEntry,
    original_size: u64,
    loaded_size: u64,
    truncated: bool,
) -> AssetDescriptor {
    let mut descriptor = AssetDescriptor {
        mime: mime_for_ext(real_extension(&asset.ext)).into(),
        real_ext: real_extension(&asset.ext).into(),
        meta: Default::default(),
        original_size,
        loaded_size,
        truncated,
    };
    descriptor
        .meta
        .insert("container".into(), Value::String(asset.container.clone()));
    descriptor
        .meta
        .insert("original_size".into(), Value::Number(original_size.into()));
    descriptor
        .meta
        .insert("encrypted".into(), Value::Bool(asset.encrypted));
    if truncated {
        descriptor
            .meta
            .insert("preview_truncated".into(), Value::Bool(true));
    }
    descriptor
}

fn read_exact(reader: &mut File, buffer: &mut [u8]) -> Result<(), AppError> {
    reader.read_exact(buffer).map_err(|error| {
        if error.kind() == ErrorKind::UnexpectedEof {
            AppError::truncated("asset data ended before its declared size")
        } else {
            AppError::io(error)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::AssetType;
    use crate::core::rgss::decrypt::decrypt_data;

    const KEY: &str = "00112233445566778899aabbccddeeff";

    fn file_asset(path: &Path, name: &str, size: u64) -> AssetEntry {
        AssetEntry {
            id: name.into(),
            name: name.into(),
            container: ".".into(),
            asset_type: AssetType::Other,
            ext: name.rsplit_once('.').unwrap().1.into(),
            size,
            encrypted: true,
            source: AssetSource::Fs {
                abs_path: path.to_string_lossy().into_owned(),
            },
        }
    }

    #[test]
    fn mvmz_odd_chunks_and_preview_match_whole_decryption() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Title.rpgmvp");
        let mut plain = PNG_MAGIC_16.to_vec();
        plain.extend((0..4097).map(|index| (index % 251) as u8));
        let encrypted = MvmzDecrypter::new(Some(KEY), MvmzHeaderConfig::default())
            .unwrap()
            .encrypt(&plain)
            .unwrap();
        std::fs::write(&path, encrypted).unwrap();
        let asset = file_asset(&path, "Title.rpgmvp", 4113);

        for chunk_size in [1, 15, 16, 17, 1025] {
            let mut reader = open_asset_payload(&asset, Some(KEY), None, false, None).unwrap();
            let mut actual = Vec::new();
            while !reader.is_finished() {
                actual.extend(reader.read_chunk(chunk_size).unwrap());
            }
            assert_eq!(actual, plain, "chunk size {chunk_size}");
        }

        let preview = open_asset_payload(
            &asset,
            Some(KEY),
            None,
            false,
            Some((MvmzHeaderConfig::default().header_len + 1025) as u64),
        )
        .unwrap()
        .read_all()
        .unwrap();
        assert_eq!(preview.data, plain[..1025]);
        assert!(preview.descriptor.truncated);
        assert_eq!(preview.descriptor.loaded_size, 1025);
    }

    #[test]
    fn png_header_restore_streams_prefix_and_body() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Title.rpgmvp");
        let mut plain = PNG_MAGIC_16.to_vec();
        plain.extend((0..1025).map(|index| (index % 253) as u8));
        let encrypted = MvmzDecrypter::new(Some(KEY), MvmzHeaderConfig::default())
            .unwrap()
            .encrypt(&plain)
            .unwrap();
        std::fs::write(&path, encrypted).unwrap();
        let asset = file_asset(&path, "Title.rpgmvp", plain.len() as u64);
        let mut reader = open_asset_payload(&asset, None, None, false, None).unwrap();
        let mut actual = Vec::new();
        for length in [3, 7, 2, 29, 1000] {
            actual.extend(reader.read_chunk(length).unwrap());
        }
        assert_eq!(actual, plain);
        assert!(reader.is_finished());
    }

    #[test]
    fn rgss_stream_respects_archive_range_and_preview_limit() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Game.rgssad");
        let plain: Vec<u8> = (0..4097).map(|index| (index % 251) as u8).collect();
        let mut archive = b"RGSSAD\0\x01".to_vec();
        let offset = archive.len() as u64;
        archive.extend(decrypt_data(&plain, 0xdead_beef));
        archive.extend(b"next entry");
        std::fs::write(&path, archive).unwrap();
        let asset = AssetEntry {
            id: "entry".into(),
            name: "entry.bin".into(),
            container: "Data".into(),
            asset_type: AssetType::Other,
            ext: "bin".into(),
            size: plain.len() as u64,
            encrypted: true,
            source: AssetSource::Rgssad {
                archive_path: path.to_string_lossy().into_owned(),
                offset,
                size: plain.len() as u64,
                data_key: 0xdead_beef,
            },
        };
        let mut reader = open_asset_payload(&asset, None, None, false, Some(1025)).unwrap();
        let mut actual = Vec::new();
        while !reader.is_finished() {
            actual.extend(reader.read_chunk(31).unwrap());
        }
        assert_eq!(actual, plain[..1025]);
        assert!(reader.descriptor().truncated);
        assert_eq!(reader.descriptor().loaded_size, 1025);
    }

    #[test]
    fn empty_plain_and_short_encrypted_preview_keep_stable_boundaries() {
        let directory = tempfile::tempdir().unwrap();
        let empty_path = directory.path().join("empty.bin");
        std::fs::write(&empty_path, []).unwrap();
        let empty = file_asset(&empty_path, "empty.bin", 0);
        let mut reader = open_asset_payload(&empty, None, None, false, Some(1)).unwrap();
        assert_eq!(reader.descriptor().original_size, 0);
        assert_eq!(reader.descriptor().loaded_size, 0);
        assert!(!reader.descriptor().truncated);
        assert!(reader.read_chunk(1).unwrap().is_empty());
        assert!(reader.is_finished());

        let encrypted_path = directory.path().join("short.rpgmvp");
        let plain = [PNG_MAGIC_16.as_slice(), &[7; 64]].concat();
        let encrypted = MvmzDecrypter::new(Some(KEY), MvmzHeaderConfig::default())
            .unwrap()
            .encrypt(&plain)
            .unwrap();
        std::fs::write(&encrypted_path, encrypted).unwrap();
        let asset = file_asset(&encrypted_path, "short.rpgmvp", plain.len() as u64);
        for max_bytes in [1, 16, 31] {
            for key in [None, Some(KEY)] {
                assert_eq!(
                    open_asset_payload(&asset, key, None, false, Some(max_bytes))
                        .err()
                        .unwrap()
                        .code,
                    "truncated_file"
                );
            }
        }
        assert!(open_asset_payload(&asset, Some(KEY), None, false, Some(32)).is_ok());
        assert!(open_asset_payload(&asset, None, None, false, Some(32)).is_ok());
    }

    #[test]
    fn custom_header_descriptor_matches_streamed_decryption() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Custom.rpgmvp");
        let header = MvmzHeaderConfig {
            header_len: 20,
            signature: "00".repeat(8),
            version: "11".repeat(4),
            remain: "22".repeat(8),
        };
        let key = "00112233445566778899aabbccddeeff00112233";
        let plain = [PNG_MAGIC_16.as_slice(), &[9; 1025]].concat();
        let encrypted = MvmzDecrypter::new(Some(key), header)
            .unwrap()
            .encrypt(&plain)
            .unwrap();
        std::fs::write(&path, encrypted).unwrap();
        let overrides = MvmzHeaderOverrides {
            header_len: Some(20),
            signature: Some("00".repeat(8)),
            version: Some("11".repeat(4)),
            remain: Some("22".repeat(8)),
        };
        let asset = file_asset(&path, "Custom.rpgmvp", plain.len() as u64);
        let reader = open_asset_payload(&asset, Some(key), Some(&overrides), false, None).unwrap();
        assert_eq!(reader.descriptor().loaded_size, plain.len() as u64);
        assert_eq!(reader.descriptor().meta["custom_header"], true);
        assert_eq!(reader.descriptor().meta["header_verified"], true);
        assert_eq!(reader.read_all().unwrap().data, plain);
    }

    #[test]
    fn a_file_truncated_after_open_fails_the_chunk_read() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("asset.bin");
        std::fs::write(&path, vec![7u8; 4096]).unwrap();
        let asset = file_asset(&path, "asset.bin", 4096);
        let mut reader = open_asset_payload(&asset, None, None, false, None).unwrap();
        std::fs::write(&path, []).unwrap();
        assert_eq!(reader.read_chunk(4096).unwrap_err().code, "truncated_file");
    }
}
