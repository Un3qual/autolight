//! Cached, stereo-safe level, activity and local spectral contrast measurements.
//! Activity and contrast are dimensionless indicators, not perceived loudness or section labels.
mod extract;
mod profile;
mod settings;
pub use extract::analyze;
pub use settings::{Aggregation, Band, Config, Method};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};
const FEATURE_COUNT: usize = 24;
const STEP_SECONDS: f64 = 0.05;
#[derive(Debug)]
pub struct Profile {
    data: Arc<Measurements>,
    // At most one raw contrast window per consumer; display edits borrow its values.
    novelty: Mutex<Option<Novelty>>,
}
#[derive(Debug)]
struct Measurements {
    /// Mean-square sample amplitude, averaged across channels; no downmix.
    powers: Vec<f64>,
    /// Hann-windowed one-sided spectral powers: <250, 250–2000, >2000 Hz.
    band_powers: Vec<[f64; 3]>,
    /// Native EBU R128 400 ms momentary readings at each bin end, silence floored at −120.
    momentary_lufs: Vec<f32>,
    /// Mean positive difference of compressed log-frequency band amplitudes.
    positive_flux: Vec<f32>,
    rhythmic_floor: OnceLock<f64>,
    duration: f64,
    step_seconds: f64,
    features: Vec<[f32; FEATURE_COUNT]>,
}
impl Profile {
    fn from_data(data: Arc<Measurements>) -> Self {
        Self {
            data,
            novelty: Mutex::new(None),
        }
    }

    /// Shares measurements and their fixed rhythmic floor, with a separate novelty cache.
    pub fn fork(&self) -> Self {
        Self::from_data(self.data.clone())
    }
}
#[derive(Debug)]
struct Novelty {
    window: usize,
    values: Arc<[f64]>,
}
fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Energy analysis cancelled.".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/energy_detection/methods.rs"]
mod tests;
