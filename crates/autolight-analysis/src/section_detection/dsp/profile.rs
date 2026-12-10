use super::{
    Algorithm, FEATURE_COUNT, Settings, TIMBRE_COUNT, check_cancel,
    correlation::{self, checkerboard},
    spectral,
};
use std::{
    collections::BTreeSet,
    sync::{Arc, atomic::AtomicBool},
};
#[derive(Clone, Debug)]
pub struct Profile {
    pub features: Vec<[f32; FEATURE_COUNT]>,
    pub levels_db: Vec<f32>,
    pub sonara_boundaries: Option<Vec<f64>>,
    pub duration: f64,
    pub step_seconds: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScoreKey {
    TimbreHarmony(usize),
    Energy(usize),
    Spectral(u8),
    Sonara,
}
impl ScoreKey {
    fn radius(self) -> usize {
        match self {
            Self::TimbreHarmony(radius) | Self::Energy(radius) => radius,
            Self::Spectral(_) | Self::Sonara => 0,
        }
    }
}
#[derive(Debug, Default)]
struct ScoreValues {
    values: Vec<f64>,
    maximum: f64,
    mean: f64,
    deviation: f64,
}

/// Novelty scores retain their exact profile so reuse cannot outlive or mutate its input.
#[derive(Debug)]
pub struct Scores {
    profile: Arc<Profile>,
    key: ScoreKey,
    values: ScoreValues,
}
impl Scores {
    /// Resolves settings and validates descriptors, then scores the retained profile.
    /// Cancellation is checked before and after scoring; no selection settings suppress scores.
    pub fn new(
        profile: Arc<Profile>,
        settings: Settings,
        cancel: &AtomicBool,
    ) -> Result<Self, String> {
        check_cancel(cancel)?;
        let settings = settings.resolve_for_execution()?;
        profile.validate(cancel)?;
        let key = profile.score_key(settings);
        let values = profile.score(key, cancel)?;
        check_cancel(cancel)?;
        Ok(Self {
            profile,
            key,
            values,
        })
    }
    /// The immutable profile retained by these scores.
    pub fn profile(&self) -> &Arc<Profile> {
        &self.profile
    }
    /// Matches the exact profile Arc and effective algorithm/radius/groups after normalization.
    /// Selection-only edits match; invalid settings return an error.
    pub fn matches(&self, profile: &Arc<Profile>, settings: Settings) -> Result<bool, String> {
        let settings = settings.resolve_for_execution()?;
        Ok(Arc::ptr_eq(&self.profile, profile) && self.key == profile.score_key(settings))
    }
    /// Selects boundaries without rescoring, honoring cancellation even when scores are reused.
    /// Invalid settings or a changed effective scoring key return an error.
    pub fn derive(&self, settings: Settings, cancel: &AtomicBool) -> Result<Vec<f64>, String> {
        check_cancel(cancel)?;
        let settings = settings.resolve_for_execution()?;
        if self.key != self.profile.score_key(settings) {
            return Err("Section score settings changed.".into());
        }
        self.profile
            .select(&self.values, self.key, settings, cancel)
    }
}

impl Profile {
    /// Returns sorted interior boundaries. Minimum length also applies to both song edges.
    pub fn derive(&self, settings: Settings, cancel: &AtomicBool) -> Result<Vec<f64>, String> {
        check_cancel(cancel)?;
        let settings = settings.resolve_for_execution()?;
        self.validate(cancel)?;
        let key = self.score_key(settings);
        if settings.algorithm != Algorithm::Sonara
            && self.duration < f64::from(settings.minimum_seconds) * 2.0
        {
            return Ok(Vec::new());
        }
        let scores = self.score(key, cancel)?;
        self.select(&scores, key, settings, cancel)
    }
    fn validate(&self, cancel: &AtomicBool) -> Result<(), String> {
        if !self.duration.is_finite()
            || self.duration < 0.0
            || !self.step_seconds.is_finite()
            || !(0.05..=5.0).contains(&self.step_seconds)
            || (self.duration / self.step_seconds).ceil() != self.features.len() as f64
            || self.levels_db.len() != self.features.len()
        {
            return Err("Section descriptors have invalid timing.".into());
        }
        for (i, frame) in self.features.iter().enumerate() {
            if i % 128 == 0 {
                check_cancel(cancel)?;
            }
            if frame.iter().any(|value| !value.is_finite()) || !self.levels_db[i].is_finite() {
                return Err("Section descriptors contain non-finite values.".into());
            }
        }
        Ok(())
    }
    fn score_key(&self, settings: Settings) -> ScoreKey {
        let radius = || {
            (f64::from(settings.context_seconds) / self.step_seconds)
                .floor()
                .max(1.0) as usize
        };
        match settings.algorithm {
            Algorithm::TimbreHarmony => ScoreKey::TimbreHarmony(radius()),
            Algorithm::Energy => ScoreKey::Energy(radius()),
            Algorithm::Spectral => ScoreKey::Spectral(settings.groups),
            Algorithm::Sonara => ScoreKey::Sonara,
        }
    }
    fn native_boundaries(&self) -> Result<&[f64], String> {
        let boundaries = self
            .sonara_boundaries
            .as_ref()
            .ok_or_else(|| "Analyze audio to compute Sonara sections.".to_owned())?;
        if boundaries.iter().any(|t| {
            !t.is_finite()
                || *t < super::super::sonara::MINIMUM_SECONDS
                || *t > self.duration - super::super::sonara::MINIMUM_SECONDS
        }) || boundaries
            .windows(2)
            .any(|w| w[1] - w[0] < super::super::sonara::MINIMUM_SECONDS)
        {
            return Err("Cached Sonara boundaries have invalid timing or spacing.".into());
        }
        Ok(boundaries)
    }
    fn score(&self, key: ScoreKey, cancel: &AtomicBool) -> Result<ScoreValues, String> {
        if key == ScoreKey::Sonara {
            self.native_boundaries()?;
            return Ok(ScoreValues::default());
        }
        let radius = key.radius();
        // Minimum duration belongs to selection; later edits may permit these scores.
        if self.features.len() <= radius * 2 + 1 {
            return Ok(ScoreValues::default());
        }
        let (mut values, smoothing) = match key {
            ScoreKey::TimbreHarmony(_) => {
                let features = normalized_features(&self.features, cancel)?;
                let kernel = gaussian_checkerboard_kernel(radius);
                (checkerboard(&features, &kernel, cancel)?, 0.75)
            }
            ScoreKey::Energy(_) => {
                let mut values = vec![0.0; self.levels_db.len()];
                for (i, value) in values
                    .iter_mut()
                    .enumerate()
                    .take(self.levels_db.len() - radius)
                    .skip(radius)
                {
                    if i % 128 == 0 {
                        check_cancel(cancel)?;
                    }
                    let before = &self.levels_db[i - radius..i];
                    let after = &self.levels_db[i..i + radius];
                    *value = (after.iter().map(|v| f64::from(*v)).sum::<f64>()
                        - before.iter().map(|v| f64::from(*v)).sum::<f64>())
                    .abs()
                        / radius as f64;
                }
                // Half a dB of absolute contrast prevents flat recordings being normalized into sections.
                if values.iter().copied().fold(0.0_f64, f64::max) < 0.5 {
                    return Ok(ScoreValues::default());
                }
                (values, 1.0)
            }
            ScoreKey::Spectral(groups) => {
                let features = normalized_features(&self.features, cancel)?;
                (
                    spectral::novelty(&features, usize::from(groups), cancel)?,
                    0.0,
                )
            }
            ScoreKey::Sonara => {
                return Err("Analyze audio to compute Sonara sections.".into());
            }
        };
        values[..radius].fill(0.0);
        let end = values.len() - radius;
        values[end..].fill(0.0);
        if smoothing > 0.0 {
            values = smooth_values(&values, smoothing, cancel)?;
        }
        // Smoothing must not reintroduce the incomplete-kernel edge scores.
        values[..radius].fill(0.0);
        values[end..].fill(0.0);
        let maximum = values.iter().copied().fold(0.0_f64, f64::max);
        if maximum == 0.0 {
            return Ok(ScoreValues::default());
        }
        let mean = values.iter().map(|value| value / maximum).sum::<f64>() / values.len() as f64;
        let deviation = (values
            .iter()
            .map(|value| (value / maximum - mean).powi(2))
            .sum::<f64>()
            / values.len() as f64)
            .sqrt();
        Ok(ScoreValues {
            values,
            maximum,
            mean,
            deviation,
        })
    }
    fn select(
        &self,
        scores: &ScoreValues,
        key: ScoreKey,
        settings: Settings,
        cancel: &AtomicBool,
    ) -> Result<Vec<f64>, String> {
        check_cancel(cancel)?;
        if key == ScoreKey::Sonara {
            return self.native_boundaries().map(<[f64]>::to_vec);
        }
        let absolute_floor = if settings.algorithm == Algorithm::TimbreHarmony {
            0.12 * (-f64::from(settings.sensitivity) / 40.0).exp()
        } else {
            1e-6
        };
        if self.duration < f64::from(settings.minimum_seconds) * 2.0
            || scores.maximum < absolute_floor
        {
            return Ok(Vec::new());
        }
        let values = &scores.values;
        let radius = key.radius();
        let end = values.len() - radius;
        let (maximum, mean, deviation) = (scores.maximum, scores.mean, scores.deviation);
        let threshold =
            (mean + (1.75 - f64::from(settings.sensitivity) / 50.0) * deviation).max(0.12);
        let minimum = f64::from(settings.minimum_seconds);
        let mut candidates = Vec::new();
        for i in radius.max(1)..end.min(values.len() - 1) {
            if i % 128 == 0 {
                check_cancel(cancel)?;
            }
            let time = i as f64 * self.step_seconds;
            if time >= minimum
                && time <= self.duration - minimum
                && values[i] >= absolute_floor
                && values[i] / maximum >= threshold
                && values[i] > values[i - 1]
                && values[i] >= values[i + 1]
            {
                candidates.push(i);
            }
        }
        check_cancel(cancel)?;
        candidates.sort_unstable_by(|a, b| values[*b].total_cmp(&values[*a]).then(a.cmp(b)));
        check_cancel(cancel)?;
        let distance = (minimum / self.step_seconds).ceil() as usize;
        let mut chosen = BTreeSet::new();
        for i in candidates {
            check_cancel(cancel)?;
            if chosen
                .range(i.saturating_sub(distance - 1)..i.saturating_add(distance))
                .next()
                .is_none()
            {
                chosen.insert(i);
            }
        }
        Ok(chosen
            .into_iter()
            .map(|i| i as f64 * self.step_seconds)
            .collect())
    }
}

fn gaussian_weights(sigma: f64) -> Vec<f64> {
    let radius = (4.0 * sigma).round() as isize;
    let mut weights: Vec<_> = (-radius..=radius)
        .map(|i| (-0.5 * (i as f64 / sigma).powi(2)).exp())
        .collect();
    let total: f64 = weights.iter().sum();
    weights.iter_mut().for_each(|weight| *weight /= total);
    weights
}

fn normalized_features(
    features: &[[f32; FEATURE_COUNT]],
    cancel: &AtomicBool,
) -> Result<Vec<[f32; FEATURE_COUNT]>, String> {
    let mut smooth = correlation::smooth_features(features, &gaussian_weights(1.0), cancel)?;
    let mut means = [0.0_f64; FEATURE_COUNT];
    for (i, frame) in smooth.iter().enumerate() {
        if i % 128 == 0 {
            check_cancel(cancel)?;
        }
        for (mean, value) in means.iter_mut().zip(frame) {
            *mean += f64::from(*value) / smooth.len() as f64;
        }
    }
    let mut deviations = [0.0_f64; FEATURE_COUNT];
    for (i, frame) in smooth.iter().enumerate() {
        if i % 128 == 0 {
            check_cancel(cancel)?;
        }
        for ((deviation, value), mean) in deviations.iter_mut().zip(frame).zip(means) {
            *deviation += (f64::from(*value) - mean).powi(2) / smooth.len() as f64;
        }
    }
    deviations
        .iter_mut()
        .for_each(|value| *value = value.sqrt().max(0.1));
    for (i, frame) in smooth.iter_mut().enumerate() {
        if i % 128 == 0 {
            check_cancel(cancel)?;
        }
        for ((value, mean), deviation) in frame.iter_mut().zip(means).zip(deviations) {
            *value = ((f64::from(*value) - mean) / deviation) as f32;
        }
        let (timbre, chroma) = frame.split_at_mut(TIMBRE_COUNT);
        for block in [timbre, chroma] {
            let norm = block
                .iter()
                .map(|value| f64::from(*value).powi(2))
                .sum::<f64>()
                .sqrt()
                .max(1.0);
            for value in block {
                *value = (f64::from(*value) / norm / std::f64::consts::SQRT_2) as f32;
            }
        }
    }
    Ok(smooth)
}

pub(super) fn gaussian_checkerboard_kernel(radius: usize) -> Vec<f64> {
    let mut kernel: Vec<_> = (-(radius as isize)..=radius as isize)
        .map(|i| i.signum() as f64 * (-0.5 * (i as f64 / (radius as f64 * 0.5)).powi(2)).exp())
        .collect();
    let total: f64 = kernel.iter().map(|value| value.abs()).sum();
    kernel.iter_mut().for_each(|value| *value /= total);
    kernel
}

fn smooth_values(values: &[f64], sigma: f64, cancel: &AtomicBool) -> Result<Vec<f64>, String> {
    correlation::smooth_values(values, &gaussian_weights(sigma), cancel)
}
