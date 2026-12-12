use rm_studio_tauri::core::exporter::{
    export_assets, ExportOptions, ExportProgress, EXPORT_BUFFER_SIZE,
};
use rm_studio_tauri::core::indexer::index_path;
use rm_studio_tauri::core::model::{AssetEntry, AssetSource, AssetType, MvmzHeaderConfig};
use rm_studio_tauri::core::mvmz::decrypter::{hex_to_bytes, MvmzDecrypter};
use rm_studio_tauri::core::rgss::decrypt::decrypt_data;
use serde::Deserialize;
use std::cell::Cell;
use std::fs;
use std::path::Path;

#[derive(Deserialize)]
struct Fixtures {
    mvmz: MvmzFixture,
    rgss: RgssFixture,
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
}

#[derive(Deserialize)]
struct ArchiveEntryFixture {
    name: String,
    plain: String,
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

fn assert_no_temp_files(directory: &Path) {
    if !directory.exists() {
        return;
    }
    for entry in fs::read_dir(directory).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        assert!(
            !name.to_string_lossy().starts_with(".rmstudio-"),
            "temporary file remains at {}",
            entry.path().display()
        );
        if entry.file_type().unwrap().is_dir() {
            assert_no_temp_files(&entry.path());
        }
    }
}

fn file_asset(path: &Path, name: &str) -> AssetEntry {
    AssetEntry {
        id: name.into(),
        name: name.into(),
        container: ".".into(),
        asset_type: AssetType::Other,
        ext: "bin".into(),
        size: path.metadata().unwrap().len(),
        encrypted: false,
        source: AssetSource::Fs {
            abs_path: path.to_str().unwrap().into(),
        },
    }
}

#[test]
fn streams_mvmz_and_plain_files_with_failure_isolation() {
    let fixture = fixtures();
    let directory = tempfile::tempdir().unwrap();
    let game = directory.path().join("game");
    let output = directory.path().join("out");
    write(&game.join("package.json"), b"{}");
    write(
        &game.join("www/data/System.json"),
        format!(r#"{{"encryptionKey":"{}"}}"#, fixture.mvmz.key),
    );
    write(
        &game.join("www/img/Title.rpgmvp"),
        bytes(&fixture.mvmz.encrypted_png),
    );
    write(
        &game.join("www/audio/Theme.rpgmvo"),
        bytes(&fixture.mvmz.encrypted_ogg),
    );
    let large: Vec<u8> = (0..EXPORT_BUFFER_SIZE * 2 + 37)
        .map(|index| (index.wrapping_mul(37).wrapping_add(11) & 0xff) as u8)
        .collect();
    write(&game.join("www/large.bin"), &large);

    let mut custom_header = MvmzHeaderConfig::default();
    custom_header.signature = "5250474d560000ff".into();
    let custom = MvmzDecrypter::new(Some(&fixture.mvmz.key), custom_header)
        .unwrap()
        .encrypt(&bytes(&fixture.mvmz.plain_png))
        .unwrap();
    write(&game.join("www/img/Custom.rpgmvp"), custom);

    let index = index_path(&game).unwrap();
    // Existing regular files must be replaced on Windows as well as Unix.
    write(&output.join("www/img/Title.png"), b"old contents");
    let mut progress = Vec::new();
    let result = export_assets(
        &index.assets,
        &output,
        ExportOptions {
            encryption_key: Some(&fixture.mvmz.key),
            buffer_size: 16_381,
            ..ExportOptions::default()
        },
        || false,
        |event| progress.push(event),
    )
    .unwrap();

    assert_eq!(result.ok as usize, index.assets.len() - 1);
    assert_eq!(result.failed.len(), 1);
    assert_eq!(result.failed[0].error.code, "header_mismatch");
    assert!(!result.cancelled);
    assert_eq!(
        fs::read(output.join("www/img/Title.png")).unwrap(),
        bytes(&fixture.mvmz.plain_png)
    );
    assert_eq!(
        fs::read(output.join("www/audio/Theme.ogg")).unwrap(),
        bytes(&fixture.mvmz.plain_ogg)
    );
    assert_eq!(fs::read(output.join("www/large.bin")).unwrap(), large);
    assert!(!output.join("www/img/Custom.png").exists());
    assert_eq!(progress.len(), index.assets.len());
    assert_eq!(
        progress.last(),
        Some(&ExportProgress {
            done: index.assets.len() as u64,
            total: index.assets.len() as u64,
        })
    );
    assert_no_temp_files(&output);
}

#[test]
fn streams_no_key_png_and_isolates_missing_audio_key() {
    let fixture = fixtures();
    let directory = tempfile::tempdir().unwrap();
    let game = directory.path().join("game");
    let output = directory.path().join("out");
    write(&game.join("package.json"), b"{}");
    write(
        &game.join("www/Title.rpgmvp"),
        bytes(&fixture.mvmz.encrypted_png),
    );
    write(
        &game.join("www/Theme.rpgmvo"),
        bytes(&fixture.mvmz.encrypted_ogg),
    );
    let index = index_path(&game).unwrap();
    let result = export_assets(
        &index.assets,
        &output,
        ExportOptions {
            encryption_key: None,
            buffer_size: 3,
            ..ExportOptions::default()
        },
        || false,
        |_| {},
    )
    .unwrap();

    assert_eq!(result.ok, 2); // package.json and the recoverable PNG
    assert_eq!(result.failed.len(), 1);
    assert_eq!(result.failed[0].error.code, "missing_key");
    assert_eq!(
        fs::read(output.join("www/Title.png")).unwrap(),
        bytes(&fixture.mvmz.plain_png)
    );
    assert!(!output.join("www/Theme.ogg").exists());
    assert_no_temp_files(&output);
}

#[test]
fn streams_typescript_rgss_entries_across_tiny_buffers() {
    let fixture = fixtures();
    let directory = tempfile::tempdir().unwrap();
    for (file_name, archive) in [
        ("Game.rgssad", bytes(&fixture.rgss.v1_archive)),
        ("Game.rgss3a", bytes(&fixture.rgss.v3_archive)),
    ] {
        let path = directory.path().join(file_name);
        write(&path, archive);
        let index = index_path(&path).unwrap();
        let output = directory.path().join(format!("out-{file_name}"));
        let result = export_assets(
            &index.assets,
            &output,
            ExportOptions {
                buffer_size: 3,
                ..ExportOptions::default()
            },
            || false,
            |_| {},
        )
        .unwrap();
        assert_eq!(result.ok, 2);
        assert!(result.failed.is_empty());
        for entry in &fixture.rgss.entries {
            assert_eq!(
                fs::read(output.join(file_name).join(&entry.name)).unwrap(),
                bytes(&entry.plain)
            );
        }
        assert_no_temp_files(&output);
    }
}

fn malicious_v1(name: &str, content: &[u8]) -> Vec<u8> {
    let mut key = 0xdead_cafeu32;
    let mut archive = b"RGSSAD\0\x01".to_vec();
    archive.extend((name.len() as u32 ^ key).to_le_bytes());
    key = key.wrapping_mul(7).wrapping_add(3);
    for byte in name.bytes() {
        archive.push(byte ^ (key & 0xff) as u8);
        key = key.wrapping_mul(7).wrapping_add(3);
    }
    archive.extend((content.len() as u32 ^ key).to_le_bytes());
    key = key.wrapping_mul(7).wrapping_add(3);
    archive.extend(decrypt_data(content, key));
    archive
}

#[test]
fn rejects_dangerous_archive_paths_without_escaping_target() {
    let directory = tempfile::tempdir().unwrap();
    for (index, name) in [
        "../../escape.txt",
        "/absolute.txt",
        "C:/drive.txt",
        "\\\\server\\share\\unc.txt",
    ]
    .into_iter()
    .enumerate()
    {
        let archive = directory.path().join(format!("malicious-{index}.rgssad"));
        write(&archive, malicious_v1(name, b"secret"));
        let assets = index_path(&archive).unwrap().assets;
        let output = directory.path().join(format!("out-{index}"));
        let result =
            export_assets(&assets, &output, ExportOptions::default(), || false, |_| {}).unwrap();
        assert_eq!(result.ok, 0, "dangerous name {name}");
        assert_eq!(result.failed.len(), 1);
        assert_eq!(result.failed[0].error.code, "unsafe_export_path");
        assert_no_temp_files(&output);
    }
    assert!(!directory.path().join("escape.txt").exists());
    assert!(!Path::new("/absolute.txt").exists());
}

#[test]
fn cancellation_during_write_removes_partial_file_and_stops_batch() {
    let directory = tempfile::tempdir().unwrap();
    let first = directory.path().join("a-large.bin");
    let second = directory.path().join("b-second.bin");
    write(&first, vec![0x5a; 256 * 1024]);
    write(&second, b"second");
    let assets = vec![
        file_asset(&first, "a-large.bin"),
        file_asset(&second, "b-second.bin"),
    ];
    let output = directory.path().join("out");
    let calls = Cell::new(0u32);
    let mut progress = 0;
    let result = export_assets(
        &assets,
        &output,
        ExportOptions {
            buffer_size: 1024,
            ..ExportOptions::default()
        },
        || {
            calls.set(calls.get() + 1);
            calls.get() >= 6
        },
        |_| progress += 1,
    )
    .unwrap();

    assert!(result.cancelled);
    assert_eq!(result.ok, 0);
    assert!(result.failed.is_empty());
    assert_eq!(progress, 0);
    assert!(!output.join("a-large.bin").exists());
    assert!(!output.join("b-second.bin").exists());
    assert_no_temp_files(&output);
}

#[test]
fn cancellation_after_progress_keeps_completed_file_and_skips_rest() {
    let directory = tempfile::tempdir().unwrap();
    let first = directory.path().join("a.bin");
    let second = directory.path().join("b.bin");
    write(&first, b"first");
    write(&second, b"second");
    let assets = vec![file_asset(&first, "a.bin"), file_asset(&second, "b.bin")];
    let output = directory.path().join("out");
    let cancelled = Cell::new(false);
    let result = export_assets(
        &assets,
        &output,
        ExportOptions::default(),
        || cancelled.get(),
        |_| cancelled.set(true),
    )
    .unwrap();

    assert!(result.cancelled);
    assert_eq!(result.ok, 1);
    assert!(result.failed.is_empty());
    assert_eq!(fs::read(output.join("a.bin")).unwrap(), b"first");
    assert!(!output.join("b.bin").exists());
    assert_no_temp_files(&output);
}

#[test]
fn cancellation_before_start_does_not_create_output_root() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("out");
    let result = export_assets(
        &[],
        &output,
        ExportOptions::default(),
        || true,
        |_| panic!("cancelled export must not emit file progress"),
    )
    .unwrap();
    assert!(result.cancelled);
    assert!(!output.exists());
}
