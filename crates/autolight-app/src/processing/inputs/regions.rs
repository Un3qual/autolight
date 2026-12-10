use crate::document::results::events::{EventAnalysis, EventSource};
use crate::layers::{LayerId, LayerKind};
use crate::processing::inputs::Queries;
use autolight_analysis::event_detection::DetectorSettings;
use std::sync::Arc;

/// Frozen secondary input retained in accepted cue provenance.
pub use crate::document::provenance::regions::*;

impl<'a> Queries<'a> {
    pub fn region_source_allowed(&self, filter: LayerId, source: LayerId) -> bool {
        filter.kind() == LayerKind::RegionFilter
            && self.layers.binding(filter).is_some()
            && source.kind() == LayerKind::Regions
            && self.layers.binding(source).is_some()
            && !self.layer_depends_on(source, filter)
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn region_snapshot(&self, filter: LayerId) -> Result<RegionSnapshot, String> {
        let (input, output) = self.region_input(filter)?;
        Ok(RegionSnapshot {
            input: Arc::new(input),
            output: output.clone(),
        })
    }
    pub fn region_input(
        &self,
        filter: LayerId,
    ) -> Result<(RegionInput, &'a Arc<EventAnalysis>), String> {
        let layer = self
            .layers
            .detector(filter)
            .and_then(|e| e.region_source)
            .ok_or("Choose a Regions layer")?;
        if layer.kind() != LayerKind::Regions {
            return Err("Choose a Regions layer".into());
        }
        let binding = self
            .layers
            .binding(layer)
            .ok_or("Selected Regions layer was removed")?;
        if self.layer_depends_on(layer, filter) {
            return Err("Regions input would create a dependency cycle".into());
        }
        let state = self
            .layers
            .events_result(&layer)
            .ok_or("Selected Regions layer was removed")?;
        let output = state
            .output
            .as_ref()
            .filter(|o| self.event_output_is_current(layer, o))
            .ok_or("Update the selected Regions layer first")?;
        let (DetectorSettings::Regions(settings), EventSource::Curve { input, .. }) =
            (output.settings, &output.source)
        else {
            return Err("Selected layer has no region analysis".into());
        };
        let events_audio = self.analysis_source_ref(filter)?;
        let regions_audio = self.analysis_source_ref(layer)?;
        if events_audio.1.key.track != regions_audio.1.key.track
            || events_audio.1.source.sample_rate != regions_audio.1.source.sample_rate
            || events_audio.1.source.frames != regions_audio.1.source.frames
        {
            return Err("Events and Regions must share the same song and time base".into());
        }
        Ok((
            RegionInput {
                layer,
                binding,
                run: state.run,
                settings,
                curve: input.clone(),
            },
            output,
        ))
    }
}
