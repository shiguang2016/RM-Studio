use rm_studio_tauri::core::indexer::index_path;
use rm_studio_tauri::state::{IndexEvent, IndexManager, IndexStatus};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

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
    let root = PathBuf::from(std::env::args().nth(1).expect("directory path"));
    let expected_assets = std::env::args()
        .nth(2)
        .expect("expected asset count")
        .parse::<usize>()
        .unwrap();
    println!(
        "{}",
        serde_json::json!({"root": root, "pid": std::process::id()})
    );
    snapshot("startup");

    let started = Instant::now();
    let index = index_path(Path::new(&root)).unwrap();
    let index_elapsed_ms = started.elapsed().as_millis() as u64;
    assert_eq!(index.assets.len(), expected_assets);
    let total_bytes = index.assets.iter().map(|asset| asset.size).sum::<u64>();
    println!(
        "{}",
        serde_json::json!({
            "engine": index.engine,
            "assets": index.assets.len(),
            "total_asset_bytes": total_bytes,
            "encryption_key_present": index.encryption_key.is_some(),
            "warnings": index.warnings,
            "index_elapsed_ms": index_elapsed_ms,
        })
    );
    snapshot("indexed");
    drop(index);
    snapshot("index_released");

    let manager = IndexManager::default();
    let (sender, receiver) = std::sync::mpsc::channel();
    let started = Instant::now();
    let job_id = manager
        .start(root, move |event| sender.send(event).unwrap())
        .unwrap();
    let mut cancel_started = None;
    let mut progress_events = 0u64;
    let mut terminal_events = 0u64;
    loop {
        let event = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        match event {
            IndexEvent::Progress(progress) if progress.job_id == job_id => {
                progress_events += 1;
                if cancel_started.is_none() {
                    cancel_started = Some(Instant::now());
                    assert!(manager.cancel(&job_id));
                }
            }
            IndexEvent::State(snapshot) if snapshot.job_id == job_id => match snapshot.status {
                IndexStatus::Running => {}
                IndexStatus::Cancelled => {
                    terminal_events += 1;
                    assert!(snapshot.result.is_none());
                    assert!(snapshot.error.is_none());
                    break;
                }
                status => panic!("unexpected terminal index status: {status:?}"),
            },
            _ => {}
        }
    }
    let cancel_started = cancel_started.expect("index completed before cancellation");
    let cancel_elapsed_ms = cancel_started.elapsed().as_millis() as u64;
    assert_eq!(terminal_events, 1);
    assert!(progress_events > 0);
    assert!(!manager.cancel(&job_id));
    std::thread::sleep(Duration::from_millis(50));
    assert!(receiver.try_iter().next().is_none());
    snapshot("cancelled");
    println!(
        "{}",
        serde_json::json!({
            "cancel_progress_events": progress_events,
            "cancel_terminal_events": terminal_events,
            "cancel_elapsed_ms": cancel_elapsed_ms,
            "total_cancel_case_elapsed_ms": started.elapsed().as_millis() as u64,
        })
    );
}
