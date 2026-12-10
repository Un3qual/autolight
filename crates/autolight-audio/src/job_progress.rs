//! Atomic progress snapshots shared by audio workers.
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

// One atomic snapshot keeps stage changes and percentages consistent across threads.
#[derive(Clone, Default)]
pub struct JobProgress(Arc<AtomicU32>);
impl JobProgress {
    pub fn percent(&self) -> Option<f32> {
        let value = self.0.load(Ordering::Relaxed);
        (value != 0).then(|| (value - 1) as f32 / 100.0)
    }
    pub fn report(&self, done: u64, total: u64) {
        let value = if total == 0 {
            0
        } else {
            ((done.min(total) as f64 / total as f64) * 10_000.0).round() as u32 + 1
        };
        self.0.store(value, Ordering::Relaxed);
    }
    pub fn indeterminate(&self) {
        self.0.store(0, Ordering::Relaxed);
    }
    /// Whether two handles refer to the same worker progress snapshot.
    pub fn same_job(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[cfg(test)]
#[path = "tests/job_progress.rs"]
mod tests;
