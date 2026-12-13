//! Logical graph/currentness policy over the real document and runtime owners.
use crate::document::results::origin::Dependency;
pub use crate::document::results::origin::{Origin, Recipe};
use crate::{
    document::{
        layers::{InputBinding, LayerId, LayerKind, Record},
        provenance::audio::{InputSnapshot, SourceKey},
        results::Computation,
        settings::Settings,
    },
    processing::inputs::Queries,
};
use autolight_analysis::beat_grid::BeatGrid;
use std::{collections::HashSet, sync::Arc};
mod dependencies;
pub mod invalidation;
pub mod reconcile;
pub mod restore;
pub use reconcile::Change;
impl Computation {
    pub fn reusable(&self, v: &Queries<'_>, id: LayerId) -> bool {
        self.origin.as_ref().is_some_and(|o| {
            self.available
                && self.data.has_output()
                && v.computation_recipe(id)
                    .is_ok_and(|r| self.data.matches_recipe(id, &r))
                && v.origin_inputs_current(id, o)
        })
    }
}
impl<'a> Queries<'a> {
    pub fn computation_recipe(&self, id: LayerId) -> Result<Recipe, String> {
        let record = self.layers.record(id).ok_or("Layer no longer exists")?;
        self.recipe_for(record)
    }
    pub(super) fn recipe_for(&self, record: &Record) -> Result<Recipe, String> {
        Ok(Recipe {
            settings: record.settings.effective()?,
            grid: self.grid_input(record),
            regions: record.secondary_input(),
        })
    }
    fn grid_input(&self, record: &Record) -> Option<BeatGrid> {
        use autolight_analysis::energy_detection::methods::Aggregation;
        (record.id.kind() == LayerKind::BeatFilter
            || matches!(&record.settings, Settings::Energy(c) if c.aggregation != Aggregation::Time))
            .then_some(self.grid)
    }
    pub fn computation_origin(&self, id: LayerId) -> Result<Arc<Origin>, String> {
        let record = self.layers.record(id).ok_or("Layer no longer exists")?;
        let audio = self.analysis_source_for(record)?;
        record.settings.effective()?;
        self.capture_origin(record, record.binding(), audio.key)
    }
    /// Freeze dependencies from the input already resolved by request admission.
    pub fn origin_for_input(
        &self,
        id: LayerId,
        input: &InputSnapshot,
    ) -> Result<Arc<Origin>, String> {
        let record = self.layers.record(id).ok_or("Layer no longer exists")?;
        self.capture_origin(record, input.binding, input.audio.key)
    }
    fn capture_origin(
        &self,
        record: &Record,
        binding: InputBinding,
        audio: SourceKey,
    ) -> Result<Arc<Origin>, String> {
        let dependencies = record
            .layer_inputs()
            .map(|layer| {
                let record = self
                    .layers
                    .record(layer)
                    .ok_or("Input layer no longer exists")?;
                Ok(Dependency {
                    layer,
                    binding: record.binding(),
                    node: Arc::downgrade(&record.computation),
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Arc::new(Origin {
            binding,
            audio,
            grid: self.grid_input(record),
            regions: record.secondary_input(),
            dependencies,
        }))
    }
    fn applied_node_current(&self, id: LayerId, node: &Computation) -> bool {
        use crate::processing::queue::Intent;
        let Some(origin) = &node.origin else {
            return id.kind() == LayerKind::Audio && node.available;
        };
        if !node.available || !node.data.has_output() {
            return false;
        }
        if !id.kind().is_audio()
            && (self.importing
                || self.jobs.live_running(id)
                || self.jobs.get(&id).is_some_and(|j| j.token().is_some()))
        {
            return false;
        }
        let input_matches = node.data.applied_input().map_or(
            matches!(id.kind(), LayerKind::Beats | LayerKind::Downbeats),
            |p| p.binding == Some(origin.binding) && p.key == origin.audio,
        );
        input_matches
            && match &node.data {
                crate::document::results::ResultData::Curve(s) => {
                    use crate::document::{
                        results::curves::CurveSource, settings::descriptors::Settings,
                    };
                    s.output.as_ref().is_some_and(|o| {
                        let intent = match &o.source {
                            CurveSource::Strength { .. } => return true,
                            CurveSource::Energy(e) => Intent::Energy(e.config),
                            CurveSource::Density { config, .. } => {
                                Intent::Descriptor(Settings::Density(*config))
                            }
                            CurveSource::Balance { config, .. } => {
                                Intent::Descriptor(Settings::Balance(*config))
                            }
                        };
                        self.jobs.intent_matches(id, intent)
                    })
                }
                crate::document::results::ResultData::Events(s) => s
                    .output
                    .as_ref()
                    .is_some_and(|o| self.jobs.intent_matches(id, Intent::Events(o.settings))),
                crate::document::results::ResultData::Audio(s)
                    if id.kind() == LayerKind::FrequencyFilter =>
                {
                    s.output
                        .as_ref()
                        .and_then(|o| o.filter.as_ref())
                        .is_some_and(|m| {
                            self.layers.eq(id) == Some(&m.settings)
                                && m.version == autolight_audio::eq::settings::VERSION
                        })
                }
                _ => true,
            }
    }
    pub fn computation_current(&self, id: LayerId) -> bool {
        self.layers
            .record(id)
            .is_some_and(|r| self.record_current(r))
    }
    pub(super) fn record_current(&self, record: &Record) -> bool {
        let node = &record.computation;
        self.applied_node_current(record.id, node)
            && node
                .origin
                .as_ref()
                .is_none_or(|o| self.record_inputs_current(record, o))
    }
    pub fn origin_inputs_current(&self, id: LayerId, origin: &Origin) -> bool {
        self.layers
            .record(id)
            .is_some_and(|r| self.record_inputs_current(r, origin))
    }
    fn record_inputs_current(&self, record: &Record, origin: &Origin) -> bool {
        // Bindings form a DAG. Primary paths need no allocations; forks share a visited set.
        let mut current = Some((record, origin));
        let mut pending = Vec::new();
        let mut visited = HashSet::new();
        while let Some((layer, origin)) = current.take().or_else(|| pending.pop()) {
            if !visited.is_empty() && !visited.insert(layer.id) {
                continue;
            }
            if layer.binding() != origin.binding
                || origin.grid.is_some_and(|grid| grid != self.grid)
                || (layer.id.kind() == LayerKind::RegionFilter
                    && layer.secondary_input() != origin.regions)
                || self
                    .stored_source(origin.audio.provider)
                    .is_none_or(|s| s.key != origin.audio)
            {
                return false;
            }
            for dependency in &origin.dependencies {
                let Some(record) = self.layers.record(dependency.layer) else {
                    return false;
                };
                if record.binding() != dependency.binding
                    || !std::ptr::eq(Arc::as_ptr(&record.computation), dependency.node.as_ptr())
                    || !self.applied_node_current(dependency.layer, &record.computation)
                {
                    return false;
                }
                if let Some(origin) = record.computation.origin.as_deref() {
                    let next = (record, origin);
                    if current.is_some() {
                        visited.insert(layer.id);
                        pending.push(next);
                    } else {
                        current = Some(next);
                    }
                }
            }
        }
        true
    }
}
#[cfg(test)]
#[path = "../../tests/processing/graph_invalidation.rs"]
mod invalidation_tests;

#[cfg(test)]
#[path = "../../tests/processing/graph_reconcile.rs"]
mod reconciliation_tests;

#[cfg(test)]
#[path = "../../tests/processing/history_restore.rs"]
mod history_restore_tests;

impl Queries<'_> {
    /// A replacement import changes request scope even when decoding later fails.
    pub fn job_inputs_current(&self, id: LayerId, import_revision: u64) -> bool {
        !self.importing
            && self.jobs.get(&id).is_some_and(|job| {
                job.import_revision() == import_revision
                    && job
                        .origin()
                        .is_some_and(|origin| self.origin_inputs_current(id, origin))
            })
    }
}
