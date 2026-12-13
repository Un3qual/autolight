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
    let total = events.times().len() + ends.len();
    checkpoint(0, total, cancel, progress)?;
    let mut output = FilteredEvents::scored_points();
    let (mut region, mut end) = (0, 0.0_f32);
    for (i, &time) in events.times().iter().enumerate() {
        while region < ends.len() && regions.times()[region] <= time {
            checkpoint(i + region, total, cancel, progress)?;
            end = end.max(ends[region]);
            region += 1;
        }
        checkpoint(i + region, total, cancel, progress)?;
        if (time < end) == (mode == RegionFilterMode::Inside) {
            output.retain_point(events, i, strengths[i]);
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Region filtering cancelled.".into());
    }
    progress.report(1, 1);
    Ok(output)
}
