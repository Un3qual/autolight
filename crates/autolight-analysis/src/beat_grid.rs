/// A constant-tempo phase reference, independent of the display's tick density.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BeatGrid {
    pub bpm: f64,
    pub first_beat: f64,
}
impl Default for BeatGrid {
    fn default() -> Self {
        Self {
            bpm: 120.0,
            first_beat: 0.0,
        }
    }
}
pub struct BeatTick {
    pub index: i64,
    pub seconds: f64,
}
impl BeatGrid {
    pub const MIN_BPM: f64 = 20.0;
    pub const MAX_BPM: f64 = 400.0;
    pub const MIN_PERIOD_SECONDS: f64 = 60.0 / Self::MAX_BPM;
    pub const MAX_PERIOD_SECONDS: f64 = 60.0 / Self::MIN_BPM;
    /// Fixed current bar size; time signatures are not configurable.
    pub const BEATS_PER_BAR: i64 = 4;
    pub fn new(bpm: f64, first_beat: f64, duration: f64) -> Result<Self, &'static str> {
        if !bpm.is_finite() || !(Self::MIN_BPM..=Self::MAX_BPM).contains(&bpm) {
            return Err("Use a BPM between 20 and 400.");
        }
        if !duration.is_finite()
            || duration <= 0.0
            || !first_beat.is_finite()
            // A short clip may contain beats but no bar start. Allow its
            // canonical bar reference just beyond the audio in that case.
            || !(0.0..=duration.max(60.0 * Self::BEATS_PER_BAR as f64 / bpm)).contains(&first_beat)
        {
            return Err("Beat 1 must be nonnegative and within the audio or first bar.");
        }
        Ok(Self { bpm, first_beat })
    }
    fn period(self) -> f64 {
        60.0 / self.bpm
    }
    fn seconds(self, index: f64) -> f64 {
        self.first_beat + index * self.period()
    }

    pub fn snap_frame(self, frame: u64, rate: u32, frames: u64) -> u64 {
        let frame = frame.min(frames);
        let rate = rate.max(1) as f64;
        let index = ((frame as f64 / rate - self.first_beat) / self.period()).floor();
        let mut best = if frame < frames - frame { 0 } else { frames };
        for index in [index, index + 1.0] {
            let candidate = self.seconds(index) * rate;
            if candidate.round() >= 0.0 && candidate.round() <= frames as f64 {
                let candidate = candidate.round() as u64;
                if candidate.abs_diff(frame) <= best.abs_diff(frame) {
                    best = candidate;
                }
            }
        }
        best
    }
    pub fn neighbor_frame(self, frame: u64, forward: bool, rate: u32, frames: u64) -> u64 {
        let rate = rate.max(1) as f64;
        // Account for frame rounding so a neighbor is strictly past the current frame.
        let edge = frame as f64 + if forward { 0.5 } else { -0.5 };
        let index = (edge / rate - self.first_beat) / self.period();
        let mut index = if forward { index.ceil() } else { index.floor() };
        let candidate = (self.seconds(index) * rate).round();
        // The threshold can land on the current beat, especially at a half-frame.
        // Step by a whole beat, rather than substituting an arbitrary audio frame.
        if (forward && candidate <= frame as f64) || (!forward && candidate >= frame as f64) {
            index += if forward { 1.0 } else { -1.0 };
        }
        (self.seconds(index) * rate)
            .round()
            .clamp(0.0, frames as f64) as u64
    }
    pub fn visible(
        self,
        start: f64,
        pixels_per_second: f64,
        width: f64,
        duration: f64,
    ) -> Vec<BeatTick> {
        if !start.is_finite()
            || !width.is_finite()
            || width <= 0.0
            || !pixels_per_second.is_finite()
            || pixels_per_second <= 0.0
            || !duration.is_finite()
        {
            return Vec::new();
        }
        let spacing = (width / 2048.0).max(8.0);
        let stride = (spacing / (self.period() * pixels_per_second))
            .max(1.0)
            .log2()
            .ceil()
            .exp2();
        let first = (((start.max(0.0) - self.first_beat) / self.period()) / stride).ceil() * stride;
        let end = (start + width / pixels_per_second).min(duration);
        let count = (((end - self.seconds(first)) / (stride * self.period())).floor() + 1.0)
            .clamp(0.0, 2049.0) as usize;
        (0..count)
            .map(|offset| {
                let index = first + offset as f64 * stride;
                BeatTick {
                    index: index as i64,
                    seconds: self.seconds(index),
                }
            })
            .collect()
    }
}

#[derive(Default)]
pub struct TapTempo {
    last: Option<f64>,
    intervals: std::collections::VecDeque<f64>,
}
impl TapTempo {
    pub fn tap(&mut self, seconds: f64) -> Option<f64> {
        let previous = self.last;
        self.last = seconds.is_finite().then_some(seconds);
        let interval = previous.map(|previous| seconds - previous);
        if !seconds.is_finite()
            || !interval.is_some_and(|interval| {
                (BeatGrid::MIN_PERIOD_SECONDS..=BeatGrid::MAX_PERIOD_SECONDS).contains(&interval)
            })
        {
            self.intervals.clear();
            return None;
        }
        self.intervals.push_back(interval.unwrap());
        if self.intervals.len() > 7 {
            self.intervals.pop_front();
        }
        Some(60.0 * self.intervals.len() as f64 / self.intervals.iter().sum::<f64>())
    }
}

#[cfg(test)]
#[path = "tests/beat_grid.rs"]
mod tests;
