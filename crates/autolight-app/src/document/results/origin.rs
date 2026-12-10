use crate::document::{
    layers::{InputBinding, LayerId},
    provenance::audio::SourceKey,
    results::Computation,
    settings::Settings,
};
use autolight_analysis::beat_grid::BeatGrid;
use std::sync::{Arc, Weak};
#[derive(Clone, PartialEq)]
pub struct Recipe {
    pub settings: Settings<autolight_analysis::event_detection::DetectorSettings>,
    pub grid: Option<BeatGrid>,
    pub regions: Option<LayerId>,
}
#[derive(Clone)]
pub(crate) struct Dependency {
    pub(crate) layer: LayerId,
    pub(crate) binding: InputBinding,
    pub(crate) node: Weak<Computation>,
}
#[derive(Clone)]
pub struct Origin {
    pub binding: InputBinding,
    pub audio: SourceKey,
    pub grid: Option<BeatGrid>,
    pub regions: Option<LayerId>,
    pub(crate) dependencies: Vec<Dependency>,
}
impl Origin {
    pub(crate) fn equivalent(&self, other: &Self) -> bool {
        self.binding == other.binding
            && self.audio == other.audio
            && self.grid == other.grid
            && self.regions == other.regions
            && self.dependencies.len() == other.dependencies.len()
            && self
                .dependencies
                .iter()
                .zip(&other.dependencies)
                .all(|(a, b)| {
                    a.layer == b.layer && a.binding == b.binding && Weak::ptr_eq(&a.node, &b.node)
                })
    }
}

impl crate::document::layers::Layers {
    /// Preserve the applied grid in the immutable producer's dependency stamp.
    pub fn retain_origin(&mut self, id: LayerId, origin: Option<Arc<Origin>>) {
        if let Some(node) = self.computation_mut(id) {
            node.retain_origin(origin);
        }
    }
}

impl Computation {
    pub(crate) fn retain_origin(&mut self, origin: Option<Arc<Origin>>) {
        self.origin = origin.filter(|_| self.data.has_output()).map(|mut origin| {
            if let crate::document::results::ResultData::Curve(s) = &self.data
                && let Some(o) = &s.output
                && let crate::document::provenance::curves::CurveProducerSettings::Energy {
                    grid,
                    ..
                } = o.producer
                && origin.grid != grid
            {
                Arc::make_mut(&mut origin).grid = grid;
            }
            origin
        });
    }
}
