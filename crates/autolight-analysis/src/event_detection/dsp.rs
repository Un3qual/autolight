use super::{
    AdaptivePeakSettings, CrossingSettings, DetectedEvents, DetectorSettings, Direction, EventKind,
    PeakSettings,
};
use crate::{job_progress::JobProgress, signal_curve::SignalCurve};
use std::{
    collections::{BTreeSet, VecDeque},
    sync::atomic::{AtomicBool, Ordering},
};

// Exercise cancellation after work starts without racing the OS scheduler.
#[cfg(test)]
thread_local! {
    pub(crate) static CANCEL_AFTER_PROGRESS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn checkpoint(
    index: usize,
    total: usize,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<(), String> {
    if index.is_multiple_of(1024) {
        if cancel.load(Ordering::Relaxed) {
            return Err("Event detection cancelled.".into());
        }
        progress.report(index as u64, total.max(1) as u64);
        #[cfg(test)]
        if index > 0 && CANCEL_AFTER_PROGRESS.replace(false) {
            cancel.store(true, Ordering::Relaxed);
        }
    }
    Ok(())
}
pub fn detect(
    curve: &SignalCurve,
    settings: DetectorSettings,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<DetectedEvents, String> {
    settings.validate()?;
    checkpoint(0, curve.values().len(), cancel, progress)?;
    let output = match settings {
        DetectorSettings::BeatFilter(_) => return Err("Beat Filter requires scored events".into()),
        DetectorSettings::RegionFilter(_) => {
            return Err("Region Filter requires events and regions".into());
        }
        DetectorSettings::Regions(v) => super::regions::detect(curve, v, cancel, progress)?,
        DetectorSettings::AdaptivePeaks(v) => adaptive_peaks(curve, v, cancel, progress)?,
        DetectorSettings::Changes(v) => super::changes::detect(curve, v, cancel, progress)?,
        DetectorSettings::Peaks(v) => peaks(curve, v, cancel, progress)?,
        DetectorSettings::Crossings(v) => crossings(curve, v, cancel, progress)?,
    };
    if cancel.load(Ordering::Relaxed) {
        return Err("Event detection cancelled.".into());
    }
    progress.report(1, 1);
    Ok(output)
}

fn suppress(
    curve: &SignalCurve,
    mut candidates: Vec<usize>,
    spacing_ms: f32,
    kind: EventKind,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<DetectedEvents, String> {
    progress.indeterminate();
    candidates.sort_unstable_by(|a, b| {
        curve.values()[*b]
            .total_cmp(&curve.values()[*a])
            .then(a.cmp(b))
    });
    let distance = (f64::from(spacing_ms) / 1000.0 / curve.step_seconds()).ceil() as usize;
    let mut accepted = BTreeSet::new();
    for (j, i) in candidates.iter().copied().enumerate() {
        checkpoint(j, candidates.len(), cancel, progress)?;
        if accepted
            .range(i.saturating_sub(distance.saturating_sub(1))..i.saturating_add(distance))
            .next()
            .is_none()
        {
            accepted.insert(i);
        }
    }
    let mut result = DetectedEvents::scored_points();
    for (j, i) in accepted.into_iter().enumerate() {
        checkpoint(j, candidates.len(), cancel, progress)?;
        result.push_scored_point(
            i as f64 * curve.step_seconds(),
            curve.duration(),
            kind,
            curve.values()[i],
        );
    }
    Ok(result)
}

pub(super) fn prepare_adaptive(
    curve: &SignalCurve,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<Vec<(usize, f32)>, String> {
    let values = curve.values();
    let average = (0.1 / curve.step_seconds()).round().max(1.0) as usize;
    let radius = (0.015 / curve.step_seconds()).round().max(1.0) as usize;
    let mut sums = Vec::with_capacity(values.len() + 1);
    sums.push(0.0_f64);
    let mut sum = 0.0_f64;
    for (i, &value) in values.iter().enumerate() {
        checkpoint(i, values.len(), cancel, progress)?;
        sum += f64::from(value);
        sums.push(sum);
    }
    // A moving maximum preserves the picker math without repeatedly scanning wide windows.
    let mut maxima = VecDeque::new();
    let mut next = 0;
    let mut candidates = Vec::new();
    for (i, &value) in values.iter().enumerate() {
        checkpoint(i, values.len(), cancel, progress)?;
        let left = i.saturating_sub(average);
        let right = i
            .saturating_add(average)
            .saturating_add(1)
            .min(values.len());
        let mean = ((sums[right] - sums[left]) / (2.0 * average as f64 + 1.0)) as f32;
        while next < i.saturating_add(radius).saturating_add(1).min(values.len()) {
            checkpoint(next, values.len(), cancel, progress)?;
            while maxima.back().is_some_and(|&j| values[j] <= values[next]) {
                maxima.pop_back();
            }
            maxima.push_back(next);
            next += 1;
        }
        while maxima
            .front()
            .is_some_and(|&j| j < i.saturating_sub(radius))
        {
            maxima.pop_front();
        }
        if maxima.front().is_some_and(|&j| values[j] <= value)
            && (i == 0 || values[i - 1] < value)
            && i as f64 * curve.step_seconds() < curve.duration()
        {
            candidates.push((i, mean));
        }
    }
    Ok(candidates)
}

fn adaptive_peaks(
    curve: &SignalCurve,
    settings: AdaptivePeakSettings,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<DetectedEvents, String> {
    let prepared = prepare_adaptive(curve, cancel, progress)?;
    select_adaptive(curve, &prepared, settings, cancel, progress)
}
pub(super) fn select_adaptive(
    curve: &SignalCurve,
    prepared: &[(usize, f32)],
    settings: AdaptivePeakSettings,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<DetectedEvents, String> {
    let delta = 0.25 * (1.0 - settings.sensitivity / 100.0).powi(2) + 0.001;
    let mut candidates = Vec::new();
    for (j, &(i, mean)) in prepared.iter().enumerate() {
        checkpoint(j, prepared.len(), cancel, progress)?;
        // Keep the original f32 addition/comparison; subtracting a cached margin changes ties.
        if curve.values()[i] > mean + delta {
            candidates.push(i);
        }
    }
    suppress(
        curve,
        candidates,
        settings.spacing_ms,
        EventKind::AdaptivePeak,
        cancel,
        progress,
    )
}

struct MinTree {
    size: usize,
    values: Vec<f32>,
}
impl MinTree {
    fn new(values: &[f32], cancel: &AtomicBool, progress: &JobProgress) -> Result<Self, String> {
        let size = values.len().next_power_of_two();
        let mut tree = vec![f32::INFINITY; size * 2];
        for (i, &v) in values.iter().enumerate() {
            checkpoint(i, values.len(), cancel, progress)?;
            tree[size + i] = v;
        }
        for i in (1..size).rev() {
            checkpoint(size - i, size, cancel, progress)?;
            tree[i] = tree[i * 2].min(tree[i * 2 + 1]);
        }
        Ok(Self { size, values: tree })
    }
    fn minimum(&self, start: usize, end: usize) -> f32 {
        let (mut left, mut right) = (start + self.size, end + self.size + 1);
        let mut value = f32::INFINITY;
        while left < right {
            if left % 2 == 1 {
                value = value.min(self.values[left]);
                left += 1;
            }
            if right % 2 == 1 {
                right -= 1;
                value = value.min(self.values[right]);
            }
            left /= 2;
            right /= 2;
        }
        value
    }
}

pub(super) fn prepare_peaks(
    curve: &SignalCurve,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<Vec<(usize, f32)>, String> {
    let values = curve.values();
    let mut peaks = Vec::new();
    let mut start = 0;
    while start < values.len() {
        checkpoint(start, values.len(), cancel, progress)?;
        let mut end = start;
        while end + 1 < values.len() && values[end + 1] == values[start] {
            end += 1;
            checkpoint(end, values.len(), cancel, progress)?;
        }
        if start > 0
            && end + 1 < values.len()
            && values[start - 1] < values[start]
            && values[end + 1] < values[start]
        {
            peaks.push(start + (end - start) / 2);
        }
        start = end + 1;
    }
    if peaks.is_empty() {
        return Ok(Vec::new());
    }
    let minima = MinTree::new(values, cancel, progress)?;
    // Basin bounds are sample indices at the nearest strictly higher peak, or the source edge.
    // Stack entries are positions in `peaks`; equal peaks do not bound one another.
    let mut left_basin_bound = vec![0; peaks.len()];
    let mut right_basin_bound = vec![values.len() - 1; peaks.len()];
    let mut higher_peak_stack: Vec<usize> = Vec::new();
    for (j, &i) in peaks.iter().enumerate() {
        checkpoint(j, peaks.len(), cancel, progress)?;
        while higher_peak_stack
            .last()
            .is_some_and(|&k| values[peaks[k]] <= values[i])
        {
            higher_peak_stack.pop();
        }
        if let Some(&k) = higher_peak_stack.last() {
            left_basin_bound[j] = peaks[k];
        }
        higher_peak_stack.push(j);
    }
    higher_peak_stack.clear();
    for (j, &i) in peaks.iter().enumerate().rev() {
        checkpoint(j, peaks.len(), cancel, progress)?;
        while higher_peak_stack
            .last()
            .is_some_and(|&k| values[peaks[k]] <= values[i])
        {
            higher_peak_stack.pop();
        }
        if let Some(&k) = higher_peak_stack.last() {
            right_basin_bound[j] = peaks[k];
        }
        higher_peak_stack.push(j);
    }
    let mut candidates = Vec::new();
    for (j, &i) in peaks.iter().enumerate() {
        checkpoint(j, peaks.len(), cancel, progress)?;
        let prominence = values[i]
            - minima
                .minimum(left_basin_bound[j], i)
                .max(minima.minimum(i, right_basin_bound[j]));
        if i as f64 * curve.step_seconds() < curve.duration() {
            candidates.push((i, prominence));
        }
    }
    Ok(candidates)
}

fn peaks(
    curve: &SignalCurve,
    settings: PeakSettings,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<DetectedEvents, String> {
    let prepared = prepare_peaks(curve, cancel, progress)?;
    select_peaks(curve, &prepared, settings, cancel, progress)
}
pub(super) fn select_peaks(
    curve: &SignalCurve,
    prepared: &[(usize, f32)],
    settings: PeakSettings,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<DetectedEvents, String> {
    let mut candidates = Vec::new();
    for (j, &(i, prominence)) in prepared.iter().enumerate() {
        checkpoint(j, prepared.len(), cancel, progress)?;
        if curve.values()[i] >= settings.minimum_height / 100.0
            && prominence >= settings.prominence / 100.0
        {
            candidates.push(i);
        }
    }
    suppress(
        curve,
        candidates,
        settings.spacing_ms,
        EventKind::Peak,
        cancel,
        progress,
    )
}

fn crossings(
    curve: &SignalCurve,
    settings: CrossingSettings,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<DetectedEvents, String> {
    let threshold = settings.threshold / 100.0;
    let rearm = settings.rearm / 100.0;
    let mut rising = true;
    let mut falling = true;
    let mut previous: Option<(usize, f32)> = None;
    let mut plateau = None;
    let mut last_time = None;
    let mut result = DetectedEvents::scored_points();
    for (i, &value) in curve.values().iter().enumerate() {
        checkpoint(i, curve.values().len(), cancel, progress)?;
        if value <= threshold - rearm {
            rising = true;
        }
        if value >= threshold + rearm {
            falling = true;
        }
        if value == threshold {
            if previous.is_some() && plateau.is_none() {
                plateau = Some(i);
            }
            continue;
        }
        if let Some((j, before)) = previous
            && (before < threshold) != (value < threshold)
        {
            let up = value > threshold;
            let armed = if up {
                std::mem::replace(&mut rising, false)
            } else {
                std::mem::replace(&mut falling, false)
            };
            let enabled = settings.direction == Direction::Both
                || (up && settings.direction == Direction::Rising)
                || (!up && settings.direction == Direction::Falling);
            let frame = plateau.map_or_else(
                || {
                    j as f64
                        + f64::from(threshold - before) / f64::from(value - before) * (i - j) as f64
                },
                |p| p as f64,
            );
            let time = frame * curve.step_seconds();
            if armed
                && enabled
                && last_time
                    .is_none_or(|last| time - last >= f64::from(settings.spacing_ms) / 1000.0)
                && time < curve.duration()
            {
                // Curve height is exactly the threshold for either crossing direction.
                if result.push_scored_point(
                    time,
                    curve.duration(),
                    if up {
                        EventKind::RisingCrossing
                    } else {
                        EventKind::FallingCrossing
                    },
                    threshold,
                ) {
                    last_time = Some(time);
                }
            }
        }
        previous = Some((i, value));
        plateau = None;
    }
    Ok(result)
}
