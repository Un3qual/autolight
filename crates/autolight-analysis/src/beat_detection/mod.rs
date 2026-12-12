//! Validated beat timestamps and deterministic constant-grid fitting.
pub mod grid_fit;
use grid_fit::Estimate;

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
        if !duration.is_finite()
            || duration <= 0.0
            || !valid_timestamps(&beats, duration)
            || !valid_timestamps(&downbeats, duration)
        {
            return Err("Beat model returned invalid timestamps.".into());
        }
        let grid = grid_fit::fit_validated(&beats, &downbeats, duration);
        Ok(Self {
            beats,
            downbeats,
            grid,
        })
    }
}

fn valid_timestamps(events: &[f32], duration: f64) -> bool {
    events
        .iter()
        .all(|&t| (0.0..=duration).contains(&f64::from(t)))
        && events.is_sorted_by(|a, b| a < b)
}
