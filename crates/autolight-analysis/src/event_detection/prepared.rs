//! Complete preparation for one immutable curve and one detector's extraction inputs.
use super::{DetectedEvents, DetectorSettings, RegionMode, changes, dsp, regions};
use crate::{job_progress::JobProgress, signal_curve::SignalCurve};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Debug)]
enum Data {
    Peaks(Vec<(usize, f32)>),
    Adaptive(Vec<(usize, f32)>),
    Changes(changes::PreparedChanges),
    Regions {
        mode: RegionMode,
        entry: f32,
        exit: f32,
        spans: Vec<(f64, f64)>,
    },
}
/// Curve-bound scored candidates or raw spans. Selection controls do not rebuild extraction.
/// The caller retains only its current preparation; no outputs or settings map is cached here.
#[derive(Debug)]
pub struct Prepared {
    curve: Arc<SignalCurve>,
    data: Data,
}
impl Prepared {
    /// Whether both the curve allocation and detector extraction inputs match.
    pub fn matches(&self, curve: &Arc<SignalCurve>, settings: DetectorSettings) -> bool {
        Arc::ptr_eq(&self.curve, curve)
            && settings.validate().is_ok()
            && self.settings_match(settings)
    }
    fn settings_match(&self, settings: DetectorSettings) -> bool {
        match (&self.data, settings) {
            (Data::Peaks(_), DetectorSettings::Peaks(_))
            | (Data::Adaptive(_), DetectorSettings::AdaptivePeaks(_)) => true,
            (Data::Changes(prepared), DetectorSettings::Changes(s)) => {
                prepared.window_seconds == s.window_seconds
            }
            (
                Data::Regions {
                    mode, entry, exit, ..
                },
                DetectorSettings::Regions(s),
            ) => *mode == s.mode && *entry == s.entry && *exit == s.exit,
            _ => false,
        }
    }
    /// Reuses complete preparation or builds its changed extraction inputs.
    /// Changes can reuse curve statistics while rebuilding a different contrast window.
    ///
    /// # Errors
    /// Rejects invalid/unsupported detector settings and cancellation. Partial work is never returned.
    pub fn new(
        curve: Arc<SignalCurve>,
        settings: DetectorSettings,
        previous: Option<&Arc<Self>>,
        cancel: &AtomicBool,
        progress: &JobProgress,
    ) -> Result<Arc<Self>, String> {
        settings.validate()?;
        dsp::checkpoint(0, curve.values().len(), cancel, progress)?;
        if let Some(previous) = previous
            && Arc::ptr_eq(&previous.curve, &curve)
            && previous.settings_match(settings)
        {
            return Ok(previous.clone());
        }
        let data = match settings {
            DetectorSettings::Peaks(_) => {
                Data::Peaks(dsp::prepare_peaks(&curve, cancel, progress)?)
            }
            DetectorSettings::AdaptivePeaks(_) => {
                Data::Adaptive(dsp::prepare_adaptive(&curve, cancel, progress)?)
            }
            DetectorSettings::Changes(s) => {
                let statistics = previous
                    .filter(|p| Arc::ptr_eq(&p.curve, &curve))
                    .and_then(|p| match &p.data {
                        Data::Changes(c) => Some(c.statistics.clone()),
                        _ => None,
                    });
                Data::Changes(changes::prepare(&curve, s, statistics, cancel, progress)?)
            }
            DetectorSettings::Regions(s) => Data::Regions {
                mode: s.mode,
                entry: s.entry,
                exit: s.exit,
                spans: regions::prepare(&curve, s, cancel, progress)?,
            },
            _ => return Err("This detector has no reusable curve preparation".into()),
        };
        if cancel.load(Ordering::Relaxed) {
            return Err("Event detection cancelled.".into());
        }
        Ok(Arc::new(Self { curve, data }))
    }
    /// Selects events using thresholds, spacing, duration and gap settings.
    ///
    /// # Errors
    /// Rejects settings whose extraction inputs do not match this preparation, and cancellation.
    pub fn detect(
        &self,
        settings: DetectorSettings,
        cancel: &AtomicBool,
        progress: &JobProgress,
    ) -> Result<DetectedEvents, String> {
        settings.validate()?;
        dsp::checkpoint(0, self.curve.values().len(), cancel, progress)?;
        let result = match (&self.data, settings) {
            (Data::Peaks(p), DetectorSettings::Peaks(s)) => {
                dsp::select_peaks(&self.curve, p, s, cancel, progress)?
            }
            (Data::Adaptive(p), DetectorSettings::AdaptivePeaks(s)) => {
                dsp::select_adaptive(&self.curve, p, s, cancel, progress)?
            }
            (Data::Changes(p), DetectorSettings::Changes(s)) if self.settings_match(settings) => {
                changes::select(&self.curve, p, s, cancel, progress)?
            }
            (Data::Regions { spans, .. }, DetectorSettings::Regions(s))
                if self.settings_match(settings) =>
            {
                regions::select(&self.curve, spans, s, cancel, progress)?
            }
            _ => return Err("Preparation does not match detector settings".into()),
        };
        if cancel.load(Ordering::Relaxed) {
            return Err("Event detection cancelled.".into());
        }
        progress.report(1, 1);
        Ok(result)
    }
}

#[cfg(test)]
#[path = "../tests/event_preparation.rs"]
mod tests;
