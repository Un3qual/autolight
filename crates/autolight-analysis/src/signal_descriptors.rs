//! Derived activity and relative spectral measurements.
use crate::signal_curve::SignalCurve;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DensityConfig {
    pub window_seconds: f32,
    /// Events per second at the top of the normalized display curve.
    pub ceiling: f32,
}
impl Default for DensityConfig {
    fn default() -> Self {
        Self {
            window_seconds: 2.0,
            ceiling: 8.0,
        }
    }
}
impl DensityConfig {
    pub const WINDOW_SECONDS: std::ops::RangeInclusive<f32> = 0.1..=30.0;
    pub const CEILING: std::ops::RangeInclusive<f32> = 0.25..=64.0;
    pub fn validate(self) -> Result<Self, String> {
        if !Self::WINDOW_SECONDS.contains(&self.window_seconds)
            || !Self::CEILING.contains(&self.ceiling)
        {
            return Err(
                "Use a density window of 0.1–30 s and a ceiling of 0.25–64 events/s".into(),
            );
        }
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BalanceBand {
    Bass,
    Mid,
    Treble,
}
impl BalanceBand {
    pub const ALL: [Self; 3] = [Self::Bass, Self::Mid, Self::Treble];
    pub fn name(self) -> &'static str {
        match self {
            Self::Bass => "Bass · <250 Hz",
            Self::Mid => "Mid · 250–2000 Hz",
            Self::Treble => "Treble · >2000 Hz",
        }
    }
    pub(crate) fn index(self) -> usize {
        match self {
            Self::Bass => 0,
            Self::Mid => 1,
            Self::Treble => 2,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BalanceConfig {
    pub band: BalanceBand,
    pub smoothing_seconds: f32,
}
impl Default for BalanceConfig {
    fn default() -> Self {
        Self {
            band: BalanceBand::Bass,
            smoothing_seconds: 1.0,
        }
    }
}
impl BalanceConfig {
    pub const SMOOTHING_SECONDS: std::ops::RangeInclusive<f32> = 0.05..=10.0;
    pub fn validate(self) -> Result<Self, String> {
        if !Self::SMOOTHING_SECONDS.contains(&self.smoothing_seconds) {
            return Err("Use balance smoothing of 0.05–10 s".into());
        }
        Ok(self)
    }
}

/// Count the actual parent events in a centered, half-open window. Divide by the
/// observed duration at track edges, then scale to an explicit events/s ceiling.
/// Two moving indices make the work linear in events plus output samples.
pub fn density(
    events: &[f32],
    duration: f64,
    config: DensityConfig,
    cancel: &AtomicBool,
) -> Result<SignalCurve, String> {
    let config = config.validate()?;
    check_cancel(cancel)?;
    if !duration.is_finite()
        || !(0.0..=3600.0).contains(&duration)
        || events
            .iter()
            .any(|t| !t.is_finite() || *t < 0.0 || f64::from(*t) >= duration)
        || !events.is_sorted()
    {
        return Err("Density requires ordered events within audio up to 60 minutes long".into());
    }
    let step = 0.05;
    let count = (duration / step).ceil() as usize;
    let mut values = Vec::with_capacity(count);
    let (mut left, mut right) = (0, 0);
    for i in 0..count {
        if i % 256 == 0 {
            check_cancel(cancel)?;
        }
        let center = i as f64 * step;
        let start = (center - f64::from(config.window_seconds) / 2.0).max(0.0);
        let end = (center + f64::from(config.window_seconds) / 2.0).min(duration);
        while left < events.len() && f64::from(events[left]) < start {
            left += 1;
        }
        right = right.max(left);
        while right < events.len() && f64::from(events[right]) < end {
            right += 1;
        }
        values.push(
            ((right - left) as f64 / (end - start) / f64::from(config.ceiling)).clamp(0.0, 1.0)
                as f32,
        );
    }
    check_cancel(cancel)?;
    SignalCurve::new(values, step, duration)
}
pub(crate) fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Signal analysis cancelled".into())
    } else {
        Ok(())
    }
}
#[cfg(test)]
#[path = "tests/signal_descriptors.rs"]
mod tests;
