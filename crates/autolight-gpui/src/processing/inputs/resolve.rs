use crate::processing::inputs::Queries;
use crate::{
    app::workspace::Workspace,
    layers::{InputBinding, LayerId, LayerKind},
    processing::inputs::audio::{AudioInput, InputSnapshot, SourceSnapshot},
};

use std::sync::Arc;

impl Workspace {
    pub(crate) fn input_queries(&self) -> Queries<'_> {
        Queries::new(
            &self.layers,
            &self.sources,
            &self.jobs,
            self.grid,
            self.import.loading,
        )
    }

    pub(crate) fn resolve_source_ref(
        &self,
        input: AudioInput,
    ) -> Result<&Arc<SourceSnapshot>, String> {
        self.input_queries().resolve_source_ref(input)
    }
    pub(crate) fn resolve_source(&self, input: AudioInput) -> Result<Arc<SourceSnapshot>, String> {
        self.input_queries().resolve_source(input)
    }
    #[cfg(test)]
    pub(crate) fn source_is_current(&self, source: &SourceSnapshot) -> bool {
        self.input_queries().source_is_current(source)
    }
    pub(crate) fn validate_audio_input(&self, source: &SourceSnapshot) -> Result<(), String> {
        self.input_queries().validate_audio_input(source)
    }
    #[cfg(test)]
    pub(crate) fn publish_audio(
        &mut self,
        id: LayerId,
        input: &InputSnapshot,
        source: Arc<autolight_audio::source::WaveformSource>,
        metadata: impl Into<crate::processing::inputs::audio::ProcessingMetadata>,
    ) -> Result<Arc<SourceSnapshot>, String> {
        self.validate_audio_input(&input.audio)?;
        let origin = self
            .job(id)
            .and_then(|j| j.origin().cloned())
            .or_else(|| self.computation_origin(id).ok());
        let output = self.sources.publish(id, input, source, metadata)?;
        if let Some(node) = self.layers.computation_mut(id) {
            if let crate::document::results::ResultData::Audio(audio) = &mut node.data {
                audio.completed.output = Some(output.clone());
            }
            node.available = true;
            node.origin = origin;
        }
        Ok(output)
    }
    pub(crate) fn remove_source(&mut self, id: LayerId) {
        self.layers.make_source_unavailable(id);
    }

    pub fn audio_source(&self, id: crate::layers::LayerId) -> Option<Arc<SourceSnapshot>> {
        self.audio_source_ref(id).cloned()
    }
    pub(crate) fn audio_source_ref(&self, id: LayerId) -> Option<&Arc<SourceSnapshot>> {
        self.input_queries().audio_source_ref(id)
    }
    pub fn input_path(&self, id: LayerId) -> String {
        let mut path = Vec::new();
        let mut parent = self.layers.binding(id).and_then(|b| b.parent);
        while let Some(id) = parent {
            path.push(self.layers.name(id));
            parent = self.layers.binding(id).and_then(|b| b.parent);
        }
        path.reverse();
        path.join(" → ")
    }
    pub fn analysis_source(&self, id: LayerId) -> Result<InputSnapshot, String> {
        self.input_queries().analysis_source(id)
    }
    pub(crate) fn analysis_source_ref(
        &self,
        id: LayerId,
    ) -> Result<(InputBinding, &Arc<SourceSnapshot>), String> {
        self.input_queries().analysis_source_ref(id)
    }
    pub(crate) fn audio_from_parent_ref(
        &self,
        parent: Option<LayerId>,
    ) -> Result<&Arc<SourceSnapshot>, String> {
        self.input_queries().audio_from_parent_ref(parent)
    }
    pub fn input_is_current(&self, id: LayerId, input: &InputSnapshot) -> bool {
        self.input_queries().input_is_current(id, input)
    }
}
impl Workspace {
    #[cfg(test)]
    pub fn applied_input(
        &self,
        layer: crate::layers::LayerId,
    ) -> Option<&crate::processing::inputs::audio::AudioInputProvenance> {
        self.input_queries().applied_input(layer)
    }
    pub fn input_stale(&self, layer: LayerId) -> bool {
        self.input_queries().input_stale(layer)
    }
    #[cfg(test)]
    pub fn cached_input_matches(&self, layer: LayerId, snapshot: &InputSnapshot) -> bool {
        self.input_queries().cached_input_matches(layer, snapshot)
    }
    pub(crate) fn input_feedback(
        &self,
        layer: LayerId,
        processing: bool,
        input_error: Option<String>,
    ) -> Option<String> {
        if processing {
            return None;
        }
        let event_error = if layer.kind() == LayerKind::Density {
            self.layers
                .binding(layer)
                .and_then(|b| self.event_parent(b).err())
        } else {
            None
        };
        event_error.or(input_error).or_else(|| {
            self.input_stale(layer)
                .then(|| "Input changed — reanalyze".into())
        })
    }
}
