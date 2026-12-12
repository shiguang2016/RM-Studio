use rm_studio_tauri::core::model::{AssetEntry, AssetSource, AssetType};
use rm_studio_tauri::core::payload::read_payload;
use rm_studio_tauri::core::payload_stream::open_asset_payload;
use std::path::Path;
use std::process::Command;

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

fn update_hash(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn main() {
    let mode = std::env::args().nth(1).expect("stream or whole");
    let path = std::env::args().nth(2).expect("asset path");
    let key = std::env::args().nth(3);
    let size = std::fs::metadata(&path).unwrap().len();
    let asset = AssetEntry {
        id: "memory-probe".into(),
        name: Path::new(&path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        container: ".".into(),
        asset_type: AssetType::Other,
        ext: Path::new(&path)
            .extension()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        size,
        encrypted: true,
        source: AssetSource::Fs {
            abs_path: path.clone(),
        },
    };
    println!(
        "{}",
        serde_json::json!({"mode": mode, "path": path, "pid": std::process::id()})
    );
    snapshot("startup");
    match mode.as_str() {
        "stream" => {
            let mut reader = open_asset_payload(&asset, key.as_deref(), None, false, None).unwrap();
            let loaded_size = reader.descriptor().loaded_size;
            snapshot("ready_unconsumed");
            let first_chunk = reader.read_chunk(1024 * 1024).unwrap();
            let mut hash = update_hash(0xcbf29ce484222325, &first_chunk);
            snapshot("first_chunk_in_flight");
            let mut consumed = first_chunk.len();
            drop(first_chunk);
            snapshot("first_chunk_released");
            while !reader.is_finished() {
                let chunk = reader.read_chunk(1024 * 1024).unwrap();
                consumed += chunk.len();
                hash = update_hash(hash, &chunk);
            }
            snapshot("all_chunks_released");
            println!(
                "{}",
                serde_json::json!({"loaded_size": loaded_size, "consumed": consumed, "fnv1a64": hash})
            );
        }
        "whole" => {
            let payload = read_payload(&asset, key.as_deref(), None, false, None).unwrap();
            snapshot("whole_payload_allocated");
            let hash = update_hash(0xcbf29ce484222325, &payload.data);
            snapshot("whole_payload_consumed");
            println!(
                "{}",
                serde_json::json!({
                    "loaded_size": payload.descriptor.loaded_size,
                    "consumed": payload.data.len(),
                    "fnv1a64": hash,
                })
            );
            std::hint::black_box(payload);
        }
        _ => panic!("mode must be stream or whole"),
    }
}
