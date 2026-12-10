//! Optional per-request stem diagnostics; disabled callers allocate and time nothing.
use serde::Serialize;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};
pub(super) const QUEUE: &str = "Model queue";
pub(super) const SHARED: &str = "Shared wait";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum RequestKind {
    #[default]
    Computed,
    Shared,
    Cached,
}
#[derive(Clone, Default, Debug, Serialize)]
pub struct TimingSnapshot {
    pub request: RequestKind,
    pub phase: &'static str,
    pub runtime: Option<&'static str>,
    pub chunks_done: u64,
    pub chunks_total: u64,
    pub stages_ms: BTreeMap<&'static str, f64>,
}
impl TimingSnapshot {
    pub fn wait_ms(&self) -> f64 {
        [QUEUE, SHARED]
            .iter()
            .filter_map(|k| self.stages_ms.get(k))
            .sum()
    }
}
#[derive(Clone, Default)]
pub struct Trace(Arc<Mutex<TimingSnapshot>>);
impl Trace {
    fn state(&self) -> MutexGuard<'_, TimingSnapshot> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn snapshot(&self) -> TimingSnapshot {
        self.state().clone()
    }
    pub fn request(&self, kind: RequestKind) {
        let mut state = self.state();
        state.request = kind;
        state.phase = match kind {
            RequestKind::Computed => QUEUE,
            RequestKind::Shared => SHARED,
            RequestKind::Cached => "Cached",
        };
    }
    pub fn runtime(&self, runtime: &'static str) {
        self.state().runtime = Some(runtime);
    }
    pub fn chunks(&self, done: u64, total: u64) {
        let mut state = self.state();
        state.chunks_done = done;
        state.chunks_total = total;
    }
    pub fn finish(&self) {
        self.state().phase = "Ready";
    }
    pub(crate) fn stage(&self, phase: &'static str) -> Stage<'_> {
        self.state().phase = phase;
        Stage {
            trace: self,
            phase,
            start: Instant::now(),
        }
    }
    pub fn measure<T>(trace: Option<&Self>, phase: &'static str, work: impl FnOnce() -> T) -> T {
        let _guard = trace.map(|trace| trace.stage(phase));
        work()
    }
}
pub(crate) struct Stage<'a> {
    trace: &'a Trace,
    phase: &'static str,
    start: Instant,
}
impl Drop for Stage<'_> {
    fn drop(&mut self) {
        *self.trace.state().stages_ms.entry(self.phase).or_default() +=
            self.start.elapsed().as_secs_f64() * 1000.0;
    }
}
#[cfg(test)]
#[path = "../tests/stem_separation/telemetry.rs"]
mod tests;
