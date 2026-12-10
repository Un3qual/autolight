//! Restore saved model data and reconcile retained completions before native repair.
use crate::{
    document::{
        history::Snapshot,
        layers::{LayerId, Layers},
    },
    processing::{
        inputs::{Queries, audio::AudioSources},
        jobs::Jobs,
    },
};

/// Caller retires pending live work and removes native state first. All restored
/// inputs must be installed before testing newer results, including later secondary inputs.
pub fn restore_model(
    layers: &mut Layers,
    jobs: &mut Jobs,
    sources: &AudioSources,
    importing: bool,
    saved: &Snapshot,
) {
    let completed = layers.restore_document(&saved.layers);
    jobs.restore(saved.layers.records().iter().map(|l| l.id));
    // Install compatible recipes together, then reject stale dependencies to a fixed point.
    let mut candidates = Vec::new();
    for layer in saved.layers.records() {
        if let Some(newer) = completed.record(layer.id)
            && newer.result_edit == layer.result_edit
            && newer.computation.origin.as_ref().is_some_and(|_| {
                Queries::new(layers, sources, jobs, saved.options.grid, importing)
                    .computation_recipe(layer.id)
                    .is_ok_and(|r| newer.computation.data.matches_recipe(layer.id, &r))
            })
        {
            layers.replace_computation(layer.id, newer.computation.clone());
            candidates.push(layer.id);
        }
    }
    loop {
        let mut rejected = false;
        candidates.retain(|&id| {
            if layers.record(id).unwrap().computation.reusable(
                &Queries::new(layers, sources, jobs, saved.options.grid, importing),
                id,
            ) {
                true
            } else {
                layers
                    .replace_computation(id, saved.layers.record(id).unwrap().computation.clone());
                rejected = true;
                false
            }
        });
        if !rejected {
            break;
        }
    }
}

impl Queries<'_> {
    /// Evaluated after native filter/control repair, once per dependent submission.
    /// Missing scans and missing cached derivations intentionally have different policies.
    pub fn restored_needs_update(&self, id: LayerId) -> bool {
        if id.kind().is_descriptor() {
            let desired = self.layers.descriptor_settings(id).ok();
            self.layers
                .descriptors_result(&id)
                .and_then(|s| s.output.as_ref())
                .is_some_and(|o| Some(o.settings()) != desired || self.input_stale(id))
                || id.kind() == crate::layers::LayerKind::Density
                    && self
                        .layers
                        .descriptors_result(&id)
                        .is_some_and(|s| s.output.is_none())
        } else if id.is_energy() || id.kind() == crate::layers::LayerKind::Sections {
            self.layers
                .record(id)
                .is_some_and(|r| r.computation.data.has_output())
                && self
                    .applied_settings_match(id)
                    .is_ok_and(|matches| !matches)
        } else if id.is_event_processor() {
            self.layers
                .events_result(&id)
                .and_then(|s| s.output.as_ref())
                .is_none_or(|output| {
                    self.layers
                        .detector_settings(id)
                        .ok()
                        .is_some_and(|s| s != output.settings)
                        || self.input_stale(id)
                })
        } else {
            false
        }
    }
}
