use rm_studio_tauri::core::exporter::{export_assets, ExportOptions};
use rm_studio_tauri::core::indexer::index_path;
use rm_studio_tauri::core::payload::read_payload;
use serde_json::json;
use sha1::{Digest, Sha1};
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let archive = PathBuf::from(args.next().expect("archive path"));
    let report_path = PathBuf::from(args.next().expect("report path"));
    let export_path = PathBuf::from(args.next().expect("export path"));
    assert!(args.next().is_none(), "unexpected extra argument");
    assert!(!export_path.exists(), "export path already exists");

    let started = Instant::now();
    let index = index_path(&archive).expect("real archive index");
    let index_ms = started.elapsed().as_secs_f64() * 1000.0;
    let payloads = index
        .assets
        .iter()
        .map(|asset| {
            let payload = read_payload(asset, None, None, false, None).expect("decrypted payload");
            assert_eq!(payload.data.len() as u64, asset.size);
            assert!(!payload.descriptor.truncated);
            json!({
                "id": asset.id,
                "sha1": format!("{:x}", Sha1::digest(&payload.data)),
                "mime": payload.descriptor.mime,
                "realExt": payload.descriptor.real_ext,
                "originalSize": payload.descriptor.original_size,
                "loadedSize": payload.descriptor.loaded_size,
                "archiveVersion": payload.descriptor.meta.get("archive_version"),
            })
        })
        .collect::<Vec<_>>();
    let export_started = Instant::now();
    let export = export_assets(
        &index.assets,
        &export_path,
        ExportOptions::default(),
        || false,
        |_| {},
    )
    .expect("real archive export");
    assert_eq!(export.ok as usize, index.assets.len());
    assert!(
        export.failed.is_empty(),
        "export failures: {:?}",
        export.failed
    );
    assert!(!export.cancelled);
    let report = json!({
        "engine": index.engine,
        "assetCount": index.assets.len(),
        "encryptionKey": index.encryption_key,
        "warnings": index.warnings,
        "assets": index.assets,
        "payloads": payloads,
        "indexMs": index_ms,
        "exportMs": export_started.elapsed().as_secs_f64() * 1000.0,
        "export": export,
    });
    fs::create_dir_all(report_path.parent().unwrap()).unwrap();
    fs::write(report_path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    println!("real Core Rust verification passed: {} assets", index.assets.len());
}
