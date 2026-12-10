//! Borrowed review queries over completed data; readiness and native selection gates live in the app.
use crate::document::{
    layers::{LayerId, LayerKind, Layers},
    provenance::audio::AudioInputProvenance,
};
impl Layers {
    pub(crate) fn event_processor(&self, layer: LayerId) -> &'static str {
        self.sections_result(&layer)
            .and_then(|s| s.output.as_ref())
            .map_or_else(|| layer.processor(), |o| o.settings.algorithm.name())
    }
    pub fn event_data(&self, layer: LayerId) -> Option<(&[f32], u64)> {
        match layer.kind() {
            LayerKind::Sections => self
                .sections_result(&layer)
                .and_then(|s| s.output.as_ref().map(|o| (o.starts.as_slice(), s.run))),
            LayerKind::Events
            | LayerKind::Changes
            | LayerKind::Regions
            | LayerKind::BeatFilter
            | LayerKind::RegionFilter => self
                .events_result(&layer)
                .and_then(|s| s.output.as_ref().map(|o| (o.events.times(), s.run))),
            LayerKind::Beats | LayerKind::Downbeats => self.analysis_result(&layer).and_then(|s| {
                s.output
                    .as_ref()
                    .map(|o| (layer.events(o), s.completed.run))
            }),
            _ => None,
        }
    }
    pub fn event_range(&self, layer: LayerId, index: usize) -> Option<(f64, f64)> {
        if layer.kind() == LayerKind::Sections {
            self.sections_result(&layer)?.output.as_ref()?.range(index)
        } else {
            self.events_result(&layer)?
                .output
                .as_ref()?
                .events
                .range(index)
        }
    }
    pub fn event_name_at(&self, layer: LayerId, index: usize) -> &'static str {
        if layer.is_event_processor() {
            self.events_result(&layer)
                .and_then(|s| s.output.as_ref())
                .and_then(|o| {
                    o.events.kinds().get(index).map(|kind| {
                        if let crate::document::provenance::curves::CurveProducerSettings::Descriptor {
                            settings,
                            ..
                        } = o.root_curve().0.producer
                        {
                            settings.change_name(*kind)
                        } else {
                            kind.name()
                        }
                    })
                })
                .unwrap_or(layer.event_name())
        } else {
            layer.event_name()
        }
    }
    pub(crate) fn applied_input(&self, layer: LayerId) -> Option<&AudioInputProvenance> {
        self.record(layer)?.computation.data.applied_input()
    }
}
