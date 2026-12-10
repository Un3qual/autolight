use super::{CueColor, CueEditor, CueProvenance, editor::valid_name};
use std::{borrow::Cow, collections::HashSet, sync::Arc};

impl CueEditor {
    pub(crate) fn contains_event(&self, key: EventKey<'_>) -> bool {
        self.accepted_event_keys().contains(&key)
    }
    pub(crate) fn accepted_event_keys(&self) -> &HashSet<EventKey<'static>> {
        self.accepted_events
            .get_or_init(|| self.event_keys().map(owned_event_key).collect())
    }
    fn event_keys(&self) -> impl Iterator<Item = EventKey<'_>> {
        #[cfg(any(test, feature = "test-support"))]
        self.acceptance_scans
            .set(self.acceptance_scans.get() + self.cues.len());
        self.cues
            .iter()
            .filter_map(|cue| cue.provenance.as_ref().map(event_key))
    }
    pub fn accept_points(
        &mut self,
        points: &[(f64, CueProvenance)],
        name: &str,
        color: CueColor,
    ) -> Result<usize, &'static str> {
        self.accept_detected(
            points
                .iter()
                .map(|(time, origin)| (*time, *time, origin, origin.detected_end_seconds)),
            name,
            color,
        )
    }
    pub fn accept_ranges(
        &mut self,
        ranges: &[(f64, f64, CueProvenance)],
        name: &str,
        color: CueColor,
    ) -> Result<usize, &'static str> {
        if ranges.iter().any(|(start, end, _)| {
            end <= start
                || (end * f64::from(self.rate)).round() <= (start * f64::from(self.rate)).round()
        }) {
            return Err("Ranges must have a positive duration.");
        }
        self.accept_detected(
            ranges
                .iter()
                .map(|(start, end, origin)| (*start, *end, origin, Some(*end))),
            name,
            color,
        )
    }
    fn accept_detected<'a>(
        &mut self,
        events: impl Iterator<Item = (f64, f64, &'a CueProvenance, Option<f64>)> + Clone,
        name: &str,
        color: CueColor,
    ) -> Result<usize, &'static str> {
        let name = if name.trim().is_empty() {
            None
        } else {
            Some(valid_name(name)?)
        };
        if name.is_none() {
            for (_, _, origin, _) in events.clone() {
                valid_name(&origin.event)?;
            }
        }
        if self.frames == 0 || self.rate == 0 {
            return Err("Import audio first.");
        }
        if events.clone().any(|(start, end, origin, _)| {
            !start.is_finite()
                || !end.is_finite()
                || start < 0.0
                || end < start
                || end > self.seconds(self.frames)
                || !origin.detected_seconds.is_finite()
        }) {
            return Err("Detected events must be inside the audio.");
        }
        let pending: Vec<_> = {
            // Appending invalidates the index. Borrow cold keys instead of cloning
            // all their strings into a cache that the first insertion would discard.
            let uncached;
            let accepted = if let Some(accepted) = self.accepted_events.get() {
                accepted
            } else {
                uncached = self.event_keys().collect::<HashSet<_>>();
                &uncached
            };
            let mut seen = HashSet::new();
            events
                .filter(|(_, _, origin, end)| {
                    let key = event_key_with_end(origin, *end);
                    !accepted.contains(&key) && seen.insert(key)
                })
                .map(|(start, end, origin, detected_end)| {
                    let mut origin = origin.clone();
                    origin.detected_end_seconds = detected_end;
                    (
                        (start * f64::from(self.rate)).round() as u64,
                        (end * f64::from(self.rate)).round() as u64,
                        origin,
                    )
                })
                .collect()
        };
        if pending.is_empty() {
            return Ok(0);
        }
        self.cancel();
        let count = pending.len();
        for (start, end, origin) in pending {
            let mut cue = self.new_cue(start, end);
            cue.name = name.unwrap_or(origin.event.trim()).into();
            cue.color = color;
            cue.provenance = Some(origin);
            self.selection = Some(cue.id);
            Arc::make_mut(&mut self.cues).push(cue);
        }
        self.document_changed();
        Ok(count)
    }
}

// Detector runs/settings and later authored cue timing are deliberately excluded from identity.
// Detected boundaries and audio source generations still distinguish suggestions.
#[derive(PartialEq, Eq, Hash)]
pub(crate) struct EventKey<'a> {
    pub(crate) layer: Cow<'a, str>,
    pub(crate) processor: Cow<'a, str>,
    pub(crate) source: Cow<'a, str>,
    pub(crate) event: Cow<'a, str>,
    pub(crate) detected_seconds_bits: u64,
    pub(crate) detected_end_seconds_bits: Option<u64>,
    pub(crate) audio_input: Option<crate::document::provenance::audio::SourceKey>,
}
impl EventKey<'_> {
    pub(crate) fn same_series(&self, other: &EventKey<'_>) -> bool {
        self.layer == other.layer
            && self.processor == other.processor
            && self.source == other.source
            && self.audio_input == other.audio_input
    }
}
pub(super) fn owned_event_key(key: EventKey<'_>) -> EventKey<'static> {
    EventKey {
        layer: Cow::Owned(key.layer.into_owned()),
        processor: Cow::Owned(key.processor.into_owned()),
        source: Cow::Owned(key.source.into_owned()),
        event: Cow::Owned(key.event.into_owned()),
        detected_seconds_bits: key.detected_seconds_bits,
        detected_end_seconds_bits: key.detected_end_seconds_bits,
        audio_input: key.audio_input,
    }
}
pub(super) fn event_key(origin: &CueProvenance) -> EventKey<'_> {
    event_key_with_end(origin, origin.detected_end_seconds)
}
pub(super) fn event_key_with_end(
    origin: &CueProvenance,
    detected_end: Option<f64>,
) -> EventKey<'_> {
    EventKey {
        layer: origin.layer.as_deref().unwrap_or_default().into(),
        processor: origin.processor.as_ref().into(),
        source: origin.source.as_ref().into(),
        event: origin.event.as_str().into(),
        detected_seconds_bits: if origin.detected_seconds == 0.0 {
            0
        } else {
            origin.detected_seconds.to_bits()
        },
        detected_end_seconds_bits: detected_end.map(f64::to_bits),
        audio_input: origin.audio_input.as_ref().map(|p| p.key),
    }
}
