use super::{BeatFilterSettings, BeatGroup, DetectedEvents, EventKind, dsp::checkpoint};
use crate::{beat_grid::BeatGrid, job_progress::JobProgress};
use std::sync::atomic::{AtomicBool, Ordering};

pub use super::FilteredEvents;

pub fn filter(
    events: &DetectedEvents,
    duration: f64,
    grid: BeatGrid,
    settings: BeatFilterSettings,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<FilteredEvents, String> {
    settings.validate()?;
    BeatGrid::new(grid.bpm, grid.first_beat, duration)?;
    let strengths = events
        .strengths
        .as_deref()
        .ok_or("This parent does not supply event strengths")?;
    let n = events.times.len();
    let total = n.saturating_mul(2).max(1);
    checkpoint(0, total, cancel, progress)?;
    // Intrinsic alignment, ordering and values are owned by DetectedEvents.
    // This boundary adds track-domain and eligible-parent checks.
    for (i, &time) in events.times.iter().enumerate() {
        checkpoint(i, total, cancel, progress)?;
        if f64::from(time) >= duration
            || !matches!(
                events.kinds[i],
                EventKind::AdaptivePeak
                    | EventKind::Peak
                    | EventKind::RisingCrossing
                    | EventKind::FallingCrossing
            )
        {
            return Err("Invalid scored point event".into());
        }
    }
    let beats = match settings.group {
        BeatGroup::HalfBeat => 0.5,
        BeatGroup::Beat => 1.0,
        BeatGroup::Bar => BeatGrid::BEATS_PER_BAR as f64,
    };
    let width = 60.0 / grid.bpm * beats;
    let minimum = settings.minimum_strength_percent / 100.0;
    let mut output = DetectedEvents::scored_points();
    let mut parent_indices = Vec::new();
    let mut append = |index: usize| {
        if output.push_scored_point(
            f64::from(events.times[index]),
            duration,
            events.kinds[index],
            strengths[index],
        ) {
            parent_indices.push(index);
        }
    };
    let mut winner: Option<(f64, usize)> = None;
    for (i, (&time, &strength)) in events.times.iter().zip(strengths).enumerate() {
        checkpoint(n.saturating_add(i), total, cancel, progress)?;
        if strength < minimum {
            continue;
        }
        let group = ((f64::from(time) - grid.first_beat) / width).floor();
        match winner {
            Some((previous, index)) if previous == group => {
                if strength > strengths[index] {
                    winner = Some((group, i));
                }
            }
            Some((_, index)) => {
                append(index);
                winner = Some((group, i));
            }
            None => winner = Some((group, i)),
        }
    }
    if let Some((_, index)) = winner {
        append(index);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Event filtering cancelled.".into());
    }
    progress.report(1, 1);
    Ok(FilteredEvents {
        events: output,
        parent_indices,
    })
}
