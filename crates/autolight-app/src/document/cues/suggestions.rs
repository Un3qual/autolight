//! Convert a selected completed result into the existing cue acceptance contract.
use super::{CueColor, CueEditor, CueProvenance, EventKey};
use crate::document::{
    layers::{LayerId, LayerKind, Layers},
    selection::EventSelection,
};
use std::{path::Path, sync::Arc};

pub struct PreparedCues {
    candidates: Vec<CueProvenance>,
    name: String,
    color: CueColor,
}
impl PreparedCues {
    pub fn accept(self, cues: &mut CueEditor) -> Result<usize, &'static str> {
        cues.accept_prepared(self.candidates, self.name.trim(), self.color)
    }
}
impl Layers {
    /// Capture immutable metadata once. Reject selections from another run or outside its data.
    /// The application checks currentness/import/gesture readiness before calling this operation.
    pub fn prepare_cues(&self, selection: &EventSelection, source: &Path) -> Option<PreparedCues> {
        let layer = selection.layer;
        let (events, run) = self.event_data(layer)?;
        if run != selection.run
            || selection.ranges.is_empty()
            || selection
                .ranges
                .iter()
                .any(|r| r.start > r.end || r.end > events.len())
        {
            return None;
        }
        // Freeze shared metadata once; each cue only adds its event-specific details.
        let audio_input = self.applied_input(layer).cloned().map(Arc::new);
        let output = self.events_result(&layer).and_then(|s| s.output.as_ref());
        let root = output.map(|o| o.root_curve());
        let layer_key: Arc<str> = layer.key().into();
        let processor: Arc<str> = self.event_processor(layer).into();
        let source_path: Arc<str> = source.to_string_lossy().into_owned().into();
        let settings: Option<Arc<str>> = if layer.kind() == LayerKind::Sections {
            self.sections_result(&layer)
                .and_then(|s| s.output.as_ref())
                .map(|o| o.settings.description().into())
        } else if layer.is_event_processor() {
            output.map(|o| o.settings.description().into())
        } else {
            self.analysis_result(&layer)
                .map(|s| format!("Timing offset {} ms", s.offset_seconds * 1000.0).into())
        };
        let ranges = matches!(layer.kind(), LayerKind::Sections | LayerKind::Regions);
        let mut candidates = Vec::with_capacity(selection.count());
        for i in selection.indices() {
            let time = f64::from(events[i]);
            let end = if ranges {
                Some(self.event_range(layer, i)?.1)
            } else {
                None
            };
            candidates.push(CueProvenance {
                audio_input: audio_input.clone(),
                event_filter: output.and_then(|o| o.filter_provenance(layer, i)),
                curve_event: output.and_then(|o| o.events.kinds().get(i)).zip(root).map(
                    |(kind, (input, _, settings))| crate::document::cues::CurveEventProvenance {
                        input: input.clone(),
                        settings,
                        kind: *kind,
                    },
                ),
                layer: Some(layer_key.clone()),
                processor: processor.clone(),
                source: source_path.clone(),
                event: self.event_name_at(layer, i).into(),
                detected_seconds: time,
                detected_end_seconds: end,
                analysis_run: run,
                settings: settings.clone(),
            });
        }
        let record = self.record(layer)?;
        let name = record.label.clone();
        let color = record.label_color;
        Some(PreparedCues {
            candidates,
            name,
            color,
        })
    }
    /// Count distinct selected identities. Only rows at the same time can
    /// collide, so ordinary detector output needs no extra selection walk.
    pub fn pending_count(&self, selection: &EventSelection, source: &Path) -> usize {
        let layer = selection.layer;
        let Some((events, run)) = self.event_data(layer) else {
            return 0;
        };
        if selection.run != run {
            return 0;
        }
        let mut distinct = selection.count();
        let repeated = self
            .events_result(&layer)
            .and_then(|s| s.output.as_ref())
            .map_or_else(
                || events.windows(2).any(|w| w[0] == w[1]),
                |o| o.events.has_equal_times(),
            );
        if repeated && distinct > 1 {
            let mut seen = std::collections::HashSet::new();
            let mut previous = None;
            for i in selection.indices() {
                let Some(&time) = events.get(i) else { return 0 };
                if previous != Some(time) {
                    seen.clear();
                    previous = Some(time);
                }
                if events.get(i + 1) == Some(&time) || i > 0 && events[i - 1] == time {
                    let identity = (
                        self.event_name_at(layer, i),
                        self.event_range(layer, i).map(|r| r.1.to_bits()),
                    );
                    if !seen.insert(identity) {
                        distinct -= 1;
                    }
                }
            }
        }
        distinct.saturating_sub(self.accepted_count(selection, source))
    }

    pub fn accepted_count(&self, selection: &EventSelection, source: &Path) -> usize {
        let layer = selection.layer;
        let Some((events, run)) = self.event_data(layer) else {
            return 0;
        };
        if run != selection.run {
            return 0;
        }
        if selection.count() == 1 {
            return usize::from(
                selection
                    .indices()
                    .next()
                    .is_some_and(|i| self.event_index_accepted(layer, i, source)),
            );
        }
        let Some(cues) = self.active_cues() else {
            return 0;
        };
        let Some(series) = self.detected_event_key(layer, 0, source) else {
            return 0;
        };
        cues.accepted_event_keys()
            .iter()
            .filter(|key| key.same_series(&series))
            .filter(|key| {
                let time = f64::from_bits(key.detected_seconds_bits);
                let first = events.partition_point(|&t| f64::from(t) < time);
                (first..events.len())
                    .take_while(|&i| f64::from(events[i]) == time)
                    .any(|i| {
                        selection.contains(i)
                            && self.detected_event_key(layer, i, source).as_ref() == Some(*key)
                    })
            })
            .count()
    }
    pub fn event_index_accepted(&self, layer: LayerId, index: usize, source: &Path) -> bool {
        self.active_cues().is_some_and(|c| {
            self.detected_event_key(layer, index, source)
                .is_some_and(|key| c.contains_event(key))
        })
    }
    /// Whether any suggestion at this time was accepted. Use the index for a specific row.
    pub fn event_accepted(&self, layer: LayerId, time: f64, source: &Path) -> bool {
        let Some((events, _)) = self.event_data(layer) else {
            return false;
        };
        let first = events.partition_point(|&t| f64::from(t) < time);
        (first..events.len())
            .take_while(|&i| f64::from(events[i]) == time)
            .any(|i| self.event_index_accepted(layer, i, source))
    }
    fn detected_event_key<'a>(
        &'a self,
        layer: LayerId,
        index: usize,
        source: &'a Path,
    ) -> Option<EventKey<'a>> {
        let time = f64::from(*self.event_data(layer)?.0.get(index)?);
        Some(EventKey {
            layer: layer.key().into(),
            processor: self.event_processor(layer).into(),
            source: source.to_string_lossy(),
            event: self.event_name_at(layer, index).into(),
            detected_seconds_bits: if time == 0.0 { 0 } else { time.to_bits() },
            detected_end_seconds_bits: self.event_range(layer, index).map(|r| r.1.to_bits()),
            audio_input: self.applied_input(layer).map(|p| p.key),
        })
    }
}
