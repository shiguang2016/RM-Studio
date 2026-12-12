use crate::core::indexer::index_path_with_cancel;
use crate::core::job::JobManager;
use crate::core::model::{AssetDescriptor, AssetEntry, IndexResult, MvmzHeaderOverrides};
use crate::core::payload_stream::{open_asset_payload, AssetPayloadReader};
use crate::error::AppError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

pub const MAX_ASSET_DATA_CHUNK: usize = 1024 * 1024;
static NEXT_TASK_ID: AtomicU64 = AtomicU64::new(0);

fn next_id(prefix: &str) -> String {
    let sequence = NEXT_TASK_ID.fetch_add(1, Ordering::Relaxed) + 1;
    format!("{prefix}-{}-{sequence}", std::process::id())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IndexStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IndexSnapshot {
    pub job_id: String,
    pub status: IndexStatus,
    pub result: Option<IndexResult>,
    pub error: Option<AppError>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IndexProgress {
    pub job_id: String,
    pub discovered: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum IndexEvent {
    Progress(IndexProgress),
    State(IndexSnapshot),
}

struct IndexControl {
    cancelled: AtomicBool,
    finished: AtomicBool,
}

#[derive(Clone, Default)]
pub struct IndexManager {
    records: Arc<Mutex<HashMap<String, Arc<IndexControl>>>>,
}

impl IndexManager {
    pub fn start(
        &self,
        path: PathBuf,
        on_event: impl Fn(IndexEvent) + Send + Sync + 'static,
    ) -> Result<String, AppError> {
        let job_id = next_id("index");
        let control = Arc::new(IndexControl {
            cancelled: AtomicBool::new(false),
            finished: AtomicBool::new(false),
        });
        lock(&self.records).insert(job_id.clone(), Arc::clone(&control));
        let callback = Arc::new(on_event);
        let worker_id = job_id.clone();
        let worker_callback = Arc::clone(&callback);
        let worker_control = Arc::clone(&control);
        let worker_records = Arc::clone(&self.records);
        let (start_sender, start_receiver) = std::sync::mpsc::channel();
        if let Err(error) = std::thread::Builder::new()
            .name(format!("rmstudio-{job_id}"))
            .spawn(move || {
                let _ = start_receiver.recv();
                let progress_id = worker_id.clone();
                let progress_callback = Arc::clone(&worker_callback);
                let progress_control = Arc::clone(&worker_control);
                let cancel_control = Arc::clone(&progress_control);
                let mut last_reported = 0u64;
                let result = index_path_with_cancel(
                    &path,
                    move || cancel_control.cancelled.load(Ordering::SeqCst),
                    move |discovered| {
                        if discovered == last_reported + 64 {
                            last_reported = discovered;
                            if !progress_control.cancelled.load(Ordering::SeqCst) {
                                progress_callback(IndexEvent::Progress(IndexProgress {
                                    job_id: progress_id.clone(),
                                    discovered,
                                }));
                            }
                        }
                    },
                );
                let result = if worker_control.cancelled.load(Ordering::SeqCst) {
                    Err(AppError::new("cancelled", "indexing was cancelled"))
                } else {
                    result
                };
                let (status, result, error) = match result {
                    Ok(result) => (IndexStatus::Completed, Some(result), None),
                    Err(error) if error.code == "cancelled" => (IndexStatus::Cancelled, None, None),
                    Err(error) => (IndexStatus::Failed, None, Some(error)),
                };
                worker_control.finished.store(true, Ordering::SeqCst);
                lock(&worker_records).remove(&worker_id);
                worker_callback(IndexEvent::State(IndexSnapshot {
                    job_id: worker_id,
                    status,
                    result,
                    error,
                }));
            })
        {
            lock(&self.records).remove(&job_id);
            return Err(AppError::io(error));
        }
        callback(IndexEvent::State(IndexSnapshot {
            job_id: job_id.clone(),
            status: IndexStatus::Running,
            result: None,
            error: None,
        }));
        let _ = start_sender.send(());
        Ok(job_id)
    }

    pub fn cancel(&self, job_id: &str) -> bool {
        let records = lock(&self.records);
        let Some(control) = records.get(job_id) else {
            return false;
        };
        if control.finished.load(Ordering::SeqCst) {
            return false;
        }
        !control.cancelled.swap(true, Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AssetDataStatus {
    Loading,
    Ready,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AssetDataSnapshot {
    pub job_id: String,
    pub status: AssetDataStatus,
    pub descriptor: Option<AssetDescriptor>,
    pub error: Option<AppError>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum AssetDataEvent {
    State(AssetDataSnapshot),
}

#[derive(Debug, Clone, Default)]
pub struct AssetDataOptions {
    pub encryption_key: Option<String>,
    pub header_overrides: Option<MvmzHeaderOverrides>,
    pub force_ignore_header: bool,
    pub max_bytes: Option<u64>,
}

struct DataContent {
    outcome: Option<Result<AssetPayloadReader, AppError>>,
    cursor: usize,
}

type DataCallback = Arc<dyn Fn(AssetDataEvent) + Send + Sync + 'static>;

struct DataSession {
    /// Serializes worker completion and explicit cancellation so a Ready event
    /// can never be delivered after a Cancelled terminal event.
    delivery: Mutex<()>,
    content: Mutex<DataContent>,
    changed: Condvar,
    cancelled: AtomicBool,
    callback: DataCallback,
}

#[derive(Clone, Default)]
pub struct AssetDataManager {
    sessions: Arc<Mutex<HashMap<String, Arc<DataSession>>>>,
}

impl AssetDataManager {
    pub fn start(
        &self,
        asset: AssetEntry,
        options: AssetDataOptions,
        on_event: impl Fn(AssetDataEvent) + Send + Sync + 'static,
    ) -> Result<String, AppError> {
        let job_id = next_id("data");
        let callback: DataCallback = Arc::new(on_event);
        let session = Arc::new(DataSession {
            delivery: Mutex::new(()),
            content: Mutex::new(DataContent {
                outcome: None,
                cursor: 0,
            }),
            changed: Condvar::new(),
            cancelled: AtomicBool::new(false),
            callback: Arc::clone(&callback),
        });
        lock(&self.sessions).insert(job_id.clone(), Arc::clone(&session));
        let worker_id = job_id.clone();
        let worker_session = Arc::clone(&session);
        let (start_sender, start_receiver) = std::sync::mpsc::channel();
        if let Err(error) = std::thread::Builder::new()
            .name(format!("rmstudio-{job_id}"))
            .spawn(move || {
                let _ = start_receiver.recv();
                let outcome = if worker_session.cancelled.load(Ordering::SeqCst) {
                    Err(AppError::new(
                        "cancelled",
                        "asset data reading was cancelled",
                    ))
                } else {
                    open_asset_payload(
                        &asset,
                        options.encryption_key.as_deref(),
                        options.header_overrides.as_ref(),
                        options.force_ignore_header,
                        options.max_bytes,
                    )
                };
                let outcome = if worker_session.cancelled.load(Ordering::SeqCst) {
                    Err(AppError::new(
                        "cancelled",
                        "asset data reading was cancelled",
                    ))
                } else {
                    outcome
                };
                let _delivery = lock(&worker_session.delivery);
                let mut content = lock(&worker_session.content);
                if content.outcome.is_some() {
                    return;
                }
                let event = data_event(&worker_id, &outcome);
                content.outcome = Some(outcome);
                worker_session.changed.notify_all();
                drop(content);
                (worker_session.callback)(event);
            })
        {
            lock(&self.sessions).remove(&job_id);
            return Err(AppError::io(error));
        }
        callback(AssetDataEvent::State(AssetDataSnapshot {
            job_id: job_id.clone(),
            status: AssetDataStatus::Loading,
            descriptor: None,
            error: None,
        }));
        let _ = start_sender.send(());
        Ok(job_id)
    }

    pub fn read(&self, job_id: &str, offset: u64, length: usize) -> Result<Vec<u8>, AppError> {
        if length == 0 || length > MAX_ASSET_DATA_CHUNK {
            return Err(AppError::new(
                "invalid_argument",
                "asset data chunk length must be between 1 byte and 1 MiB",
            ));
        }
        let session = lock(&self.sessions)
            .get(job_id)
            .cloned()
            .ok_or_else(|| unknown_data_session())?;
        let mut content = lock(&session.content);
        while content.outcome.is_none() {
            content = session
                .changed
                .wait(content)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        let current_cursor = content.cursor;
        let reader = match content.outcome.as_mut().unwrap() {
            Ok(reader) => reader,
            Err(error) => {
                let error = error.clone();
                drop(content);
                lock(&self.sessions).remove(job_id);
                return Err(error);
            }
        };
        let offset = usize::try_from(offset)
            .map_err(|_| AppError::new("invalid_argument", "asset data offset is too large"))?;
        let data_len = usize::try_from(reader.descriptor().loaded_size)
            .map_err(|_| AppError::new("invalid_argument", "asset data size is too large"))?;
        if offset != current_cursor || offset > data_len {
            return Err(AppError::new(
                "invalid_argument",
                "asset data reads must be sequential and start at the current offset",
            ));
        }
        let bytes = match reader.read_chunk(length) {
            Ok(bytes) => bytes,
            Err(error) => {
                drop(content);
                lock(&self.sessions).remove(job_id);
                return Err(error);
            }
        };
        content.cursor += bytes.len();
        let finished = content.cursor == data_len;
        drop(content);
        if finished {
            lock(&self.sessions).remove(job_id);
        }
        Ok(bytes)
    }

    pub fn cancel(&self, job_id: &str) -> bool {
        let Some(session) = lock(&self.sessions).get(job_id).cloned() else {
            return false;
        };
        let _delivery = lock(&session.delivery);
        let mut content = lock(&session.content);
        match content.outcome.as_ref() {
            Some(Ok(reader)) if reader.is_finished() => return false,
            Some(Err(_)) => {
                drop(content);
                lock(&self.sessions).remove(job_id);
                return false;
            }
            _ => {}
        }
        session.cancelled.store(true, Ordering::SeqCst);
        content.outcome = Some(Err(AppError::new(
            "cancelled",
            "asset data reading was cancelled",
        )));
        session.changed.notify_all();
        drop(content);
        lock(&self.sessions).remove(job_id);
        (session.callback)(AssetDataEvent::State(AssetDataSnapshot {
            job_id: job_id.to_owned(),
            status: AssetDataStatus::Cancelled,
            descriptor: None,
            error: None,
        }));
        true
    }
}

fn data_event(job_id: &str, outcome: &Result<AssetPayloadReader, AppError>) -> AssetDataEvent {
    let (status, descriptor, error) = match outcome {
        Ok(reader) => (
            AssetDataStatus::Ready,
            Some(reader.descriptor().clone()),
            None,
        ),
        Err(error) if error.code == "cancelled" => (AssetDataStatus::Cancelled, None, None),
        Err(error) => (AssetDataStatus::Failed, None, Some(error.clone())),
    };
    AssetDataEvent::State(AssetDataSnapshot {
        job_id: job_id.to_owned(),
        status,
        descriptor,
        error,
    })
}

fn unknown_data_session() -> AppError {
    AppError::new(
        "invalid_argument",
        "asset data session is unknown, cancelled, or already consumed",
    )
}

#[derive(Default)]
pub struct AppState {
    pub index: IndexManager,
    pub export: JobManager,
    pub asset_data: AssetDataManager,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{AssetSource, AssetType};
    use std::sync::mpsc::Receiver;
    use std::time::Duration;

    fn receive_state(receiver: &Receiver<AssetDataEvent>) -> AssetDataSnapshot {
        loop {
            let AssetDataEvent::State(snapshot) =
                receiver.recv_timeout(Duration::from_secs(5)).unwrap();
            if snapshot.status != AssetDataStatus::Loading {
                return snapshot;
            }
        }
    }

    fn receive_index_terminal(receiver: &Receiver<IndexEvent>, job_id: &str) -> IndexSnapshot {
        loop {
            match receiver.recv_timeout(Duration::from_secs(5)).unwrap() {
                IndexEvent::State(snapshot)
                    if snapshot.job_id == job_id && snapshot.status != IndexStatus::Running =>
                {
                    return snapshot;
                }
                _ => {}
            }
        }
    }

    #[test]
    fn completed_index_releases_its_control_record() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("asset.txt"), b"asset").unwrap();
        let manager = IndexManager::default();
        let (sender, receiver) = std::sync::mpsc::channel();
        let job_id = manager
            .start(directory.path().to_path_buf(), move |event| {
                sender.send(event).unwrap()
            })
            .unwrap();
        let completed = receive_index_terminal(&receiver, &job_id);
        assert_eq!(completed.status, IndexStatus::Completed);
        assert_eq!(completed.result.unwrap().assets.len(), 1);
        assert!(lock(&manager.records).is_empty());
        assert!(!manager.cancel(&job_id));
    }

    #[test]
    fn cancelled_index_releases_its_control_record_without_late_events() {
        let directory = tempfile::tempdir().unwrap();
        for index in 0..2048 {
            std::fs::write(directory.path().join(format!("asset-{index:04}.txt")), []).unwrap();
        }
        let manager = IndexManager::default();
        let (sender, receiver) = std::sync::mpsc::channel();
        let job_id = manager
            .start(directory.path().to_path_buf(), move |event| {
                sender.send(event).unwrap()
            })
            .unwrap();
        loop {
            match receiver.recv_timeout(Duration::from_secs(5)).unwrap() {
                IndexEvent::Progress(progress) if progress.job_id == job_id => {
                    assert!(manager.cancel(&job_id));
                    break;
                }
                IndexEvent::State(snapshot)
                    if snapshot.job_id == job_id && snapshot.status != IndexStatus::Running =>
                {
                    panic!("index finished before cancellation: {snapshot:?}");
                }
                _ => {}
            }
        }
        let cancelled = receive_index_terminal(&receiver, &job_id);
        assert_eq!(cancelled.status, IndexStatus::Cancelled);
        assert!(lock(&manager.records).is_empty());
        assert!(!manager.cancel(&job_id));
        std::thread::sleep(Duration::from_millis(50));
        assert!(receiver.try_iter().next().is_none());
    }

    #[test]
    fn data_is_read_in_chunks_and_session_is_released() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("asset.bin");
        std::fs::write(&path, b"abcdef").unwrap();
        let asset = AssetEntry {
            id: "asset".into(),
            name: "asset.bin".into(),
            container: ".".into(),
            asset_type: AssetType::Other,
            ext: "bin".into(),
            size: 6,
            encrypted: false,
            source: AssetSource::Fs {
                abs_path: path.to_string_lossy().into_owned(),
            },
        };
        let manager = AssetDataManager::default();
        let (sender, receiver) = std::sync::mpsc::channel();
        let job_id = manager
            .start(asset, AssetDataOptions::default(), move |event| {
                sender.send(event).unwrap()
            })
            .unwrap();
        let ready = receive_state(&receiver);
        assert_eq!(ready.status, AssetDataStatus::Ready);
        assert_eq!(ready.descriptor.unwrap().loaded_size, 6);
        assert_eq!(manager.read(&job_id, 0, 2).unwrap(), b"ab");
        assert_eq!(manager.read(&job_id, 2, 4).unwrap(), b"cdef");
        assert!(!manager.cancel(&job_id));
        assert_eq!(
            manager.read(&job_id, 6, 1).unwrap_err().code,
            "invalid_argument"
        );
    }

    #[test]
    fn cancelling_a_data_session_releases_it_with_one_terminal_event() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("asset.bin");
        std::fs::write(&path, b"abcdef").unwrap();
        let asset = AssetEntry {
            id: "asset".into(),
            name: "asset.bin".into(),
            container: ".".into(),
            asset_type: AssetType::Other,
            ext: "bin".into(),
            size: 6,
            encrypted: false,
            source: AssetSource::Fs {
                abs_path: path.to_string_lossy().into_owned(),
            },
        };
        let manager = AssetDataManager::default();
        let (sender, receiver) = std::sync::mpsc::channel();
        let job_id = manager
            .start(asset, AssetDataOptions::default(), move |event| {
                sender.send(event).unwrap()
            })
            .unwrap();
        assert!(manager.cancel(&job_id));
        assert!(!manager.cancel(&job_id));
        assert_eq!(
            manager.read(&job_id, 0, 1).unwrap_err().code,
            "invalid_argument"
        );
        loop {
            let snapshot = receive_state(&receiver);
            if snapshot.status == AssetDataStatus::Cancelled {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!(receiver.try_iter().next().is_none());
    }

    #[test]
    fn cancellation_cannot_overtake_ready_notification() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("asset.bin");
        std::fs::write(&path, b"abcdef").unwrap();
        let asset = AssetEntry {
            id: "asset".into(),
            name: "asset.bin".into(),
            container: ".".into(),
            asset_type: AssetType::Other,
            ext: "bin".into(),
            size: 6,
            encrypted: false,
            source: AssetSource::Fs {
                abs_path: path.to_string_lossy().into_owned(),
            },
        };
        let manager = AssetDataManager::default();
        let (sender, receiver) = std::sync::mpsc::channel();
        let (ready_sender, ready_receiver) = std::sync::mpsc::channel();
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let callback_gate = Arc::clone(&gate);
        let job_id = manager
            .start(asset, AssetDataOptions::default(), move |event| {
                let ready = matches!(
                    &event,
                    AssetDataEvent::State(snapshot)
                        if snapshot.status == AssetDataStatus::Ready
                );
                if ready {
                    ready_sender.send(()).unwrap();
                    let mut open = lock(&callback_gate.0);
                    while !*open {
                        open = callback_gate.1.wait(open).unwrap();
                    }
                }
                sender.send(event).unwrap();
            })
            .unwrap();
        ready_receiver.recv_timeout(Duration::from_secs(5)).unwrap();

        let cancel_manager = manager.clone();
        let cancel_id = job_id.clone();
        let (cancel_sender, cancel_receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            cancel_sender
                .send(cancel_manager.cancel(&cancel_id))
                .unwrap();
        });
        assert!(cancel_receiver
            .recv_timeout(Duration::from_millis(50))
            .is_err());
        *lock(&gate.0) = true;
        gate.1.notify_all();
        assert!(cancel_receiver
            .recv_timeout(Duration::from_secs(5))
            .unwrap());

        let mut statuses = Vec::new();
        while !statuses.contains(&AssetDataStatus::Cancelled) {
            let AssetDataEvent::State(snapshot) =
                receiver.recv_timeout(Duration::from_secs(5)).unwrap();
            statuses.push(snapshot.status);
        }
        assert_eq!(
            statuses,
            vec![
                AssetDataStatus::Loading,
                AssetDataStatus::Ready,
                AssetDataStatus::Cancelled,
            ]
        );
        assert!(!manager.cancel(&job_id));
    }

    #[test]
    fn failed_chunk_read_releases_session_without_a_late_terminal_event() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("asset.bin");
        std::fs::write(&path, vec![7; 4096]).unwrap();
        let asset = AssetEntry {
            id: "asset".into(),
            name: "asset.bin".into(),
            container: ".".into(),
            asset_type: AssetType::Other,
            ext: "bin".into(),
            size: 4096,
            encrypted: false,
            source: AssetSource::Fs {
                abs_path: path.to_string_lossy().into_owned(),
            },
        };
        let manager = AssetDataManager::default();
        let (sender, receiver) = std::sync::mpsc::channel();
        let job_id = manager
            .start(asset, AssetDataOptions::default(), move |event| {
                sender.send(event).unwrap()
            })
            .unwrap();
        assert_eq!(receive_state(&receiver).status, AssetDataStatus::Ready);
        std::fs::write(&path, []).unwrap();
        assert_eq!(
            manager.read(&job_id, 0, 4096).unwrap_err().code,
            "truncated_file"
        );
        assert!(!manager.cancel(&job_id));
        assert_eq!(
            manager.read(&job_id, 0, 1).unwrap_err().code,
            "invalid_argument"
        );
        assert!(receiver.try_iter().next().is_none());
    }

    #[test]
    fn large_plain_body_is_consumed_only_when_chunks_are_requested() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("large.bin");
        let size = 64 * 1024 * 1024u64;
        std::fs::File::create(&path).unwrap().set_len(size).unwrap();
        let asset = AssetEntry {
            id: "large".into(),
            name: "large.bin".into(),
            container: ".".into(),
            asset_type: AssetType::Other,
            ext: "bin".into(),
            size,
            encrypted: false,
            source: AssetSource::Fs {
                abs_path: path.to_string_lossy().into_owned(),
            },
        };
        let manager = AssetDataManager::default();
        let (sender, receiver) = std::sync::mpsc::channel();
        let job_id = manager
            .start(asset, AssetDataOptions::default(), move |event| {
                sender.send(event).unwrap()
            })
            .unwrap();
        let ready = receive_state(&receiver);
        assert_eq!(ready.status, AssetDataStatus::Ready);
        assert_eq!(ready.descriptor.unwrap().loaded_size, size);

        let session = lock(&manager.sessions).get(&job_id).cloned().unwrap();
        assert_eq!(
            lock(&session.content)
                .outcome
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .remaining(),
            size
        );
        assert_eq!(manager.read(&job_id, 0, 4096).unwrap(), vec![0; 4096]);
        assert_eq!(
            lock(&session.content)
                .outcome
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .remaining(),
            size - 4096
        );
        assert!(manager.cancel(&job_id));
    }
}
