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
        let record = self
            .layers
            .record(layer)
            .ok_or("Selected Regions layer was removed")?;
        if self.layer_depends_on(layer, filter) {
            return Err("Regions input would create a dependency cycle".into());
        }
        let state = record
            .events_result()
            .ok_or("Selected layer has no region analysis")?;
        let output = state
            .output
            .as_ref()
            .filter(|_| self.record_current(record))
            .ok_or("Update the selected Regions layer first")?;
        let (DetectorSettings::Regions(settings), EventSource::Curve { input, .. }) =
            (output.settings, &output.source)
        else {
            return Err("Selected layer has no region analysis".into());
        };
        let (_, events_audio) = self.analysis_source_ref(filter)?;
        let regions_audio = self.analysis_source_for(record)?;
        if events_audio.key.track != regions_audio.key.track
            || events_audio.source.sample_rate != regions_audio.source.sample_rate
            || events_audio.source.frames != regions_audio.source.frames
        {
            return Err("Events and Regions must share the same song and time base".into());
        }
        Ok((
            RegionInput {
                layer,
                binding: record.binding(),
                run: state.run,
                settings,
                curve: input.clone(),
            },
            output,
        ))
    }
}
