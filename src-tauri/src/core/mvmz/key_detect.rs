use super::decrypter::MvmzDecrypter;
use crate::core::model::{KeyDetectResult, MvmzHeaderConfig};
use crate::error::AppError;
use regex::Regex;
use std::fs::File;
use std::io::Read;
use std::path::Path;

const MAX_KEY_SOURCE_BYTES: u64 = 16 * 1024 * 1024;

/// Read a user-selected key source on the backend; file bytes never need to
/// make a renderer → backend round trip just to detect a key.
pub fn detect_key_from_path(path: &Path) -> Result<KeyDetectResult, AppError> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| AppError::new("invalid_path", "key source path is not valid UTF-8"))?;
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(AppError::new(
            "unsupported_file",
            "key source must be a regular file",
        ));
    }
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let limit = if matches!(ext.as_str(), "rpgmvp" | "png_") {
        32
    } else {
        MAX_KEY_SOURCE_BYTES
    };
    if limit == MAX_KEY_SOURCE_BYTES && file.metadata()?.len() > MAX_KEY_SOURCE_BYTES {
        return Err(AppError::new(
            "unsupported_file",
            "key source exceeds the 16 MiB safety limit",
        ));
    }
    let mut data = Vec::new();
    file.take(limit).read_to_end(&mut data)?;
    Ok(detect_key_from_file(file_name, &data))
}

fn try_parse_key(text: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    value
        .get("encryptionKey")?
        .as_str()
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
}

pub fn key_from_system_json(content: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(content);
    if let Some(key) = try_parse_key(&text) {
        return Some(key);
    }
    let decompressed = lz_str::decompress_from_base64(text.as_ref())?;
    let decompressed = String::from_utf16(&decompressed).ok()?;
    try_parse_key(&decompressed)
}

pub fn key_from_png(content: &[u8]) -> Option<String> {
    MvmzDecrypter::key_from_png(content, &MvmzHeaderConfig::default()).ok()
}

pub fn key_from_rpg_core(content: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(content);
    let pattern = Regex::new(r#"this\._encryptionKey ?= ?"([^"]+)""#).ok()?;
    pattern
        .captures(&text)?
        .get(1)
        .map(|value| value.as_str().to_owned())
}

pub fn detect_key_from_file(file_name: &str, data: &[u8]) -> KeyDetectResult {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_lowercase();

    if matches!(ext.as_str(), "rpgmvo" | "ogg_" | "rpgmvm" | "m4a_") {
        return KeyDetectResult {
            key: None,
            source: None,
            error: Some(AppError::new(
                "unsupported_file",
                "encrypted audio does not have a fixed plaintext header",
            )),
        };
    }

    let attempts: Vec<(&str, fn(&[u8]) -> Option<String>)> = match ext.as_str() {
        "rpgmvp" | "png_" => vec![("png_header", key_from_png)],
        "js" => vec![("rpg_core_js", key_from_rpg_core)],
        _ => vec![
            ("system_json", key_from_system_json),
            ("png_header", key_from_png),
            ("rpg_core_js", key_from_rpg_core),
        ],
    };

    for (source, attempt) in attempts {
        if let Some(key) = attempt(data) {
            return KeyDetectResult {
                key: Some(key),
                source: Some(source.into()),
                error: None,
            };
        }
    }

    KeyDetectResult {
        key: None,
        source: None,
        error: Some(AppError::new(
            "missing_key",
            "no supported encryption key source was found in this file",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::mvmz::decrypter::PNG_MAGIC_16;

    const KEY: &str = "d41d8cd98f00b204e9800998ecf8427e";

    #[test]
    fn reads_plain_and_javascript_compressed_system_json() {
        let plain = format!(r#"{{"encryptionKey":"{KEY}"}}"#);
        assert_eq!(key_from_system_json(plain.as_bytes()).as_deref(), Some(KEY));

        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../src/shared/contract-fixtures/lz-system-json.json"
        ))
        .unwrap();
        let compressed = fixture["compressed"].as_str().unwrap();
        let decompressed = lz_str::decompress_from_base64(compressed).unwrap();
        assert_eq!(
            String::from_utf16(&decompressed).unwrap(),
            fixture["input"].as_str().unwrap()
        );
        assert_eq!(
            key_from_system_json(compressed.as_bytes()).as_deref(),
            Some(KEY)
        );
    }

    #[test]
    fn reads_rpg_core_and_dispatches_single_file_detection() {
        let source =
            format!("Decrypter._encryptionKey = \"\";\nthis._encryptionKey = \"{KEY}\"; // set\n");
        assert_eq!(key_from_rpg_core(source.as_bytes()).as_deref(), Some(KEY));
        let detected = detect_key_from_file("rpg_core.js", source.as_bytes());
        assert_eq!(detected.key.as_deref(), Some(KEY));
        assert_eq!(detected.source.as_deref(), Some("rpg_core_js"));
        assert_eq!(
            detect_key_from_file("Theme.rpgmvo", b"not audio")
                .error
                .unwrap()
                .code,
            "unsupported_file"
        );
        assert!(detect_key_from_file("readme.txt", b"hello").key.is_none());
    }

    #[test]
    fn detects_a_key_from_an_encrypted_png() {
        let key = crate::core::mvmz::decrypter::hex_to_bytes(KEY).unwrap();
        let header = MvmzHeaderConfig::default();
        let mut encrypted = crate::core::mvmz::decrypter::build_fake_header(&header).unwrap();
        encrypted.extend(PNG_MAGIC_16);
        encrypted.extend([7u8; 32]);
        for index in 0..16 {
            encrypted[16 + index] ^= key[index];
        }
        let detected = detect_key_from_file("Title.rpgmvp", &encrypted);
        assert_eq!(detected.key.as_deref(), Some(KEY));
        assert_eq!(detected.source.as_deref(), Some("png_header"));
    }

    #[test]
    fn path_detection_only_needs_the_png_prefix() {
        let key = crate::core::mvmz::decrypter::hex_to_bytes(KEY).unwrap();
        let mut encrypted =
            crate::core::mvmz::decrypter::build_fake_header(&MvmzHeaderConfig::default()).unwrap();
        encrypted.extend(PNG_MAGIC_16);
        encrypted.extend([7u8; 32]);
        for index in 0..16 {
            encrypted[16 + index] ^= key[index];
        }
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Large.rpgmvp");
        std::fs::write(&path, encrypted).unwrap();
        let file = File::options().write(true).open(&path).unwrap();
        file.set_len(17 * 1024 * 1024).unwrap();
        drop(file);
        let detected = detect_key_from_path(&path).unwrap();
        assert_eq!(detected.key.as_deref(), Some(KEY));
        assert_eq!(detected.source.as_deref(), Some("png_header"));
    }
}
