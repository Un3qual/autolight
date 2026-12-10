//! Small owner/result fixture for tests that do not need a GPUI workspace.
use crate::processing::jobs::{Completed, Job};
use std::sync::{Arc, atomic::AtomicBool};
pub(crate) struct Task<T> {
    pub owner: Job,
    pub completed: Completed<T>,
}
impl<T> Default for Task<T> {
    fn default() -> Self {
        Self {
            owner: Job::default(),
            completed: Completed::default(),
        }
    }
}
impl<T> std::ops::Deref for Task<T> {
    type Target = Completed<T>;
    fn deref(&self) -> &Self::Target {
        &self.completed
    }
}
impl<T> Task<T> {
    pub fn begin(&mut self) -> Option<Arc<AtomicBool>> {
        self.owner.begin()
    }
    pub fn finish(&mut self, token: &Arc<AtomicBool>, result: Result<T, String>) -> bool {
        self.completed
            .publish(self.owner.finish(token, result).ok())
    }
    pub fn cancel(&mut self) {
        self.owner.cancel();
    }
    pub fn clear_source(&mut self) {
        self.cancel();
        self.completed.output = None;
    }
    pub fn restore_completed(&mut self, saved: Completed<T>) {
        self.owner = Job::default();
        self.completed = saved;
    }
}
