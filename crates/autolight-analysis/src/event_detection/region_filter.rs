use super::{DetectedEvents, FilteredEvents, RegionFilterMode, dsp::checkpoint};
use crate::job_progress::JobProgress;
use std::sync::atomic::{AtomicBool, Ordering};

/// Retains scored points inside/outside the union of [start, end) regions.
/// Time ordering and aligned columns are guaranteed by `DetectedEvents`.
/// A single forward scan handles overlaps, nested spans and equal point times.
///
/// # Errors
/// Rejects inputs without scored-point/region capabilities and cancellation.
pub fn filter(
    events: &DetectedEvents,
    regions: &DetectedEvents,
    mode: RegionFilterMode,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<FilteredEvents, String> {
    let strengths = events
        .strengths()
        .ok_or("This parent does not supply scored points")?;
    let ends = regions.ends().ok_or("Choose a Regions input")?;
    let total = events.times().len().saturating_add(ends.len()).max(1);
    checkpoint(0, total, cancel, progress)?;
    let (mut times, mut kinds, mut scores, mut parent_indices) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut region, mut end) = (0, 0.0_f32);
    for (i, &time) in events.times().iter().enumerate() {
        while region < ends.len() && regions.times()[region] <= time {
            checkpoint(i.saturating_add(region), total, cancel, progress)?;
            end = end.max(ends[region]);
            region += 1;
        }
        checkpoint(i.saturating_add(region), total, cancel, progress)?;
        if (time < end) == (mode == RegionFilterMode::Inside) {
            times.push(time);
            kinds.push(events.kinds()[i]);
            scores.push(strengths[i]);
            parent_indices.push(i);
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Region filtering cancelled.".into());
    }
    progress.report(1, 1);
    Ok(FilteredEvents {
        events: DetectedEvents::from_columns(times, kinds, None, Some(scores))?,
        parent_indices,
    })
}
