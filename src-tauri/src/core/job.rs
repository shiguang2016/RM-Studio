use crate::core::exporter::{export_assets, ExportOptions, ExportResult, EXPORT_BUFFER_SIZE};
use crate::core::model::{AssetEntry, MvmzHeaderOverrides};
use crate::error::AppError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl JobStatus {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JobProgress {
    pub job_id: String,
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JobSnapshot {
    pub job_id: String,
    pub status: JobStatus,
    pub done: u64,
    pub total: u64,
    pub cancel_requested: bool,
    pub result: Option<ExportResult>,
    pub error: Option<AppError>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum JobEvent {
    Progress(JobProgress),
    State(JobSnapshot),
}

#[derive(Debug, Clone, Default)]
pub struct ExportJobOptions {
    pub encryption_key: Option<String>,
    pub header_overrides: Option<MvmzHeaderOverrides>,
    pub force_ignore_header: bool,
    pub buffer_size: Option<usize>,
}

impl ExportJobOptions {
    fn as_export_options(&self) -> ExportOptions<'_> {
        ExportOptions {
            encryption_key: self.encryption_key.as_deref(),
            header_overrides: self.header_overrides.as_ref(),
            force_ignore_header: self.force_ignore_header,
            buffer_size: self.buffer_size.unwrap_or(EXPORT_BUFFER_SIZE),
        }
    }
}

type JobCallback = Arc<dyn Fn(JobEvent) + Send + Sync + 'static>;

struct JobRecord {
    snapshot: JobSnapshot,
    cancelled: Arc<AtomicBool>,
}

impl JobRecord {
    fn new(job_id: String, total: u64) -> Self {
        Self {
            snapshot: JobSnapshot {
                job_id,
                status: JobStatus::Queued,
                done: 0,
                total,
                cancel_requested: false,
                result: None,
                error: None,
            },
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    fn mark_running(&mut self) -> Option<JobSnapshot> {
        if self.snapshot.status.is_terminal() {
            return None;
        }
        self.snapshot.status = JobStatus::Running;
        Some(self.snapshot.clone())
    }

    fn update_progress(&mut self, done: u64, total: u64) -> Option<JobProgress> {
        if self.snapshot.status.is_terminal() {
            return None;
        }
        self.snapshot.done = done;
        self.snapshot.total = total;
        Some(JobProgress {
            job_id: self.snapshot.job_id.clone(),
            done,
            total,
        })
    }

    /// Write the only terminal state. A second completion/cancellation/failure
    /// attempt returns None and leaves the original result untouched.
    fn finish(&mut self, outcome: Result<ExportResult, AppError>) -> Option<JobSnapshot> {
        if self.snapshot.status.is_terminal() {
            return None;
        }
        self.snapshot.cancel_requested = self.cancelled.load(Ordering::SeqCst);
        match outcome {
            Ok(result) => {
                self.snapshot.status = if result.cancelled {
                    JobStatus::Cancelled
                } else {
                    JobStatus::Completed
                };
                self.snapshot.result = Some(result);
                self.snapshot.error = None;
            }
            Err(error) if error.code == "cancelled" => {
                self.snapshot.status = JobStatus::Cancelled;
                self.snapshot.result = Some(ExportResult {
                    cancelled: true,
                    ..ExportResult::default()
                });
                self.snapshot.error = None;
            }
            Err(error) => {
                self.snapshot.status = JobStatus::Failed;
                self.snapshot.result = None;
                self.snapshot.error = Some(error);
            }
        }
        Some(self.snapshot.clone())
    }
}

#[derive(Default)]
struct ManagerInner {
    records: Mutex<HashMap<String, JobRecord>>,
    next_id: AtomicU64,
}

/// Pure-Rust background export scheduler. Tauri commands can translate JobEvent
/// to application events without putting Tauri types into the core.
#[derive(Clone, Default)]
pub struct JobManager {
    inner: Arc<ManagerInner>,
}

impl JobManager {
    fn records(&self) -> MutexGuard<'_, HashMap<String, JobRecord>> {
        self.inner
            .records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn start_export<F>(
        &self,
        assets: Vec<AssetEntry>,
        target_dir: PathBuf,
        options: ExportJobOptions,
        on_event: F,
    ) -> Result<String, AppError>
    where
        F: Fn(JobEvent) + Send + Sync + 'static,
    {
        let sequence = self.inner.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let job_id = format!("export-{}-{sequence}", std::process::id());
        let total = assets.len() as u64;
        let record = JobRecord::new(job_id.clone(), total);
        let cancelled = Arc::clone(&record.cancelled);
        self.records().insert(job_id.clone(), record);
        let callback: JobCallback = Arc::new(on_event);

        let worker_manager = self.clone();
        let worker_id = job_id.clone();
        let worker_callback = Arc::clone(&callback);
        let spawn_result = std::thread::Builder::new()
            .name(format!("rmstudio-{job_id}"))
            .spawn(move || {
                let running = worker_manager
                    .records()
                    .get_mut(&worker_id)
                    .and_then(JobRecord::mark_running);
                if let Some(snapshot) = running {
                    worker_callback(JobEvent::State(snapshot));
                }

                let progress_manager = worker_manager.clone();
                let progress_id = worker_id.clone();
                let progress_callback = Arc::clone(&worker_callback);
                let outcome =
                    export_assets(
                        &assets,
                        &target_dir,
                        options.as_export_options(),
                        || cancelled.load(Ordering::SeqCst),
                        move |progress| {
                            let event = progress_manager.records().get_mut(&progress_id).and_then(
                                |record| record.update_progress(progress.done, progress.total),
                            );
                            if let Some(progress) = event {
                                progress_callback(JobEvent::Progress(progress));
                            }
                        },
                    );

                let terminal = worker_manager
                    .records()
                    .get_mut(&worker_id)
                    .and_then(|record| record.finish(outcome));
                if let Some(snapshot) = terminal {
                    worker_callback(JobEvent::State(snapshot));
                }
            });

        if let Err(error) = spawn_result {
            self.records().remove(&job_id);
            return Err(AppError::io(error));
        }
        Ok(job_id)
    }

    /// Returns true only for the first cancellation request on an active job.
    pub fn cancel(&self, job_id: &str) -> bool {
        let mut records = self.records();
        let Some(record) = records.get_mut(job_id) else {
            return false;
        };
        if record.snapshot.status.is_terminal() || record.cancelled.swap(true, Ordering::SeqCst) {
            return false;
        }
        record.snapshot.cancel_requested = true;
        true
    }

    pub fn snapshot(&self, job_id: &str) -> Option<JobSnapshot> {
        self.records()
            .get(job_id)
            .map(|record| record.snapshot.clone())
    }

    pub fn active_count(&self) -> usize {
        self.records()
            .values()
            .filter(|record| !record.snapshot.status.is_terminal())
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_state_can_only_be_written_once() {
        let mut record = JobRecord::new("job-test".into(), 1);
        assert!(record.mark_running().is_some());
        let completed = record
            .finish(Ok(ExportResult {
                ok: 1,
                ..ExportResult::default()
            }))
            .unwrap();
        assert_eq!(completed.status, JobStatus::Completed);
        assert_eq!(completed.result.unwrap().ok, 1);
        assert!(record
            .finish(Err(AppError::new("internal_error", "late failure")))
            .is_none());
        assert_eq!(record.snapshot.status, JobStatus::Completed);
        assert!(record.snapshot.error.is_none());
        assert_eq!(record.snapshot.result.as_ref().unwrap().ok, 1);

        let mut cancelled = JobRecord::new("job-cancelled".into(), 1);
        cancelled.cancelled.store(true, Ordering::SeqCst);
        let snapshot = cancelled
            .finish(Ok(ExportResult {
                cancelled: true,
                ..ExportResult::default()
            }))
            .unwrap();
        assert_eq!(snapshot.status, JobStatus::Cancelled);
        assert!(snapshot.cancel_requested);
        assert!(cancelled.finish(Ok(ExportResult::default())).is_none());
        assert_eq!(cancelled.snapshot.status, JobStatus::Cancelled);
    }
}
