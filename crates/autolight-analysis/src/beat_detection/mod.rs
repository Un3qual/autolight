//! Validated beat timestamps and deterministic constant-grid fitting.
pub mod grid_fit;
use grid_fit::{Estimate, fit_grid};

#[derive(Clone, Debug)]
pub struct Detection {
    pub beats: Vec<f32>,
    pub downbeats: Vec<f32>,
    pub grid: Result<Estimate, String>,
}
impl Detection {
    pub fn from_events(
        beats: Vec<f32>,
        downbeats: Vec<f32>,
        duration: f64,
    ) -> Result<Self, String> {
        for events in [&beats, &downbeats] {
            if !duration.is_finite()
                || duration <= 0.0
                || events
                    .iter()
                    .any(|t| !t.is_finite() || *t < 0.0 || f64::from(*t) > duration)
                || !events.is_sorted_by(|a, b| a < b)
            {
                return Err("Beat model returned invalid timestamps.".into());
            }
        }
        let grid = fit_grid(&beats, &downbeats, duration);
        Ok(Self {
            beats,
            downbeats,
            grid,
        })
    }
}
