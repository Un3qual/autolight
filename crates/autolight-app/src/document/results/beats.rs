use crate::document::results::Completed;
use autolight_analysis::beat_detection::grid_fit::Estimate;
use std::sync::Arc;
#[derive(Clone, Debug)]
pub struct BeatAnalysis {
    pub audio_input: Option<crate::document::provenance::audio::AudioInputProvenance>,
    pub beats: Vec<f32>,
    pub downbeats: Vec<f32>,
    pub grid: Result<Estimate, String>,
}
impl From<autolight_analysis::beat_detection::Detection> for BeatAnalysis {
    fn from(output: autolight_analysis::beat_detection::Detection) -> Self {
        Self {
            audio_input: None,
            beats: output.beats,
            downbeats: output.downbeats,
            grid: output.grid,
        }
    }
}
#[cfg(any(test, feature = "test-support"))]
impl BeatAnalysis {
    pub fn from_events(
        beats: Vec<f32>,
        downbeats: Vec<f32>,
        duration: f64,
    ) -> Result<Self, String> {
        autolight_analysis::beat_detection::Detection::from_events(beats, downbeats, duration)
            .map(Self::from)
    }
}
/// Completed beat detection and its offset-adjusted review output.
#[derive(Clone)]
pub struct AnalysisState {
    /// Raw model events retained independently of the offset-adjusted `output`.
    pub completed: Completed<BeatAnalysis>,
    pub estimate: Option<Estimate>,
    pub output: Option<Arc<BeatAnalysis>>,
    pub offset_seconds: f64,
}
impl Default for AnalysisState {
    fn default() -> Self {
        Self {
            completed: Completed::default(),
            estimate: None,
            output: None,
            offset_seconds: 0.0,
        }
    }
}
impl AnalysisState {
    pub fn unshifted_output(&self) -> Option<&Arc<BeatAnalysis>> {
        self.completed.output.as_ref()
    }
    pub fn set_offset_seconds(
        &mut self,
        offset_seconds: f64,
        duration_seconds: f64,
    ) -> Result<(), String> {
        if !offset_seconds.is_finite()
            || !duration_seconds.is_finite()
            || duration_seconds <= 0.0
            || offset_seconds.abs() > duration_seconds
        {
            return Err("Enter a timing offset within the audio duration.".into());
        }
        if self.offset_seconds == offset_seconds {
            return Ok(());
        }
        self.offset_seconds = offset_seconds;
        if let Some(original) = &self.completed.output {
            let output = shifted_output(original, offset_seconds, duration_seconds);
            if self.estimate.is_some() {
                self.estimate = output.grid.as_ref().ok().copied();
            }
            self.output = Some(output);
            self.completed.run += 1;
        }
        Ok(())
    }
    pub fn accept_output(&mut self, duration_seconds: f64) {
        let Some(original) = &self.completed.output else {
            return;
        };
        let output = shifted_output(original, self.offset_seconds, duration_seconds);
        self.estimate = output.grid.as_ref().ok().copied();
        self.output = Some(output);
    }
}

fn shifted_output(
    original: &Arc<BeatAnalysis>,
    offset_seconds: f64,
    duration_seconds: f64,
) -> Arc<BeatAnalysis> {
    if offset_seconds == 0.0 {
        return original.clone();
    }
    let shifted = |events: &[f32]| {
        events
            .iter()
            .map(|&time| f64::from(time) + offset_seconds)
            .filter(|time| (0.0..=duration_seconds).contains(time))
            .map(|time| time as f32)
            .collect()
    };
    let grid = original.grid.clone().map(|mut estimate| {
        estimate.grid.first_beat =
            (estimate.grid.first_beat + offset_seconds).rem_euclid(240.0 / estimate.grid.bpm);
        estimate
    });
    Arc::new(BeatAnalysis {
        audio_input: original.audio_input.clone(),
        beats: shifted(&original.beats),
        downbeats: shifted(&original.downbeats),
        grid,
    })
}
