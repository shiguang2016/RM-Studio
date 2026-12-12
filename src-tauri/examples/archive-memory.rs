use rm_studio_tauri::core::exporter::{export_assets, ExportOptions};
use rm_studio_tauri::core::indexer::index_path;
use rm_studio_tauri::core::payload_stream::open_asset_payload;
use sha1::{Digest, Sha1};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

fn snapshot(phase: &str) {
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "$p=Get-Process -Id {}; Write-Output (\"{{0}}|{{1}}|{{2}}|{{3}}\" -f $p.WorkingSet64,$p.PrivateMemorySize64,$p.PeakWorkingSet64,$p.PeakPagedMemorySize64)",
                std::process::id()
            ),
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let memory = String::from_utf8(output.stdout).unwrap();
    let values: Vec<u64> = memory
        .trim()
        .split('|')
        .map(|value| value.parse::<u64>().unwrap())
        .collect();
    assert_eq!(values.len(), 4);
    println!(
        "{}",
        serde_json::json!({
            "phase": phase,
            "working_set_bytes": values[0],
            "private_bytes": values[1],
            "peak_working_set_bytes": values[2],
            "peak_private_bytes": values[3],
        })
    );
}

fn main() {
    let archive = std::env::args().nth(1).expect("archive path");
    let export_dir = std::env::args().nth(2).expect("export directory");
    let expected_sha1 = std::env::args().nth(3).expect("expected SHA-1");
    println!(
        "{}",
        serde_json::json!({"archive": archive, "pid": std::process::id()})
    );
    snapshot("startup");

    let started = Instant::now();
    let index = index_path(Path::new(&archive)).unwrap();
    let index_elapsed_ms = started.elapsed().as_millis() as u64;
    let bulk = index
        .assets
        .iter()
        .max_by_key(|asset| asset.size)
        .unwrap()
        .clone();
    println!(
        "{}",
        serde_json::json!({
            "engine": index.engine,
            "assets": index.assets.len(),
            "bulk_name": bulk.name,
            "bulk_size": bulk.size,
            "index_elapsed_ms": index_elapsed_ms,
        })
    );
    snapshot("indexed");

    let started = Instant::now();
    let mut reader = open_asset_payload(&bulk, None, None, false, Some(16 * 1024 * 1024)).unwrap();
    let descriptor = reader.descriptor().clone();
    snapshot("preview_ready");
    let first = reader.read_chunk(1024 * 1024).unwrap();
    assert_eq!(first.len(), 1024 * 1024);
    drop(first);
    drop(reader);
    snapshot("preview_released");
    println!(
        "{}",
        serde_json::json!({
            "preview_original_size": descriptor.original_size,
            "preview_loaded_size": descriptor.loaded_size,
            "preview_truncated": descriptor.truncated,
            "preview_elapsed_ms": started.elapsed().as_millis() as u64,
        })
    );

    let started = Instant::now();
    let result = export_assets(
        &index.assets,
        Path::new(&export_dir),
        ExportOptions::default(),
        || false,
        |_| {},
    )
    .unwrap();
    assert_eq!(result.ok, index.assets.len() as u64);
    assert!(result.failed.is_empty());
    assert!(!result.cancelled);
    let export_elapsed_ms = started.elapsed().as_millis() as u64;
    snapshot("exported");

    let archive_name = Path::new(&archive).file_name().unwrap();
    let output = PathBuf::from(&export_dir)
        .join(archive_name)
        .join("Data")
        .join(&bulk.name);
    let started = Instant::now();
    let mut file = File::open(&output).unwrap();
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut hasher = Sha1::new();
    let mut bytes = 0u64;
    loop {
        let count = file.read(&mut buffer).unwrap();
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
        bytes += count as u64;
    }
    let actual_sha1 = format!("{:x}", hasher.finalize());
    assert_eq!(bytes, bulk.size);
    assert_eq!(actual_sha1, expected_sha1);
    snapshot("verified");
    println!(
        "{}",
        serde_json::json!({
            "export_ok": result.ok,
            "export_elapsed_ms": export_elapsed_ms,
            "output": output,
            "output_bytes": bytes,
            "sha1": actual_sha1,
            "verification_elapsed_ms": started.elapsed().as_millis() as u64,
        })
    );
}
