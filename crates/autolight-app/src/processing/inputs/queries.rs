//! Borrowed logical graph/input facts; no presentation or execution adapters.
use super::audio::AudioSources;
use crate::{layers::Layers, processing::jobs::Jobs};
use autolight_analysis::beat_grid::BeatGrid;

/// Borrowed logical input/graph queries. No widgets, work dispatch or PCM I/O.
/// Available input, current processing input and retained display audio have
/// distinct accessors; only explicit capture retains or constructs metadata.
#[derive(Clone, Copy)]
pub struct Queries<'a> {
    pub(in crate::processing) layers: &'a Layers,
    pub(in crate::processing) sources: &'a AudioSources,
    pub(in crate::processing) jobs: &'a Jobs,
    pub(in crate::processing) grid: BeatGrid,
    pub(in crate::processing) importing: bool,
}
impl<'a> Queries<'a> {
    pub fn new(
        layers: &'a Layers,
        sources: &'a AudioSources,
        jobs: &'a Jobs,
        grid: BeatGrid,
        importing: bool,
    ) -> Self {
        Self {
            layers,
            sources,
            jobs,
            grid,
            importing,
        }
    }
}

impl Queries<'_> {
    /// Input eligibility without capturing work or opening PCM. Displayed output
    /// and caller-specific button/retry policy are deliberately separate facts.
    pub fn input_ready(&self, id: crate::layers::LayerId) -> Result<(), String> {
        if id.kind().is_event_filter() || id.kind() == crate::layers::LayerKind::Density {
            self.event_parent(self.layers.binding(id).ok_or("Layer no longer exists")?)?;
            if id.kind() == crate::layers::LayerKind::RegionFilter {
                self.region_input(id)?;
            }
            Ok(())
        } else if id.is_event_processor() {
            self.curve_ready(id)
        } else {
            self.analysis_source_ref(id).map(|_| ())
        }
    }
    /// Includes retained output; it does not authorize processing or imply freshness.
    pub fn display_ready(&self, id: crate::layers::LayerId) -> bool {
        match id.kind() {
            crate::layers::LayerKind::Audio => self.sources.original().is_some(),
            crate::layers::LayerKind::Annotations => true,
            _ => self
                .layers
                .record(id)
                .is_some_and(|r| r.computation.data.has_output()),
        }
    }
    /// Compare the applied recipe only; running/input validity and whether a
    /// missing output should trigger work remain the caller's policy.
    pub fn applied_settings_match(&self, id: crate::layers::LayerId) -> Result<bool, String> {
        let recipe = self.computation_recipe(id)?;
        Ok(self
            .layers
            .record(id)
            .ok_or("Layer no longer exists")?
            .computation
            .data
            .matches_recipe(id, &recipe))
    }
}

#[cfg(test)]
#[path = "../../tests/processing/input_facts.rs"]
mod tests;
