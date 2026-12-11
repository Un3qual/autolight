//! Original source publication identity and audio catalog validation.
pub use crate::document::provenance::audio::*;
use crate::layers::LayerId;
use autolight_audio::source::WaveformSource;
use std::sync::Arc;
#[derive(Clone, Default)]
pub struct AudioSources {
    original: Option<Arc<SourceSnapshot>>,
    generation: u64,
    #[cfg(any(test, feature = "test-support"))]
    resolve_count: std::cell::Cell<usize>,
}
impl AudioSources {
    pub fn revision(&self) -> u64 {
        self.generation
    }
    pub fn set_original(&mut self, track: u64, source: Arc<WaveformSource>) {
        self.generation += 1;
        let stage = SourceStage {
            key: SourceKey {
                track,
                provider: AudioInput::Original,
                generation: self.generation,
            },
            name: "Original".into(),
            separation: None,
            filter: None,
            stem: None,
        };
        self.original = Some(Arc::new(SourceSnapshot::from_stage(source, stage, None)));
    }
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn record_resolution(&self) {
        self.resolve_count.set(self.resolve_count.get() + 1);
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn take_resolve_count(&self) -> usize {
        self.resolve_count.replace(0)
    }
    pub(super) fn original(&self) -> Option<&Arc<SourceSnapshot>> {
        self.original.as_ref()
    }
    pub fn original_source(&self) -> Option<&Arc<WaveformSource>> {
        self.original().map(|original| &original.source)
    }
    pub fn publish(
        &mut self,
        layer: LayerId,
        input: &InputSnapshot,
        source: Arc<WaveformSource>,
        metadata: impl Into<ProcessingMetadata>,
    ) -> Result<Arc<SourceSnapshot>, String> {
        let root = self
            .original
            .as_ref()
            .ok_or("Original audio is unavailable")?;
        if input.audio.key.track != root.key.track {
            return Err("Audio input changed; result discarded".into());
        }
        if source.frames != root.source.frames
            || source.sample_rate != root.source.sample_rate
            || source.channels != root.source.channels
            || source.path != root.source.path
            || source.version != root.source.version
        {
            return Err("Processed audio does not match Original's frame domain".into());
        }
        source.open_audio()?;
        self.generation += 1;
        let key = SourceKey {
            track: root.key.track,
            provider: AudioInput::Layer(layer),
            generation: self.generation,
        };
        let (separation, filter, stem) = match metadata.into() {
            ProcessingMetadata::Stem(m) => (None, None, Some(m)),
            ProcessingMetadata::Separation(m) => (Some(m), None, None),
            ProcessingMetadata::FrequencyFilter(m) => (None, Some(m), None),
        };
        let stage = SourceStage {
            key,
            name: layer.label(),
            separation,
            filter,
            stem,
        };
        Ok(Arc::new(SourceSnapshot::from_stage(
            source,
            stage,
            Some(input),
        )))
    }
}

#[cfg(test)]
#[path = "../../tests/processing/inputs/audio.rs"]
mod tests;
