use super::{ChangeSettings, DetectedEvents, EventKind, dsp::checkpoint};
use crate::{job_progress::JobProgress, signal_curve::SignalCurve};
use std::{
    collections::BTreeMap,
    sync::{Arc, atomic::AtomicBool},
};

#[derive(Debug)]
pub(super) struct Statistics {
    end: f64,
    count: usize,
    sums: Vec<f64>,
    reference: Option<f32>,
}
#[derive(Debug)]
pub(super) struct PreparedChanges {
    pub window_seconds: f32,
    pub statistics: Arc<Statistics>,
    candidates: Vec<Candidate>,
}
#[derive(Clone, Copy, Debug)]
struct Candidate {
    index: usize,
    kind: EventKind,
    boundary: bool,
    contrast_rank: u64,
    score: f64,
}
fn statistics(
    curve: &SignalCurve,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<Statistics, String> {
    let step = curve.step_seconds();
    let end = curve.duration().min(curve.values().len() as f64 * step);
    let count = ((end / step).ceil() as usize).min(curve.values().len());
    let values = &curve.values()[..count];
    let mut sums = Vec::with_capacity(count + 1);
    let mut positive = Vec::new();
    sums.push(0.0);
    for (i, &value) in values.iter().enumerate() {
        checkpoint(i, count, cancel, progress)?;
        let width = (((i + 1) as f64 * step).min(end) - i as f64 * step).max(0.0);
        sums.push(sums[i] + f64::from(value) * width);
        if value > 1e-6 {
            positive.push(value);
        }
    }
    if positive.is_empty() {
        return Ok(Statistics {
            end,
            count,
            sums,
            reference: None,
        });
    }
    progress.indeterminate();
    let percentile_index = positive.len() * 9 / 10;
    let reference = *positive
        .select_nth_unstable_by(percentile_index, f32::total_cmp)
        .1;
    checkpoint(0, count, cancel, progress)?;
    Ok(Statistics {
        end,
        count,
        sums,
        reference: Some(reference),
    })
}

pub(super) fn prepare(
    curve: &SignalCurve,
    settings: ChangeSettings,
    previous: Option<Arc<Statistics>>,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<PreparedChanges, String> {
    let statistics = match previous {
        Some(statistics) => statistics,
        None => Arc::new(statistics(curve, cancel, progress)?),
    };
    let mut prepared = PreparedChanges {
        window_seconds: settings.window_seconds,
        statistics,
        candidates: Vec::new(),
    };
    let Some(reference) = prepared.statistics.reference else {
        return Ok(prepared);
    };
    let step = curve.step_seconds();
    let count = prepared.statistics.count;
    let end = prepared.statistics.end;
    let sums = &prepared.statistics.sums;
    let values = &curve.values()[..count];
    let entry = reference * 0.25;
    let exit = reference * 0.30;
    let window = f64::from(settings.window_seconds);
    let dwell = window.max(0.5);
    let mut lows = Vec::new();
    let mut start = None;
    let mut confirmed = false;
    let mut leaving = None;
    for (i, &value) in values.iter().enumerate() {
        checkpoint(i, count, cancel, progress)?;
        let right = ((i + 1) as f64 * step).min(end);
        if !confirmed {
            if value < entry {
                let left = *start.get_or_insert(i);
                if right - left as f64 * step + 1e-9 >= dwell {
                    confirmed = true;
                }
            } else {
                start = None;
            }
        } else if value >= exit {
            let left = *leaving.get_or_insert(i);
            if right - left as f64 * step + 1e-9 >= dwell {
                if let Some(begin) = start.take() {
                    lows.push((begin, Some(left)));
                }
                confirmed = false;
                leaving = None;
            }
        } else {
            leaving = None;
        }
    }
    if confirmed && let Some(left) = start {
        lows.push((left, None));
    }
    let integral = |time: f64| {
        let time = time.clamp(0.0, end);
        let i = ((time / step).floor() as usize).min(count);
        sums[i]
            + values
                .get(i)
                .map_or(0.0, |&v| f64::from(v) * (time - i as f64 * step))
    };
    let mut contrasts = vec![0.0; count];
    for (i, contrast) in contrasts.iter_mut().enumerate() {
        checkpoint(i, count, cancel, progress)?;
        let time = i as f64 * step;
        if time + 1e-9 >= window && time + window <= end + 1e-9 {
            *contrast = ((integral(time + window) - integral(time))
                - (integral(time) - integral(time - window)))
                / window;
        }
    }
    let mut candidates = Vec::new();
    for (j, &(left, right)) in lows.iter().enumerate() {
        checkpoint(j, count, cancel, progress)?;
        candidates.push(Candidate {
            index: left,
            kind: EventKind::LowEnergyStart,
            boundary: true,
            contrast_rank: 0,
            score: 0.0,
        });
        if let Some(right) = right {
            candidates.push(Candidate {
                index: right,
                kind: EventKind::LowEnergyEnd,
                boundary: true,
                contrast_rank: 0,
                score: 0.0,
            });
        }
    }
    let mut low_index = 0;
    let mut i = 0;
    while i < count {
        checkpoint(i, count, cancel, progress)?;
        let contrast = contrasts[i];
        let score = contrast.abs();
        let mut right = i + 1;
        while right < count && (contrasts[right].abs() - score).abs() <= 1e-10 {
            checkpoint(right, count, cancel, progress)?;
            right += 1;
        }
        let time = i as f64 * step;
        while lows
            .get(low_index)
            .is_some_and(|&(_, right)| right.is_some_and(|r| r as f64 * step + window < time))
        {
            low_index += 1;
        }
        let excluded = lows
            .get(low_index)
            .is_some_and(|&(left, _)| left as f64 * step - window <= time);
        let before = if i == 0 { 0.0 } else { contrasts[i - 1].abs() };
        let after = contrasts.get(right).copied().unwrap_or(0.0).abs();
        if !excluded && score > before + 1e-10 && score > after + 1e-10 {
            candidates.push(Candidate {
                index: i,
                kind: if contrast > 0.0 {
                    EventKind::EnergyRise
                } else {
                    EventKind::EnergyFall
                },
                boundary: false,
                contrast_rank: (score * 1e9).round() as u64,
                score,
            });
        }
        i = right;
    }
    progress.indeterminate();
    // Low-energy boundaries reserve spacing before contrast-ranked changes; earlier times break ties.
    candidates.sort_unstable_by(|a, b| {
        b.boundary
            .cmp(&a.boundary)
            .then(b.contrast_rank.cmp(&a.contrast_rank))
            .then(a.index.cmp(&b.index))
    });
    checkpoint(0, count, cancel, progress)?;
    prepared.candidates = candidates;
    Ok(prepared)
}

pub(super) fn detect(
    curve: &SignalCurve,
    settings: ChangeSettings,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<DetectedEvents, String> {
    let prepared = prepare(curve, settings, None, cancel, progress)?;
    select(curve, &prepared, settings, cancel, progress)
}
pub(super) fn select(
    curve: &SignalCurve,
    prepared: &PreparedChanges,
    settings: ChangeSettings,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<DetectedEvents, String> {
    let count = prepared.statistics.count;
    let step = curve.step_seconds();
    let candidates = &prepared.candidates;
    let threshold = 0.20 - f64::from(settings.sensitivity) / 600.0;
    progress.indeterminate();
    let distance = (f64::from(settings.spacing_seconds) / step).ceil() as usize;
    let mut accepted = BTreeMap::new();
    for (j, candidate) in candidates.iter().enumerate() {
        checkpoint(j, candidates.len(), cancel, progress)?;
        if !candidate.boundary && candidate.score < threshold {
            continue;
        }
        let i = candidate.index;
        if accepted
            .range(i.saturating_sub(distance.saturating_sub(1))..i.saturating_add(distance))
            .next()
            .is_none()
        {
            accepted.insert(i, candidate.kind);
        }
    }
    let mut output = DetectedEvents::default();
    for (j, (i, kind)) in accepted.into_iter().enumerate() {
        checkpoint(j, count, cancel, progress)?;
        output.push_point(i as f64 * step, curve.duration(), kind);
    }
    Ok(output)
}
