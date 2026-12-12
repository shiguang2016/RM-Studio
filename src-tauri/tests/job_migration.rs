use rm_studio_tauri::core::job::{
    ExportJobOptions, JobEvent, JobManager, JobProgress, JobSnapshot, JobStatus,
};
use rm_studio_tauri::core::model::{AssetEntry, AssetSource, AssetType};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Gate {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Gate {
    fn wait(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.changed.wait(open).unwrap();
        }
    }

    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.changed.notify_all();
    }
}

struct OpenGateOnDrop(Arc<Gate>);

impl Drop for OpenGateOnDrop {
    fn drop(&mut self) {
        self.0.open();
    }
}

fn write(path: &Path, data: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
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

fn receive_progress(receiver: &Receiver<JobEvent>) -> JobProgress {
    loop {
        match receiver.recv_timeout(Duration::from_secs(5)).unwrap() {
            JobEvent::Progress(progress) => return progress,
            JobEvent::State(_) => {}
        }
    }
}

fn receive_terminal(receiver: &Receiver<JobEvent>, job_id: &str) -> JobSnapshot {
    loop {
        match receiver.recv_timeout(Duration::from_secs(5)).unwrap() {
            JobEvent::State(snapshot)
                if snapshot.job_id == job_id && snapshot.status.is_terminal() =>
            {
                return snapshot;
            }
            JobEvent::State(_) | JobEvent::Progress(_) => {}
        }
    }
}

fn gated_sender(
    sender: Sender<JobEvent>,
    gate: Arc<Gate>,
) -> impl Fn(JobEvent) + Send + Sync + 'static {
    move |event| {
        let is_progress = matches!(event, JobEvent::Progress(_));
        sender.send(event).unwrap();
        if is_progress {
            gate.wait();
        }
    }
}

#[test]
fn two_export_jobs_run_concurrently_with_isolated_events() {
    let directory = tempfile::tempdir().unwrap();
    let manager = JobManager::default();
    let gate = Arc::new(Gate::default());
    let _open_on_drop = OpenGateOnDrop(Arc::clone(&gate));
    let (sender, receiver) = std::sync::mpsc::channel();
    let mut job_ids = Vec::new();

    for index in 0..2 {
        let source = directory.path().join(format!("source-{index}.bin"));
        let name = format!("asset-{index}.bin");
        write(&source, format!("contents-{index}"));
        let job_id = manager
            .start_export(
                vec![file_asset(&source, &name)],
                directory.path().join(format!("out-{index}")),
                ExportJobOptions::default(),
                gated_sender(sender.clone(), Arc::clone(&gate)),
            )
            .unwrap();
        job_ids.push(job_id);
    }

    // Both progress callbacks block until main has observed both jobs. A
    // single-threaded scheduler would time out waiting for the second event.
    let first = receive_progress(&receiver);
    let second = receive_progress(&receiver);
    let progress_ids = HashSet::from([first.job_id, second.job_id]);
    assert_eq!(
        progress_ids,
        job_ids.iter().cloned().collect::<HashSet<_>>()
    );
    assert_eq!(manager.active_count(), 2);
    gate.open();

    let mut completed = HashSet::new();
    while completed.len() < 2 {
        if let JobEvent::State(snapshot) = receiver.recv_timeout(Duration::from_secs(5)).unwrap() {
            if snapshot.status == JobStatus::Completed {
                completed.insert(snapshot.job_id);
            }
        }
    }
    assert_eq!(completed, job_ids.iter().cloned().collect::<HashSet<_>>());
    assert_eq!(manager.active_count(), 0);
    for (index, job_id) in job_ids.into_iter().enumerate() {
        let snapshot = manager.snapshot(&job_id).unwrap();
        assert_eq!(snapshot.status, JobStatus::Completed);
        assert_eq!(snapshot.result.unwrap().ok, 1);
        assert_eq!(
            fs::read(
                directory
                    .path()
                    .join(format!("out-{index}/asset-{index}.bin"))
            )
            .unwrap(),
            format!("contents-{index}").as_bytes()
        );
    }
}

#[test]
fn repeated_cancellation_has_one_terminal_event_and_skips_remaining_files() {
    let directory = tempfile::tempdir().unwrap();
    let first = directory.path().join("a.bin");
    let second = directory.path().join("b.bin");
    write(&first, b"first");
    write(&second, b"second");
    let assets = vec![file_asset(&first, "a.bin"), file_asset(&second, "b.bin")];
    let output = directory.path().join("out");
    let manager = JobManager::default();
    let gate = Arc::new(Gate::default());
    let _open_on_drop = OpenGateOnDrop(Arc::clone(&gate));
    let (sender, receiver) = std::sync::mpsc::channel();
    let job_id = manager
        .start_export(
            assets,
            output.clone(),
            ExportJobOptions::default(),
            gated_sender(sender, Arc::clone(&gate)),
        )
        .unwrap();

    receive_progress(&receiver);
    assert!(manager.cancel(&job_id));
    assert!(!manager.cancel(&job_id));
    assert!(manager.snapshot(&job_id).unwrap().cancel_requested);
    gate.open();
    let terminal = receive_terminal(&receiver, &job_id);
    assert_eq!(terminal.status, JobStatus::Cancelled);
    assert!(terminal.cancel_requested);
    let result = terminal.result.unwrap();
    assert!(result.cancelled);
    assert_eq!(result.ok, 1);
    assert!(result.failed.is_empty());
    assert_eq!(fs::read(output.join("a.bin")).unwrap(), b"first");
    assert!(!output.join("b.bin").exists());
    assert_eq!(manager.active_count(), 0);
    assert!(!manager.cancel(&job_id));
    assert!(receiver.recv_timeout(Duration::from_millis(100)).is_err());
}

#[test]
fn task_level_failure_has_structured_error_and_one_terminal_state() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source.bin");
    let target_file = directory.path().join("not-a-directory");
    write(&source, b"source");
    write(&target_file, b"file");
    let manager = JobManager::default();
    let (sender, receiver) = std::sync::mpsc::channel();
    let job_id = manager
        .start_export(
            vec![file_asset(&source, "source.bin")],
            target_file,
            ExportJobOptions::default(),
            move |event| sender.send(event).unwrap(),
        )
        .unwrap();

    let terminal = receive_terminal(&receiver, &job_id);
    assert_eq!(terminal.status, JobStatus::Failed);
    assert!(terminal.result.is_none());
    assert_eq!(terminal.error.unwrap().code, "io_error");
    assert_eq!(manager.active_count(), 0);
    assert!(!manager.cancel(&job_id));
    assert!(receiver.recv_timeout(Duration::from_millis(100)).is_err());
}

#[test]
fn per_file_failure_is_a_completed_batch_not_a_failed_job() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source.bin");
    write(&source, b"source");
    let good = file_asset(&source, "good.bin");
    let mut bad = file_asset(&source, "bad.bin");
    bad.container = "../escape".into();
    let output = directory.path().join("out");
    let manager = JobManager::default();
    let (sender, receiver) = std::sync::mpsc::channel();
    let job_id = manager
        .start_export(
            vec![good, bad],
            output.clone(),
            ExportJobOptions::default(),
            move |event| sender.send(event).unwrap(),
        )
        .unwrap();

    let terminal = receive_terminal(&receiver, &job_id);
    assert_eq!(terminal.status, JobStatus::Completed);
    assert!(terminal.error.is_none());
    let result = terminal.result.unwrap();
    assert_eq!(result.ok, 1);
    assert_eq!(result.failed.len(), 1);
    assert_eq!(result.failed[0].error.code, "unsafe_export_path");
    assert!(!result.cancelled);
    assert_eq!(fs::read(output.join("good.bin")).unwrap(), b"source");
    assert!(!directory.path().join("escape/bad.bin").exists());
}
