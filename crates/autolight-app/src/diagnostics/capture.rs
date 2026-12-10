use serde::Serialize;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
pub const HISTORY_LIMIT: usize = 512;
pub use crate::processing::jobs::Outcome;
#[derive(Clone)]
pub struct Span {
    pub stem: Option<autolight_models::stem_separation::Trace>,
    pub id: u64,
    epoch: u64,
    requested: Instant,
    pub started: Arc<OnceLock<Instant>>,
    pub ended: Arc<OnceLock<Instant>>,
}
impl Span {
    pub fn measure<T>(span: Option<&Self>, work: impl FnOnce() -> T) -> T {
        if span.is_some() {
            Self::measure_timed(span, work).0
        } else {
            work()
        }
    }
    pub fn measure_timed<T>(span: Option<&Self>, work: impl FnOnce() -> T) -> (T, Duration) {
        let started = Instant::now();
        if let Some(s) = span {
            let _ = s.started.set(started);
        }
        let result = work();
        let ended = Instant::now();
        if let Some(s) = span {
            let _ = s.ended.set(ended);
        }
        (result, ended.duration_since(started))
    }
}
#[derive(Clone, Serialize)]
pub struct Run {
    pub stem: Option<autolight_models::stem_separation::TimingSnapshot>,
    pub id: u64,
    pub kind: String,
    pub mode: String,
    pub layer: String,
    pub name: String,
    pub settings: String,
    pub audio_seconds: Option<f64>,
    pub at_s: f64,
    pub queue_ms: Option<f64>,
    pub work_ms: Option<f64>,
    pub publish_ms: Option<f64>,
    pub total_ms: f64,
    pub redraw_ms: Option<f64>,
    pub speed_x: Option<f64>,
    pub outcome: Outcome,
}
#[derive(Clone, Serialize)]
pub struct Event {
    pub at_s: f64,
    pub message: String,
}
#[derive(Clone)]
pub struct Active {
    pub span: Span,
    run: Run,
}
#[derive(Clone, PartialEq, Serialize)]
pub struct Point {
    pub seconds: f64,
    pub value: f64,
}
#[derive(Clone, Serialize, Default)]
pub struct ActiveJob {
    pub kind: String,
    pub name: String,
    pub mode: String,
    pub phase: String,
    pub elapsed_ms: f64,
}
#[derive(Clone, Serialize, Default)]
pub struct Snapshot {
    pub active: Vec<ActiveJob>,
    pub elapsed_s: f64,
    pub omitted_active: u64,
    pub runs: Vec<Run>,
    pub events: Vec<Event>,
    pub series: BTreeMap<String, Vec<Point>>,
}
pub struct Capture {
    #[cfg(any(test, feature = "test-support"))]
    pub snapshots: std::cell::Cell<u64>,
    omitted_active: u64,
    pub enabled: bool,
    pub paused: bool,
    epoch: u64,
    next_id: u64,
    origin: Instant,
    epoch_started: Instant,
    pub runs: VecDeque<Run>,
    pub events: VecDeque<Event>,
    pub active: BTreeMap<u64, Active>,
    awaiting_draw: VecDeque<(u64, Instant, Instant)>,
    pub series: BTreeMap<String, VecDeque<Point>>,
}
impl Default for Capture {
    fn default() -> Self {
        Self {
            #[cfg(any(test, feature = "test-support"))]
            snapshots: Default::default(),
            omitted_active: 0,
            enabled: false,
            paused: false,
            epoch: 0,
            next_id: 0,
            origin: Instant::now(),
            epoch_started: Instant::now(),
            runs: VecDeque::new(),
            events: VecDeque::new(),
            active: BTreeMap::new(),
            awaiting_draw: VecDeque::new(),
            series: BTreeMap::new(),
        }
    }
}
impl Capture {
    pub fn observe_stem(&mut self, span: &mut Span) -> autolight_models::stem_separation::Trace {
        let trace = autolight_models::stem_separation::Trace::default();
        span.stem = Some(trace.clone());
        if let Some(active) = self.active.get_mut(&span.id) {
            active.span.stem = span.stem.clone();
        }
        trace
    }
    pub fn start(&mut self) {
        self.enabled = true;
        self.paused = false;
        self.reset();
    }
    pub fn pause(&mut self, paused: bool) {
        self.paused = paused;
        self.epoch += 1;
        self.epoch_started = Instant::now();
        self.active.clear();
        self.awaiting_draw.clear();
    }
    pub fn reset(&mut self) {
        self.epoch += 1;
        self.origin = Instant::now();
        self.epoch_started = self.origin;
        self.runs.clear();
        self.events.clear();
        self.active.clear();
        self.awaiting_draw.clear();
        self.series.clear();
        self.omitted_active = 0;
    }
    pub fn begin(
        &mut self,
        kind: &str,
        mode: &str,
        layer: &str,
        name: &str,
        settings: &str,
        audio_seconds: Option<f64>,
    ) -> Option<Span> {
        if !self.enabled || self.paused {
            return None;
        }
        if self.active.len() == HISTORY_LIMIT && self.active.pop_first().is_some() {
            self.omitted_active = self.omitted_active.saturating_add(1);
        }
        self.next_id += 1;
        let span = Span {
            stem: None,
            id: self.next_id,
            epoch: self.epoch,
            requested: Instant::now(),
            started: Arc::new(OnceLock::new()),
            ended: Arc::new(OnceLock::new()),
        };
        self.active.insert(
            span.id,
            Active {
                span: span.clone(),
                run: Run {
                    stem: None,
                    id: span.id,
                    kind: kind.into(),
                    mode: mode.into(),
                    layer: layer.into(),
                    name: name.into(),
                    settings: settings.into(),
                    audio_seconds: audio_seconds.filter(|v| v.is_finite() && *v > 0.0),
                    at_s: self.origin.elapsed().as_secs_f64(),
                    queue_ms: None,
                    work_ms: None,
                    publish_ms: None,
                    total_ms: 0.0,
                    redraw_ms: None,
                    speed_x: None,
                    outcome: Outcome::Published,
                },
            },
        );
        Some(span)
    }
    /// A render intent may wait for mouse-up or a previous worker before scheduling.
    pub fn include_queue_wait(&mut self, span: &mut Span, requested: Instant) {
        span.requested = requested.max(self.epoch_started);
        if let Some(active) = self.active.get_mut(&span.id) {
            active.span.requested = span.requested;
            active.run.at_s = span
                .requested
                .saturating_duration_since(self.origin)
                .as_secs_f64();
        }
    }
    pub fn elapsed_in_epoch(&self, requested: Instant) -> Duration {
        requested.max(self.epoch_started).elapsed()
    }
    /// Import duration becomes available only after decoding completes.
    pub fn audio_duration(&mut self, span: &Span, seconds: f64) {
        if let Some(active) = self.active.get_mut(&span.id) {
            active.run.audio_seconds = (seconds.is_finite() && seconds > 0.0).then_some(seconds);
        }
    }
    pub fn finish(&mut self, span: Span, outcome: Outcome) {
        self.finish_at(span, outcome, Instant::now());
    }
    pub fn finish_at(&mut self, span: Span, outcome: Outcome, now: Instant) {
        let Some(Active { mut run, .. }) = self.active.remove(&span.id) else {
            return;
        };
        if !self.enabled || self.paused || span.epoch != self.epoch {
            return;
        }
        run.outcome = outcome;
        run.total_ms = ms(now.saturating_duration_since(span.requested));
        run.queue_ms = span
            .started
            .get()
            .map(|v| ms(v.saturating_duration_since(span.requested)));
        run.work_ms = span
            .started
            .get()
            .zip(span.ended.get())
            .map(|(a, b)| ms(b.saturating_duration_since(*a)));
        run.publish_ms = span
            .ended
            .get()
            .map(|v| ms(now.saturating_duration_since(*v)));
        if let Some(trace) = &span.stem {
            let details = trace.snapshot();
            let wait = details.wait_ms();
            run.queue_ms = run.queue_ms.map(|v| v + wait);
            run.work_ms = run.work_ms.map(|v| (v - wait).max(0.0));
            run.mode = format!("{} · {:?}", run.mode, details.request);
            run.stem = Some(details);
        }
        run.speed_x = run
            .audio_seconds
            .zip(run.work_ms)
            .and_then(|(s, m)| (m > 0.0).then_some(s * 1000.0 / m))
            .filter(|v| v.is_finite());
        if run.stem.as_ref().is_some_and(|s| {
            s.request != autolight_models::stem_separation::RequestKind::Computed
                || outcome != Outcome::Published
                || s.chunks_total == 0
                || s.chunks_done != s.chunks_total
        }) {
            run.speed_x = None;
        }
        if outcome == Outcome::Published {
            push(&mut self.awaiting_draw, (run.id, span.requested, now));
        }
        self.event(&format!("{} · {} · {:?}", run.name, run.kind, outcome));
        push(&mut self.runs, run);
    }
    #[cfg(any(test, feature = "profile", feature = "test-support"))]
    pub fn frame(&mut self, start: Instant, end: Instant) -> bool {
        if !self.enabled || self.paused || start < self.origin {
            return false;
        }
        self.sample_at(
            "Main draw ms",
            end,
            ms(end.saturating_duration_since(start)),
        );
        self.awaiting_draw.retain(|(id, requested, published)| {
            if start < *published {
                return true;
            }
            if let Some(run) = self.runs.iter_mut().find(|r| r.id == *id) {
                run.redraw_ms = Some(ms(end.saturating_duration_since(*requested)));
            }
            false
        });
        true
    }
    fn sample_at(&mut self, name: &str, at: Instant, value: f64) {
        if self.enabled && !self.paused && value.is_finite() && at >= self.origin {
            if !self.series.contains_key(name) && self.series.len() >= 32 {
                return;
            }
            push(
                self.series.entry(name.into()).or_default(),
                Point {
                    seconds: at.saturating_duration_since(self.origin).as_secs_f64(),
                    value,
                },
            );
        }
    }
    pub fn sample(&mut self, name: &str, value: f64) {
        self.sample_at(name, Instant::now(), value);
    }
    pub fn event(&mut self, message: &str) {
        if self.enabled && !self.paused {
            push(
                &mut self.events,
                Event {
                    at_s: self.origin.elapsed().as_secs_f64(),
                    message: message.into(),
                },
            );
        }
    }
    /// Small polling view of running work; completed history is borrowed by the dashboard.
    pub fn active_jobs(&self) -> Vec<ActiveJob> {
        self.active
            .values()
            .map(|a| ActiveJob {
                kind: a.run.kind.clone(),
                name: a.run.name.clone(),
                mode: a.run.mode.clone(),
                phase: a
                    .span
                    .stem
                    .as_ref()
                    .filter(|_| a.span.ended.get().is_none())
                    .map(|t| t.snapshot())
                    .filter(|s| !s.phase.is_empty())
                    .map(|s| {
                        if s.phase == "Chunks" {
                            format!("Chunks {} / {}", s.chunks_done, s.chunks_total)
                        } else {
                            s.phase.into()
                        }
                    })
                    .unwrap_or_else(|| {
                        if a.span.started.get().is_none() {
                            "Queued"
                        } else if a.span.ended.get().is_none() {
                            "Working"
                        } else {
                            "Awaiting publication"
                        }
                        .into()
                    }),
                elapsed_ms: ms(a.span.requested.elapsed()),
            })
            .collect()
    }
    pub fn snapshot(&self) -> Snapshot {
        #[cfg(any(test, feature = "test-support"))]
        self.snapshots.set(self.snapshots.get() + 1);
        Snapshot {
            active: self.active_jobs(),
            elapsed_s: self.origin.elapsed().as_secs_f64(),
            omitted_active: self.omitted_active,
            runs: self.runs.iter().cloned().collect(),
            events: self.events.iter().cloned().collect(),
            series: self
                .series
                .iter()
                .map(|(k, v)| (k.clone(), v.iter().cloned().collect()))
                .collect(),
        }
    }
}
fn push<T>(values: &mut VecDeque<T>, value: T) {
    if values.len() == HISTORY_LIMIT {
        values.pop_front();
    }
    values.push_back(value);
}
fn ms(value: Duration) -> f64 {
    value.as_secs_f64() * 1000.0
}

#[cfg(test)]
#[path = "../tests/diagnostics/capture.rs"]
mod tests;
