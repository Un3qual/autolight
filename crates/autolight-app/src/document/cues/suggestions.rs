//! Convert a selected completed result into the existing cue acceptance contract.
use super::{CueColor, CueEditor, CueProvenance, EventKey};
use crate::document::{
    layers::{LayerId, LayerKind, Layers},
    selection::EventSelection,
};
use std::{path::Path, sync::Arc};

enum Candidates {
    Points(Vec<(f64, CueProvenance)>),
    Ranges(Vec<(f64, f64, CueProvenance)>),
}
pub struct PreparedCues {
    candidates: Candidates,
    name: String,
    color: CueColor,
}
impl PreparedCues {
    pub fn accept(self, cues: &mut CueEditor) -> Result<usize, &'static str> {
        match self.candidates {
            Candidates::Points(points) => cues.accept_points(&points, self.name.trim(), self.color),
            Candidates::Ranges(ranges) => cues.accept_ranges(&ranges, self.name.trim(), self.color),
        }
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
        let points: Vec<_> = selection
            .indices()
            .map(|i| {
                let time = f64::from(events[i]);
                (
                    time,
                    crate::document::cues::CueProvenance {
                        audio_input: audio_input.clone(),
                        event_filter: output.and_then(|o| o.filter_provenance(layer, i)),
                        curve_event: output.and_then(|o| o.events.kinds().get(i)).zip(root).map(
                            |(kind, (input, _, settings))| {
                                crate::document::cues::CurveEventProvenance {
                                    input: input.clone(),
                                    settings,
                                    kind: *kind,
                                }
                            },
                        ),
                        layer: Some(layer_key.clone()),
                        processor: processor.clone(),
                        source: source_path.clone(),
                        event: self.event_name_at(layer, i).into(),
                        detected_seconds: time,
                        detected_end_seconds: self.event_range(layer, i).map(|r| r.1),
                        analysis_run: run,
                        settings: settings.clone(),
                    },
                )
            })
            .collect();
        let range_layer = matches!(layer.kind(), LayerKind::Sections | LayerKind::Regions);
        let candidates = if range_layer {
            let ranges: Vec<_> = selection
                .indices()
                .zip(points)
                .filter_map(|(index, (_, origin))| {
                    self.event_range(layer, index)
                        .map(|(start, end)| (start, end, origin))
                })
                .collect();
            Candidates::Ranges(ranges)
        } else {
            Candidates::Points(points)
        };
        let record = self.record(layer)?;
        let name = record.label.clone();
        let color = record.label_color;
        Some(PreparedCues {
            candidates,
            name,
            color,
        })
    }
    pub fn accepted_count(&self, selection: &EventSelection, source: &Path) -> usize {
        if selection.count() == 1 {
            let Some((events, _)) = self.event_data(selection.layer) else {
                return 0;
            };
            let Some(time) = selection.indices().next().and_then(|i| events.get(i)) else {
                return 0;
            };
            return usize::from(self.event_accepted(selection.layer, f64::from(*time), source));
        }
        let Some(cues) = self.active_cues() else {
            return 0;
        };
        let Some((events, _)) = self.event_data(selection.layer) else {
            return 0;
        };
        let Some(series) = events
            .first()
            .and_then(|&time| self.detected_event_key(selection.layer, 0, f64::from(time), source))
        else {
            return 0;
        };
        cues.accepted_event_keys()
            .iter()
            .filter(|key| key.same_series(&series))
            .filter(|key| {
                let time = f64::from_bits(key.detected_seconds_bits);
                let i = events.partition_point(|t| f64::from(*t) < time);
                events.get(i).is_some_and(|t| f64::from(*t) == time)
                    && selection.contains(i)
                    && self
                        .detected_event_key(selection.layer, i, time, source)
                        .as_ref()
                        == Some(*key)
            })
            .count()
    }
    pub fn event_accepted(&self, layer: LayerId, time: f64, source: &Path) -> bool {
        let Some((events, _)) = self.event_data(layer) else {
            return false;
        };
        let index = events.partition_point(|t| f64::from(*t) < time);
        self.active_cues().is_some_and(|c| {
            self.detected_event_key(layer, index, time, source)
                .is_some_and(|key| c.contains_event(key))
        })
    }
    fn detected_event_key<'a>(
        &'a self,
        layer: LayerId,
        index: usize,
        time: f64,
        source: &'a Path,
    ) -> Option<EventKey<'a>> {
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
