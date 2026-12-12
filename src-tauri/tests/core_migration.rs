use rm_studio_tauri::core::indexer::{index_path, source_id};
use rm_studio_tauri::core::model::{
    AssetEntry, AssetSource, AssetType, GameEngine, IndexResult, MvmzHeaderConfig,
    MvmzHeaderOverrides,
};
use rm_studio_tauri::core::mvmz::decrypter::{hex_to_bytes, MvmzDecrypter};
use rm_studio_tauri::core::payload::{output_file_name, read_payload};
use rm_studio_tauri::core::rgss::decrypt::decrypt_data;
use serde::Deserialize;
use serde_json::Value;
use std::fs;
use std::path::Path;

#[derive(Deserialize)]
struct Fixtures {
    ids: IdFixture,
    mvmz: MvmzFixture,
    rgss: RgssFixture,
}

#[derive(Deserialize)]
struct IdFixture {
    fs: String,
    rgssad: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MvmzFixture {
    key: String,
    plain_png: String,
    encrypted_png: String,
    plain_ogg: String,
    encrypted_ogg: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RgssFixture {
    entries: Vec<ArchiveEntryFixture>,
    v1_archive: String,
    v3_archive: String,
    rolling: RollingFixture,
}

#[derive(Deserialize)]
struct ArchiveEntryFixture {
    name: String,
    plain: String,
}

#[derive(Deserialize)]
struct RollingFixture {
    key: u32,
    plain: String,
    encrypted: String,
}

fn fixtures() -> Fixtures {
    serde_json::from_str(include_str!(
        "../../src/shared/contract-fixtures/core-vectors.json"
    ))
    .unwrap()
}

fn bytes(hex: &str) -> Vec<u8> {
    hex_to_bytes(hex).unwrap()
}

fn write(path: &Path, data: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

fn asset<'a>(index: &'a IndexResult, name: &str) -> &'a AssetEntry {
    index
        .assets
        .iter()
        .find(|asset| asset.name == name)
        .unwrap_or_else(|| panic!("missing indexed asset {name}"))
}

#[test]
fn typescript_mvmz_vectors_match_directory_index_and_payloads() {
    let fixture = fixtures();
    let directory = tempfile::tempdir().unwrap();
    let game = directory.path().join("mv-game");
    write(&game.join("package.json"), b"{}");
    write(
        &game.join("www/data/System.json"),
        format!(
            r#"{{"encryptionKey":"{}","hasEncryptedImages":true,"hasEncryptedAudio":true}}"#,
            fixture.mvmz.key
        ),
    );
    write(
        &game.join("www/data/Map001.json"),
        br#"{"data":[1,2,3],"width":1}"#,
    );
    write(
        &game.join("www/img/titles1/Title.rpgmvp"),
        bytes(&fixture.mvmz.encrypted_png),
    );
    write(
        &game.join("www/audio/bgm/Theme.rpgmvo"),
        bytes(&fixture.mvmz.encrypted_ogg),
    );

    let index = index_path(&game).unwrap();
    assert_eq!(index.engine, GameEngine::Mv);
    assert_eq!(
        index.encryption_key.as_deref(),
        Some(fixture.mvmz.key.as_str())
    );
    assert_eq!(index.assets.len(), 5);
    assert!(index.warnings.is_empty());

    let title = asset(&index, "Title.rpgmvp");
    assert_eq!(title.asset_type, AssetType::Texture);
    assert_eq!(title.container, "www/img/titles1");
    assert!(title.encrypted);
    assert_eq!(asset(&index, "package.json").container, ".");
    let title_id = title.id.clone();
    assert_eq!(
        asset(&index_path(&game).unwrap(), "Title.rpgmvp").id,
        title_id
    );

    let png = read_payload(title, Some(&fixture.mvmz.key), None, false, None).unwrap();
    assert_eq!(png.data, bytes(&fixture.mvmz.plain_png));
    assert_eq!(png.descriptor.mime, "image/png");
    assert_eq!(png.descriptor.real_ext, "png");

    let restored = read_payload(title, None, None, false, None).unwrap();
    assert_eq!(restored.data, bytes(&fixture.mvmz.plain_png));
    assert_eq!(
        restored.descriptor.meta.get("key_source"),
        Some(&Value::String("png_header".into()))
    );

    let theme = asset(&index, "Theme.rpgmvo");
    let ogg = read_payload(theme, Some(&fixture.mvmz.key), None, false, None).unwrap();
    assert_eq!(ogg.data, bytes(&fixture.mvmz.plain_ogg));
    assert_eq!(ogg.descriptor.mime, "audio/ogg");
    assert_eq!(
        read_payload(theme, None, None, false, None)
            .unwrap_err()
            .code,
        "missing_key"
    );

    let map = read_payload(
        asset(&index, "Map001.json"),
        Some(&fixture.mvmz.key),
        None,
        false,
        None,
    )
    .unwrap();
    assert_eq!(map.descriptor.mime, "application/json");
    assert_eq!(map.data, br#"{"data":[1,2,3],"width":1}"#);

    // A real PNG is larger than 32 bytes; key fallback must read its prefix rather
    // than rejecting the whole file for exceeding the prefix buffer size.
    fs::remove_file(game.join("www/data/System.json")).unwrap();
    let fallback = index_path(&game).unwrap();
    assert_eq!(
        fallback.encryption_key.as_deref(),
        Some(fixture.mvmz.key.as_str())
    );
}

#[test]
fn mz_deployed_directory_uses_root_data_and_encrypted_extensions() {
    let fixture = fixtures();
    let directory = tempfile::tempdir().unwrap();
    let game = directory.path().join("mz-game");
    write(
        &game.join("data/System.json"),
        format!(r#"{{"encryptionKey":"{}"}}"#, fixture.mvmz.key),
    );
    write(
        &game.join("img/titles1/Title.png_"),
        bytes(&fixture.mvmz.encrypted_png),
    );
    write(
        &game.join("audio/bgm/Theme.ogg_"),
        bytes(&fixture.mvmz.encrypted_ogg),
    );

    let index = index_path(&game).unwrap();
    assert_eq!(index.engine, GameEngine::Mz);
    assert_eq!(
        index.encryption_key.as_deref(),
        Some(fixture.mvmz.key.as_str())
    );
    assert!(index.warnings.is_empty());

    let title = asset(&index, "Title.png_");
    assert!(title.encrypted);
    assert_eq!(output_file_name(title, true), "Title.png");
    assert_eq!(
        read_payload(title, Some(&fixture.mvmz.key), None, false, None)
            .unwrap()
            .data,
        bytes(&fixture.mvmz.plain_png)
    );

    let theme = asset(&index, "Theme.ogg_");
    assert!(theme.encrypted);
    assert_eq!(output_file_name(theme, true), "Theme.ogg");
    assert_eq!(
        read_payload(theme, Some(&fixture.mvmz.key), None, false, None)
            .unwrap()
            .data,
        bytes(&fixture.mvmz.plain_ogg)
    );
}

#[test]
fn custom_headers_force_ignore_and_invalid_png_errors_are_explicit() {
    let fixture = fixtures();
    let directory = tempfile::tempdir().unwrap();
    let game = directory.path().join("custom-header");
    let plain = bytes(&fixture.mvmz.plain_png);
    let mut custom = MvmzHeaderConfig::default();
    custom.signature = "5250474d560000ff".into();
    let encrypted = MvmzDecrypter::new(Some(&fixture.mvmz.key), custom.clone())
        .unwrap()
        .encrypt(&plain)
        .unwrap();
    write(&game.join("package.json"), b"{}");
    write(&game.join("www/img/Custom.rpgmvp"), encrypted);

    let index = index_path(&game).unwrap();
    let asset = asset(&index, "Custom.rpgmvp");
    assert_eq!(
        read_payload(asset, Some(&fixture.mvmz.key), None, false, None)
            .unwrap_err()
            .code,
        "header_mismatch"
    );
    assert_eq!(
        read_payload(asset, None, None, false, None)
            .unwrap_err()
            .code,
        "header_mismatch"
    );
    assert_eq!(
        read_payload(asset, Some(&fixture.mvmz.key), None, true, None)
            .unwrap()
            .data,
        plain
    );

    let overrides = MvmzHeaderOverrides {
        signature: Some(custom.signature),
        ..MvmzHeaderOverrides::default()
    };
    let payload = read_payload(
        asset,
        Some(&fixture.mvmz.key),
        Some(&overrides),
        false,
        None,
    )
    .unwrap();
    assert_eq!(payload.data, plain);
    assert_eq!(
        payload.descriptor.meta.get("custom_header"),
        Some(&Value::Bool(true))
    );

    let invalid = MvmzHeaderOverrides {
        header_len: Some(15),
        ..MvmzHeaderOverrides::default()
    };
    assert_eq!(
        read_payload(asset, Some(&fixture.mvmz.key), Some(&invalid), false, None,)
            .unwrap_err()
            .code,
        "invalid_header"
    );
}

#[test]
fn plain_payload_preview_is_bounded_without_changing_full_reads() {
    let directory = tempfile::tempdir().unwrap();
    let game = directory.path().join("plain-game");
    let text = "abcdefgh".repeat(512);
    write(&game.join("www/notes/large.txt"), text.as_bytes());
    let index = index_path(&game).unwrap();
    assert!(index.warnings.is_empty());
    let asset = asset(&index, "large.txt");

    let preview = read_payload(asset, None, None, false, Some(128)).unwrap();
    assert_eq!(preview.data, text.as_bytes()[..128]);
    assert_eq!(preview.descriptor.original_size, 4096);
    assert_eq!(preview.descriptor.loaded_size, 128);
    assert!(preview.descriptor.truncated);
    assert_eq!(
        preview.descriptor.meta.get("preview_truncated"),
        Some(&Value::Bool(true))
    );

    let full = read_payload(asset, None, None, false, None).unwrap();
    assert_eq!(full.data, text.as_bytes());
    assert_eq!(full.descriptor.loaded_size, 4096);
    assert!(!full.descriptor.truncated);
}

#[test]
fn typescript_rgss_archives_match_index_payload_and_preview() {
    let fixture = fixtures();
    let directory = tempfile::tempdir().unwrap();
    let v1 = bytes(&fixture.rgss.v1_archive);
    let mut v2 = v1.clone();
    v2[7] = 2;

    for (file_name, archive, engine, version) in [
        ("Game.rgssad", v1, GameEngine::Xp, 1),
        ("Game.rgss2a", v2, GameEngine::Vx, 2),
        (
            "Game.rgss3a",
            bytes(&fixture.rgss.v3_archive),
            GameEngine::Vxace,
            3,
        ),
    ] {
        let path = directory.path().join(file_name);
        write(&path, archive);
        let index = index_path(&path).unwrap();
        assert_eq!(index.engine, engine);
        assert_eq!(index.assets.len(), fixture.rgss.entries.len());
        assert_eq!(
            index
                .warnings
                .iter()
                .any(|warning| warning.code == "archive_v2_unverified"),
            version == 2
        );

        for expected in &fixture.rgss.entries {
            let name = expected.name.rsplit('/').next().unwrap();
            let asset = asset(&index, name);
            let plain = bytes(&expected.plain);
            assert_eq!(
                asset.container,
                format!("{file_name}/{}", expected.name.rsplit_once('/').unwrap().0)
            );
            let payload = read_payload(asset, None, None, false, None).unwrap();
            assert_eq!(payload.data, plain, "{file_name}: {}", expected.name);
            assert_eq!(
                payload
                    .descriptor
                    .meta
                    .get("archive_version")
                    .and_then(Value::as_u64),
                Some(version)
            );

            let preview = read_payload(asset, None, None, false, Some(5)).unwrap();
            assert_eq!(preview.data, plain[..5]);
            assert!(preview.descriptor.truncated);
        }
    }

    // The v2 case above is a constructed compatibility vector only, not a claim
    // that a real VX game sample has been validated.
}

#[test]
fn stable_ids_and_rolling_decryption_match_typescript_vectors() {
    let fixture = fixtures();
    assert_eq!(
        source_id(
            &AssetSource::Fs {
                abs_path: "C:/game/www/img/Title.rpgmvp".into(),
            },
            None,
        ),
        fixture.ids.fs
    );
    assert_eq!(
        source_id(
            &AssetSource::Rgssad {
                archive_path: "C:/game/Game.rgss3a".into(),
                offset: 123,
                size: 456,
                data_key: 7,
            },
            Some("Graphics/Pictures/title.png"),
        ),
        fixture.ids.rgssad
    );

    let encrypted = bytes(&fixture.rgss.rolling.encrypted);
    let plain = bytes(&fixture.rgss.rolling.plain);
    assert_eq!(decrypt_data(&encrypted, fixture.rgss.rolling.key), plain);
    assert_eq!(decrypt_data(&plain, fixture.rgss.rolling.key), encrypted);
}

#[test]
fn malformed_inputs_fail_without_large_allocations() {
    let directory = tempfile::tempdir().unwrap();
    let plain = directory.path().join("notes.txt");
    write(&plain, b"not an archive");
    assert_eq!(index_path(&plain).unwrap_err().code, "unsupported_file");

    let mut oversized_v1 = b"RGSSAD\0\x01".to_vec();
    oversized_v1.extend((u32::MAX ^ 0xdead_cafeu32).to_le_bytes());
    let v1_path = directory.path().join("oversized.rgssad");
    write(&v1_path, oversized_v1);
    assert_eq!(
        index_path(&v1_path).unwrap_err().code,
        "archive_format_error"
    );

    let seed = 0x1234_5678u32;
    let struct_key = seed.wrapping_mul(9).wrapping_add(3);
    let mut oversized_v3 = b"RGSSAD\0\x03".to_vec();
    oversized_v3.extend(seed.to_le_bytes());
    for value in [12, 0, 7, 4097] {
        oversized_v3.extend((value ^ struct_key).to_le_bytes());
    }
    let v3_path = directory.path().join("oversized.rgss3a");
    write(&v3_path, oversized_v3);
    assert_eq!(
        index_path(&v3_path).unwrap_err().code,
        "archive_format_error"
    );
}

#[cfg(unix)]
#[test]
fn non_utf8_asset_paths_return_invalid_path() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let directory = tempfile::tempdir().unwrap();
    let path = directory
        .path()
        .join(OsString::from_vec(vec![b'b', b'a', b'd', 0xff]));
    fs::write(path, b"data").unwrap();
    assert_eq!(
        index_path(directory.path()).unwrap_err().code,
        "invalid_path"
    );
}
