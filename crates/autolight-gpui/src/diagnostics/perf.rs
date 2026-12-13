use gpui_kit::Window;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const CAPACITY: usize = 4096;
#[derive(Default)]
struct Samples(VecDeque<f64>);
impl Samples {
    fn push(&mut self, duration: Duration) {
        if self.0.len() == CAPACITY {
            self.0.pop_front();
        }
        self.0.push_back(duration.as_secs_f64() * 1000.0);
    }
    fn percentile(&self, percent: f64) -> f64 {
        percentile(self.0.iter().copied(), percent / 100.0).unwrap_or(0.0)
    }
}
#[derive(Default)]
pub struct Metrics {
    pub enabled: bool,
    pub capture: crate::diagnostics::capture::Capture,
    #[cfg(test)]
    pub rail_row_builds: usize,
    pub peak_builds: usize,
    pub spectral_jobs: usize,
    pub spectral_pool_jobs: usize,
    pub raster_jobs: usize,
    #[cfg(test)]
    pub spectrogram_plans: usize,
    #[cfg(test)]
    pub grid_refreshes: usize,
    #[cfg(test)]
    pub signal_snapshot_builds: usize,
    #[cfg(test)]
    pub completion_input_checks: usize,
    #[cfg(test)]
    pub layer_preview_builds: usize,
    #[cfg(test)]
    pub region_choice_builds: usize,
    #[cfg(test)]
    pub waveform_peak_visits: std::collections::HashMap<crate::layers::LayerId, usize>,
    #[cfg(test)]
    pub lane_geometry_visits: std::collections::HashMap<crate::layers::LayerId, usize>,
    handlers: Samples,
    paints: Samples,
    input_to_paint: Samples,
    pending_input: Option<Instant>,
    draw_times: VecDeque<Instant>,
    last_frame: Option<Instant>,
    navigation_start: Option<Instant>,
    #[cfg(feature = "profile")]
    frames: gpui_kit::profiler::FrameTimingCollector,
    #[cfg(feature = "profile")]
    navigation_draws: Samples,
}
impl Metrics {
    pub fn input(&mut self, duration: Duration) {
        if self.enabled || (self.capture.enabled && !self.capture.paused) {
            self.capture
                .sample("Input handler ms", duration.as_secs_f64() * 1000.0);
            self.handlers.push(duration);
            let started = Instant::now() - duration;
            self.pending_input.get_or_insert(started);
            self.navigation_start.get_or_insert(started);
        }
    }
    pub fn paint(&mut self, duration: Duration) {
        if self.enabled || (self.capture.enabled && !self.capture.paused) {
            self.capture
                .sample("Timeline paint ms", duration.as_secs_f64() * 1000.0);
            self.paints.push(duration);
            if let Some(started) = self.pending_input.take() {
                let elapsed = started.elapsed();
                self.capture
                    .sample("Input to timeline paint ms", elapsed.as_secs_f64() * 1000.0);
                self.input_to_paint.push(elapsed);
            }
        }
    }
    pub fn reset_frame_activity(&mut self, main: gpui_kit::WindowId) {
        // Drop pending dashboard frames without losing console navigation samples.
        let enabled = self.capture.enabled;
        self.capture.enabled = false;
        self.collect_frames(main);
        self.capture.enabled = enabled;
        self.pending_input = None;
        self.draw_times.clear();
        self.last_frame = None;
    }
    pub fn collect_frames(&mut self, main: gpui_kit::WindowId) {
        #[cfg(feature = "profile")]
        for event in self.frames.collect_unseen() {
            self.record_frame(main, event);
        }
        #[cfg(not(feature = "profile"))]
        let _ = main;
    }
    #[cfg(feature = "profile")]
    fn record_frame(&mut self, main: gpui_kit::WindowId, event: gpui_kit::profiler::FrameEvent) {
        use gpui_kit::profiler::FrameEvent;
        match event {
            FrameEvent::Draw(frame) => {
                if frame.window_id == main
                    && self
                        .navigation_start
                        .is_some_and(|start| frame.draw_start >= start)
                {
                    self.navigation_draws.push(frame.draw_duration());
                }
                if frame.window_id == main && self.capture.frame(frame.draw_start, frame.draw_end) {
                    self.draw_times.push_back(frame.draw_end);
                    self.last_frame = Some(frame.draw_end);
                }
            }
            FrameEvent::Present(frame) if frame.window_id == main => {
                if let Some(interval) = frame.animation_interval {
                    self.capture
                        .sample("Animation interval ms", interval.as_secs_f64() * 1000.0);
                }
            }
            _ => {}
        }
    }
    pub fn fps(&mut self, now: Instant) -> Option<f64> {
        while self
            .draw_times
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) > Duration::from_secs(1))
        {
            self.draw_times.pop_front();
        }
        self.last_frame
            .filter(|t| now.saturating_duration_since(*t) < Duration::from_millis(500))
            .map(|_| self.draw_times.len() as f64)
    }
    pub fn report(&mut self, window: &Window) {
        self.collect_frames(window.window_handle().window_id());
        eprintln!(
            "SPECTRO jobs spectral={} pool_requests={} raster={}",
            self.spectral_jobs, self.spectral_pool_jobs, self.raster_jobs
        );
        eprintln!(
            "PROFILE peak_builds={} handler_n={} handler_ms_p95={:.4} p99={:.4} timeline_paint_n={} timeline_paint_ms_p95={:.4} p99={:.4}",
            self.peak_builds,
            self.handlers.0.len(),
            self.handlers.percentile(95.0),
            self.handlers.percentile(99.0),
            self.paints.0.len(),
            self.paints.percentile(95.0),
            self.paints.percentile(99.0)
        );
        eprintln!(
            "APP input_to_paint_n={} handler_entry_to_paint_ms_p95={:.4} p99={:.4}",
            self.input_to_paint.0.len(),
            self.input_to_paint.percentile(95.0),
            self.input_to_paint.percentile(99.0)
        );
        #[cfg(feature = "profile")]
        {
            eprintln!(
                "NAV draw_n={} draw_ms_p95={:.4} p99={:.4}",
                self.navigation_draws.0.len(),
                self.navigation_draws.percentile(95.0),
                self.navigation_draws.percentile(99.0)
            );
            let frames = window.frame_duration_snapshot();
            let input = window.input_latency_snapshot();
            eprintln!(
                "GPUI draw_n={} draw_ms_p95={:.4} p99={:.4} input_n={} input_to_submit_ms_p95={:.4} p99={:.4}",
                frames.draw_duration_histogram.len(),
                frames.draw_duration_histogram.value_at_quantile(0.95) as f64 / 1e6,
                frames.draw_duration_histogram.value_at_quantile(0.99) as f64 / 1e6,
                input.latency_histogram.len(),
                input.latency_histogram.value_at_quantile(0.95) as f64 / 1e6,
                input.latency_histogram.value_at_quantile(0.99) as f64 / 1e6
            );
        }
        #[cfg(not(feature = "profile"))]
        {
            let _ = window;
            eprintln!(
                "Whole-window timings require --features profile. Screen presentation latency is unavailable."
            );
        }
    }
}
#[cfg(test)]
#[path = "../tests/diagnostics/perf.rs"]
mod tests;

#[derive(Default)]
pub struct CacheCounters {
    hits: std::cell::Cell<u64>,
    misses: std::cell::Cell<u64>,
    evictions: std::cell::Cell<u64>,
}
impl CacheCounters {
    pub fn observe(&self, hit: bool) {
        let value = if hit { &self.hits } else { &self.misses };
        value.set(value.get().saturating_add(1));
    }
    pub fn evict(&self, count: usize) {
        self.evictions
            .set(self.evictions.get().saturating_add(count as u64));
    }
    pub fn counts(&self) -> (u64, u64, u64) {
        (self.hits.get(), self.misses.get(), self.evictions.get())
    }
}

/// Nearest-rank percentile, shared by console reports and the dashboard.
pub(crate) fn percentile(values: impl IntoIterator<Item = f64>, q: f64) -> Option<f64> {
    let mut values: Vec<_> = values.into_iter().collect();
    if values.is_empty() {
        return None;
    }
    let rank = ((values.len() as f64 * q).ceil() as usize)
        .saturating_sub(1)
        .min(values.len() - 1);
    Some(*values.select_nth_unstable_by(rank, f64::total_cmp).1)
}
