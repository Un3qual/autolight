use super::{DetectedEvents, EventKind, RegionMode, RegionSettings, dsp::checkpoint};
use crate::{job_progress::JobProgress, signal_curve::SignalCurve};
use std::sync::atomic::AtomicBool;

pub(super) fn prepare(
    curve: &SignalCurve,
    settings: RegionSettings,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<Vec<(f64, f64)>, String> {
    let n = curve.values().len();
    let total = n.saturating_mul(4);
    let available_end = curve.duration().min(n as f64 * curve.step_seconds());
    let entry = settings.entry / 100.0;
    let exit = settings.exit / 100.0;
    let mut active = None;
    let mut raw = Vec::new();
    for (i, &value) in curve.values().iter().enumerate() {
        checkpoint(n.saturating_add(i), total, cancel, progress)?;
        let time = i as f64 * curve.step_seconds();
        if time >= available_end {
            break;
        }
        let (enter, leave) = match settings.mode {
            RegionMode::Above => (value >= entry, value < exit),
            RegionMode::Below => (value <= entry, value > exit),
        };
        if let Some(start) = active {
            if leave {
                raw.push((start, time));
                active = None;
            }
        } else if enter {
            active = Some(time);
        }
    }
    if let Some(start) = active {
        raw.push((start, available_end));
    }
    Ok(raw)
}

pub(super) fn detect(
    curve: &SignalCurve,
    settings: RegionSettings,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<DetectedEvents, String> {
    let raw = prepare(curve, settings, cancel, progress)?;
    select(curve, &raw, settings, cancel, progress)
}
pub(super) fn select(
    curve: &SignalCurve,
    raw: &[(f64, f64)],
    settings: RegionSettings,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<DetectedEvents, String> {
    let n = curve.values().len();
    let total = n.saturating_mul(4);
    let available_end = curve.duration().min(n as f64 * curve.step_seconds());
    let gap = f64::from(settings.join_gap_seconds);
    let tolerance = |seconds: f64| (2.0 * f64::from(f32::EPSILON) * seconds.max(1.0)).max(1e-9);
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (i, (start, end)) in raw.iter().copied().enumerate() {
        checkpoint(
            n.saturating_mul(2).saturating_add(i),
            total,
            cancel,
            progress,
        )?;
        if let Some(last) = merged.last_mut()
            && gap > 0.0
            && start > last.1
            && start - last.1 <= gap + tolerance(gap)
        {
            last.1 = end;
        } else if end > start {
            merged.push((start, end));
        }
    }
    let minimum = f64::from(settings.minimum_duration_seconds);
    let kind = match settings.mode {
        RegionMode::Above => EventKind::AboveThresholdRegion,
        RegionMode::Below => EventKind::BelowThresholdRegion,
    };
    let mut output = DetectedEvents::regions();
    for (i, (start, end)) in merged.into_iter().enumerate() {
        checkpoint(
            n.saturating_mul(3).saturating_add(i),
            total,
            cancel,
            progress,
        )?;
        if end - start + tolerance(minimum) < minimum {
            continue;
        }
        let start = start as f32;
        let mut end = end as f32;
        // Rounding the final edge upward must not extend past the parent's available audio.
        if f64::from(end) > available_end {
            end = end.next_down();
        }
        output.push_region(start, end, kind);
    }
    Ok(output)
}
