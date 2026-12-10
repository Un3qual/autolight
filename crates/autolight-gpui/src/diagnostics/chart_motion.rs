use super::capture::Point;
use std::time::{Duration, Instant};

// Only contractions animate; new measurements and larger peaks are immediate.
pub(super) const TRANSITION: Duration = Duration::from_millis(250);
#[derive(Default)]
pub(super) struct Motion {
    pub data: Vec<Point>,
    pub range: [f64; 4],
    from_y: [f64; 2],
    changed: Option<Instant>,
    paused: Option<Instant>,
}
impl Motion {
    pub fn update(&mut self, mut data: Vec<Point>, memory: bool, now: Instant) -> bool {
        data.retain(|p| p.seconds.is_finite() && p.value.is_finite());
        data.sort_unstable_by(|a, b| a.seconds.total_cmp(&b.seconds));
        if self.data == data {
            return false;
        }
        let previous_range = self.displayed_range(now);
        let target_range = range(&data, memory);
        let first = self.data.is_empty() || data.is_empty();
        self.range = target_range;
        self.from_y = if first {
            [self.range[2], self.range[3]]
        } else {
            [
                previous_range[2].min(self.range[2]),
                previous_range[3].max(self.range[3]),
            ]
        };
        self.data = data;
        self.changed = (self.from_y != self.range[2..]).then_some(now);
        true
    }
    fn progress(&self, now: Instant) -> f64 {
        self.changed
            .map_or(1.0, |at| {
                self.paused
                    .unwrap_or(now)
                    .saturating_duration_since(at)
                    .as_secs_f64()
                    / TRANSITION.as_secs_f64()
            })
            .clamp(0.0, 1.0)
    }
    pub fn positions(&self, now: Instant) -> Vec<(f64, f64)> {
        let range = self.displayed_range(now);
        self.data.iter().map(|p| position(p, range)).collect()
    }
    pub fn displayed_range(&self, now: Instant) -> [f64; 4] {
        let t = 1.0 - (1.0 - self.progress(now)).powi(3);
        std::array::from_fn(|i| {
            if i < 2 {
                self.range[i]
            } else {
                lerp(self.from_y[i - 2], self.range[i], t)
            }
        })
    }
    pub fn animating(&self, now: Instant) -> bool {
        self.paused.is_none() && self.progress(now) < 1.0
    }
    pub fn pause(&mut self, paused: bool, now: Instant) {
        if paused && self.paused.is_none() {
            self.paused = Some(now);
        } else if !paused
            && let Some(at) = self.paused.take()
            && let Some(changed) = &mut self.changed
        {
            *changed += now.saturating_duration_since(at);
        }
    }
    pub fn nearest(&self, x: f64, now: Instant) -> Option<usize> {
        self.positions(now)
            .iter()
            .enumerate()
            .filter(|(_, p)| (0.0..=1.0).contains(&p.0))
            .min_by(|(_, a), (_, b)| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()))
            .map(|(i, _)| i)
    }
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn position(p: &Point, r: [f64; 4]) -> (f64, f64) {
    let x = if r[1] == r[0] {
        0.5
    } else {
        (p.seconds - r[0]) / (r[1] - r[0])
    };
    (x, 1.0 - (p.value - r[2]) / (r[3] - r[2]))
}
fn range(data: &[Point], memory: bool) -> [f64; 4] {
    let start = data.first().map_or(0.0, |p| p.seconds);
    let end = data.last().map_or(0.0, |p| p.seconds);
    // Keep a usable time scale even for a single measurement.
    let start = start.min(end - TRANSITION.as_secs_f64());
    let min = data.iter().map(|p| p.value).fold(f64::INFINITY, f64::min);
    let max = data.iter().map(|p| p.value).fold(0.0, f64::max);
    let lo = if memory && min.is_finite() {
        (min / 8.0).floor() * 8.0
    } else {
        min.min(0.0)
    };
    let hi = if memory {
        (max / 8.0).ceil() * 8.0
    } else {
        nice_max(max)
    };
    [start, end, lo, if hi > lo { hi } else { lo + 1.0 }]
}
fn nice_max(v: f64) -> f64 {
    if v <= 0.0 {
        return 1.0;
    }
    let power = 10.0_f64.powf(v.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|n| n * power)
        .find(|n| *n >= v)
        .unwrap_or(power * 10.0)
}
#[cfg(test)]
#[path = "../tests/diagnostics/diagnostics_chart.rs"]
mod tests;
