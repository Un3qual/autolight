use super::spectrum::{Resolution, Settings, SpectrumReading};
use crate::timeline::spectrogram::WindowFunction;
use std::sync::Arc;
pub type Pair = (Option<Arc<SpectrumReading>>, Option<Arc<SpectrumReading>>);
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub source: Option<crate::processing::inputs::audio::SourceKey>,
    pub seek: u64,
    pub paired: bool,
    pub audition: Option<super::settings::BandId>,
    pub resolution: Resolution,
    pub window: WindowFunction,
    pub smoothing: u16,
}
#[derive(Default)]
pub struct Inspection {
    pub frozen: bool,
    pub hold: bool,
    pub hover: Option<f32>,
    key: Option<Key>,
    live: Pair,
    peaks: Pair,
}
impl Inspection {
    pub fn refresh(&mut self, key: Key, incoming: Pair) -> (Pair, Pair) {
        if self.key.is_some_and(|old| old != key) {
            self.frozen = false;
            self.live = (None, None);
            self.clear_peaks();
        }
        self.key = Some(key);
        if !self.frozen {
            if self.hold {
                Self::retain_peak(&mut self.peaks.0, &incoming.0, &self.live.0);
                Self::retain_peak(&mut self.peaks.1, &incoming.1, &self.live.1);
            }
            self.live = incoming;
        }
        (
            self.live.clone(),
            if self.hold {
                self.peaks.clone()
            } else {
                (None, None)
            },
        )
    }
    fn retain_peak(
        peak: &mut Option<Arc<SpectrumReading>>,
        incoming: &Option<Arc<SpectrumReading>>,
        previous: &Option<Arc<SpectrumReading>>,
    ) {
        let Some(incoming) = incoming else {
            return;
        };
        if previous.as_ref().is_some_and(|p| Arc::ptr_eq(p, incoming)) && peak.is_some() {
            return;
        }
        let mut next = (**incoming).clone();
        if let Some(old) = peak.as_ref().filter(|p| {
            p.generation == incoming.generation && p.frequencies_hz == incoming.frequencies_hz
        }) {
            for (db, old) in next.bins_dbfs.iter_mut().zip(&old.bins_dbfs) {
                *db = db.max(*old);
            }
        }
        *peak = Some(Arc::new(next));
    }
    pub fn clear_peaks(&mut self) {
        self.peaks = (None, None);
    }
}
pub fn y(settings: Settings, frequency: f32, db: f32) -> f32 {
    let tilt = f32::from(settings.tilt_half_db) * 0.5 * (frequency.max(1.0) / 1000.0).log2();
    ((12.0 - db - tilt) / f32::from(settings.range_db)).clamp(0.0, 1.0)
}
pub fn db_at(reading: &SpectrumReading, hz: f32) -> Option<f32> {
    if reading.bins_dbfs.is_empty() || reading.frequencies_hz.len() != reading.bins_dbfs.len() {
        return None;
    }
    let hi = reading
        .frequencies_hz
        .partition_point(|f| *f < hz)
        .min(reading.bins_dbfs.len() - 1);
    if hi == 0 {
        return Some(reading.bins_dbfs[0]);
    }
    let lo = hi - 1;
    let ratio = (hz / reading.frequencies_hz[lo]).ln()
        / (reading.frequencies_hz[hi] / reading.frequencies_hz[lo]).ln();
    Some(
        reading.bins_dbfs[lo]
            + (reading.bins_dbfs[hi] - reading.bins_dbfs[lo]) * ratio.clamp(0.0, 1.0),
    )
}
#[cfg(test)]
#[path = "../../tests/processing/eq/spectrum_display.rs"]
mod tests;
