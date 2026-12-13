use autolight_analysis::section_detection::dsp::{self, Profile, Settings};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
#[derive(Clone, Debug)]
pub struct SectionAnalysis {
    pub audio_input: Option<crate::document::provenance::audio::AudioInputProvenance>,
    pub settings: Settings,
    pub starts: Vec<f32>,
    pub scores: Arc<dsp::Scores>,
}
impl SectionAnalysis {
    pub fn derive(
        profile: Arc<Profile>,
        settings: Settings,
        cancel: &AtomicBool,
    ) -> Result<Self, String> {
        Self::derive_cached(profile, settings, cancel, None)
    }
    pub fn rederive(&self, settings: Settings, cancel: &AtomicBool) -> Result<Self, String> {
        let profile = self.scores.profile().clone();
        Self::derive_cached(profile, settings, cancel, Some(&self.scores))
    }
    fn derive_cached(
        profile: Arc<Profile>,
        settings: Settings,
        cancel: &AtomicBool,
        previous: Option<&Arc<dsp::Scores>>,
    ) -> Result<Self, String> {
        check_cancel(cancel)?;
        let settings = settings.resolve_for_execution()?;
        let scores = match previous {
            Some(scores) if scores.matches(&profile, settings)? => scores.clone(),
            _ => Arc::new(dsp::Scores::new(profile, settings, cancel)?),
        };
        let boundaries = scores.derive(settings, cancel)?;
        let mut starts = vec![0.0];
        starts.extend(boundaries.into_iter().map(|time| time as f32));
        Ok(Self {
            audio_input: None,
            settings,
            starts,
            scores,
        })
    }
    pub fn range(&self, index: usize) -> Option<(f64, f64)> {
        let start = f64::from(*self.starts.get(index)?);
        let end = self
            .starts
            .get(index + 1)
            .map_or(self.scores.profile().duration, |v| f64::from(*v));
        Some((start, end))
    }
    pub fn boundary_limits(&self, index: usize, rate: u32) -> Option<(f64, f64)> {
        if index == 0 || rate == 0 {
            return None;
        }
        let (_, next) = self.range(index)?;
        let step = (1.0 / f64::from(rate)).max(0.001);
        let left = f64::from(self.starts[index - 1]) + step;
        let right = next - step;
        (left.is_finite() && right.is_finite() && left <= right).then_some((left, right))
    }
    pub fn move_boundary(
        &mut self,
        index: usize,
        seconds: f64,
        rate: u32,
    ) -> Result<(), &'static str> {
        self.starts[index] = self.boundary_value(index, seconds, rate)?;
        Ok(())
    }

    /// Validate and round a proposed edit before taking a mutable history snapshot.
    pub fn boundary_value(
        &self,
        index: usize,
        seconds: f64,
        rate: u32,
    ) -> Result<f32, &'static str> {
        let (left, right) = self
            .boundary_limits(index, rate)
            .ok_or("The song start stays fixed.")?;
        if !seconds.is_finite() || seconds < left || seconds > right {
            return Err("Keep the boundary between its neighboring boundaries.");
        }
        // Nearest f32 rounding can cross a neighbor margin; choose the inward value.
        let mut stored = seconds as f32;
        if f64::from(stored) < left {
            stored = stored.next_up();
        } else if f64::from(stored) > right {
            stored = stored.next_down();
        }
        if !stored.is_finite() || f64::from(stored) < left || f64::from(stored) > right {
            return Err("There is no representable boundary between these neighbors.");
        }
        Ok(stored)
    }
    pub fn merge_previous(&mut self, index: usize) -> Result<(), &'static str> {
        if index == 0 || index >= self.starts.len() {
            return Err("Select a section after the first one.");
        }
        self.starts.remove(index);
        Ok(())
    }
}

pub fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Section analysis cancelled.".into())
    } else {
        Ok(())
    }
}
