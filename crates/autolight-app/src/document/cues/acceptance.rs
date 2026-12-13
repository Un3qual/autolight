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
        self.accept_borrowed(points.iter().map(|(time, o)| (*time, None, o)), name, color)
    }
    pub fn accept_ranges(
        &mut self,
        ranges: &[(f64, f64, CueProvenance)],
        name: &str,
        color: CueColor,
    ) -> Result<usize, &'static str> {
        self.accept_borrowed(
            ranges.iter().map(|(start, end, o)| (*start, Some(*end), o)),
            name,
            color,
        )
    }
    fn accept_borrowed<'a>(
        &mut self,
        events: impl Iterator<Item = (f64, Option<f64>, &'a CueProvenance)> + Clone,
        name: &str,
        color: CueColor,
    ) -> Result<usize, &'static str> {
        let name = cue_label(name)?;
        let keep = self.pending_mask(events.clone(), name)?;
        let pending =
            events
                .zip(keep)
                .filter(|(_, keep)| *keep)
                .map(|((start, end, origin), _)| {
                    let mut origin = origin.clone();
                    origin.detected_end_seconds = end.or(origin.detected_end_seconds);
                    (start, end, origin)
                });
        Ok(self.append_accepted(pending, name, color))
    }

    pub(super) fn accept_prepared(
        &mut self,
        candidates: Vec<CueProvenance>,
        name: &str,
        color: CueColor,
    ) -> Result<usize, &'static str> {
        let name = cue_label(name)?;
        let keep = self.pending_mask(
            candidates
                .iter()
                .map(|o| (o.detected_seconds, o.detected_end_seconds, o)),
            name,
        )?;
        let pending = candidates
            .into_iter()
            .zip(keep)
            .filter(|(_, keep)| *keep)
            .map(|(o, _)| (o.detected_seconds, o.detected_end_seconds, o));
        Ok(self.append_accepted(pending, name, color))
    }

    // Drop borrowed keys before moving the selected origins. Validate the whole
    // batch before making any edits, including rows we will skip as duplicates.
    fn pending_mask<'a>(
        &self,
        events: impl Iterator<Item = (f64, Option<f64>, &'a CueProvenance)> + Clone,
        name: Option<&str>,
    ) -> Result<Vec<bool>, &'static str> {
        if self.frames == 0 || self.rate == 0 {
            return Err("Import audio first.");
        }
        let rate = f64::from(self.rate);
        for (start, end, origin) in events.clone() {
            if name.is_none() {
                valid_name(&origin.event)?;
            }
            let last = end.unwrap_or(start);
            if !start.is_finite()
                || !last.is_finite()
                || start < 0.0
                || last > self.seconds(self.frames)
                || !origin.detected_seconds.is_finite()
            {
                return Err("Detected events must be inside the audio.");
            }
            if end.is_some() && (last * rate).round() <= (start * rate).round() {
                return Err("Ranges must have a positive duration.");
            }
        }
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
        Ok(events
            .map(|(_, end, origin)| {
                let key = event_key_with_end(origin, end.or(origin.detected_end_seconds));
                !accepted.contains(&key) && seen.insert(key)
            })
            .collect())
    }
    fn append_accepted(
        &mut self,
        pending: impl Iterator<Item = (f64, Option<f64>, CueProvenance)>,
        name: Option<&str>,
        color: CueColor,
    ) -> usize {
        let mut count = 0;
        for (start, end, origin) in pending {
            if count == 0 {
                self.cancel();
            }
            count += 1;
            let end = (end.unwrap_or(start) * f64::from(self.rate)).round() as u64;
            let start = (start * f64::from(self.rate)).round() as u64;
            let mut cue = self.new_cue(start, end);
            cue.name = name.unwrap_or(origin.event.trim()).into();
            cue.color = color;
            cue.provenance = Some(origin);
            self.selection = Some(cue.id);
            Arc::make_mut(&mut self.cues).push(cue);
        }
        if count > 0 {
            self.document_changed();
        }
        count
    }
}
fn cue_label(name: &str) -> Result<Option<&str>, &'static str> {
    if name.trim().is_empty() {
        Ok(None)
    } else {
        valid_name(name).map(Some)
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
