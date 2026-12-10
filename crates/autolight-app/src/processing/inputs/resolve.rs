use crate::processing::inputs::Queries;
use crate::{
    layers::{InputBinding, LayerId, LayerKind},
    processing::inputs::audio::{AudioInput, InputSnapshot, SourceSnapshot},
};

use std::sync::Arc;

impl<'a> Queries<'a> {
    /// Available output only; this does not establish computation currentness.
    pub fn stored_source(&self, input: AudioInput) -> Option<&'a Arc<SourceSnapshot>> {
        match input {
            AudioInput::Original => self.sources.original(),
            AudioInput::Layer(id) => {
                let node = &self.layers.record(id)?.computation;
                if !node.available {
                    return None;
                }
                match &node.data {
                    crate::document::results::ResultData::Audio(a) => a.output.as_ref(),
                    _ => None,
                }
            }
        }
    }
    /// Current processing input. Logical validation never opens the PCM resource.
    pub fn resolve_source_ref(&self, input: AudioInput) -> Result<&'a Arc<SourceSnapshot>, String> {
        #[cfg(any(test, feature = "test-support"))]
        self.sources.record_resolution();
        let source = self
            .stored_source(input)
            .ok_or("Audio input unavailable; compute its parent first")?;
        if let AudioInput::Layer(id) = input
            && !self.computation_current(id)
        {
            return Err("Audio input changed; reprocess its parent first".into());
        }
        Ok(source)
    }
    pub fn resolve_source(&self, input: AudioInput) -> Result<Arc<SourceSnapshot>, String> {
        self.resolve_source_ref(input).cloned()
    }
    pub fn source_is_current(&self, source: &SourceSnapshot) -> bool {
        self.resolve_source_ref(source.key.provider)
            .is_ok_and(|current| current.key == source.key)
    }
    /// Display/listening may retain stale output; do not use this to admit work.
    pub fn audio_source_ref(&self, id: LayerId) -> Option<&'a Arc<SourceSnapshot>> {
        if id.kind() == LayerKind::Audio {
            return self.sources.original();
        }
        match &self.layers.record(id)?.computation.data {
            crate::document::results::ResultData::Audio(audio) => audio.output.as_ref(),
            _ => None,
        }
    }
    pub fn analysis_source(&self, id: LayerId) -> Result<InputSnapshot, String> {
        let (binding, audio) = self.analysis_source_ref(id)?;
        Ok(InputSnapshot {
            binding,
            audio: audio.clone(),
        })
    }
    pub fn analysis_source_ref(
        &self,
        id: LayerId,
    ) -> Result<(InputBinding, &'a Arc<SourceSnapshot>), String> {
        let binding = self.layers.binding(id).ok_or("Layer no longer exists")?;
        Ok((
            binding,
            if id.kind() == LayerKind::Audio {
                self.resolve_source_ref(AudioInput::Original)?
            } else if id.is_event_processor() || id.kind() == LayerKind::Density {
                let parent = binding
                    .parent
                    .filter(|p| id.kind().accepts_parent(Some(p.kind())))
                    .ok_or("Choose a compatible signal parent")?;
                self.analysis_source_ref(parent)?.1
            } else {
                self.audio_from_parent_ref(binding.parent)?
            },
        ))
    }
    pub fn audio_from_parent_ref(
        &self,
        parent: Option<LayerId>,
    ) -> Result<&'a Arc<SourceSnapshot>, String> {
        let provider = match parent {
            None => return Err("This layer requires an audio parent".into()),
            Some(parent) if parent.kind() == LayerKind::Audio => AudioInput::Original,
            Some(parent) if parent.kind().is_audio() => AudioInput::Layer(parent),
            Some(_) => return Err("This layer requires an audio parent".into()),
        };
        let snapshot = self.resolve_source_ref(provider)?;
        Ok(snapshot)
    }
    pub fn input_is_current(&self, id: LayerId, input: &InputSnapshot) -> bool {
        self.analysis_source_ref(id)
            .is_ok_and(|(binding, audio)| binding == input.binding && audio.key == input.audio.key)
    }
    pub fn applied_input(
        &self,
        layer: crate::layers::LayerId,
    ) -> Option<&'a crate::processing::inputs::audio::AudioInputProvenance> {
        self.layers.applied_input(layer)
    }
    pub fn input_stale(&self, layer: LayerId) -> bool {
        if layer.kind().is_descriptor() {
            return self
                .layers
                .descriptors_result(&layer)
                .and_then(|s| s.output.as_ref())
                .is_some_and(|o| !self.descriptor_current(layer, o));
        }
        if layer.is_event_processor() {
            return self
                .layers
                .events_result(&layer)
                .and_then(|s| s.output.as_ref())
                .is_none_or(|o| !self.event_output_is_current(layer, o));
        }
        self.applied_input(layer).is_some_and(|p| {
            !self
                .analysis_source_ref(layer)
                .is_ok_and(|(binding, audio)| p.binding == Some(binding) && p.key == audio.key)
        })
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn cached_input_matches(&self, layer: LayerId, snapshot: &InputSnapshot) -> bool {
        self.input_is_current(layer, snapshot)
            && self
                .applied_input(layer)
                .is_some_and(|p| p.binding == Some(snapshot.binding) && p.key == snapshot.audio.key)
    }
}

impl Queries<'_> {
    pub fn descriptor_current(
        &self,
        id: LayerId,
        output: &crate::document::results::curves::CurveAnalysis,
    ) -> bool {
        self.layers
            .descriptors_result(&id)
            .and_then(|s| s.output.as_ref())
            .is_some_and(|o| std::ptr::eq(o.as_ref(), output))
            && self.computation_current(id)
    }
}

impl Queries<'_> {
    pub fn validate_audio_input(&self, source: &SourceSnapshot) -> Result<(), String> {
        if !self.source_is_current(source) {
            return Err("Audio input changed; result discarded".into());
        }
        source.source.open_audio()?;
        for stage in source
            .lineage
            .iter()
            .filter(|stage| stage.key != source.key)
        {
            self.stored_source(stage.key.provider)
                .ok_or("Audio input unavailable; compute its parent first")?
                .source
                .open_audio()?;
        }
        Ok(())
    }
}
