use crate::document::layers::{InputBinding, LayerId};
use autolight_analysis::hpss::{Component, Settings};
use autolight_audio::source::WaveformSource;
use std::sync::Arc;
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, Default,
)]
pub enum AudioInput {
    #[default]
    Original,
    Layer(LayerId),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SourceKey {
    pub track: u64,
    pub provider: AudioInput,
    pub generation: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SeparationMetadata {
    pub component: Component,
    pub settings: Settings,
    pub version: String,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FilterMetadata {
    pub settings: autolight_audio::eq::settings::EqSettings,
    pub version: String,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StemMetadata {
    pub settings: autolight_models::stem_separation::Settings,
    pub model_id: String,
    pub checkpoint_sha256: String,
    pub artifact_sha256: String,
    pub adapter_version: String,
    pub runtime: String,
}
impl From<StemMetadata> for ProcessingMetadata {
    fn from(value: StemMetadata) -> Self {
        Self::Stem(value)
    }
}
pub enum ProcessingMetadata {
    Stem(StemMetadata),
    Separation(SeparationMetadata),
    FrequencyFilter(FilterMetadata),
}
impl From<SeparationMetadata> for ProcessingMetadata {
    fn from(value: SeparationMetadata) -> Self {
        Self::Separation(value)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourceStage {
    pub key: SourceKey,
    pub name: String,
    pub separation: Option<SeparationMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<FilterMetadata>,
    pub stem: Option<StemMetadata>,
}
#[derive(Clone, Debug)]
pub struct InputSnapshot {
    pub binding: InputBinding,
    pub audio: Arc<SourceSnapshot>,
}
impl InputSnapshot {
    pub fn provenance(&self) -> AudioInputProvenance {
        AudioInputProvenance {
            binding: Some(self.binding),
            ..self.audio.provenance()
        }
    }
}
#[derive(Clone, Debug)]
pub struct SourceSnapshot {
    pub key: SourceKey,
    pub name: String,
    pub source: Arc<WaveformSource>,
    pub separation: Option<SeparationMetadata>,
    pub filter: Option<FilterMetadata>,
    pub stem: Option<StemMetadata>,
    pub lineage: Arc<[SourceStage]>,
    pub applied_input: Option<AudioInputProvenance>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AudioInputProvenance {
    pub key: SourceKey,
    pub name: String,
    pub separation: Option<SeparationMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<FilterMetadata>,
    pub stem: Option<StemMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding: Option<InputBinding>,
    #[serde(default, skip_serializing_if = "<[SourceStage]>::is_empty")]
    pub lineage: Arc<[SourceStage]>,
}
impl SourceSnapshot {
    pub(crate) fn from_stage(
        source: Arc<WaveformSource>,
        stage: SourceStage,
        input: Option<&InputSnapshot>,
    ) -> Self {
        let previous = input.map_or(&[][..], |i| i.audio.lineage.as_ref());
        let mut lineage = Vec::with_capacity(previous.len() + 1);
        lineage.extend_from_slice(previous);
        lineage.push(stage.clone());
        Self {
            source,
            key: stage.key,
            name: stage.name,
            separation: stage.separation,
            filter: stage.filter,
            stem: stage.stem,
            lineage: lineage.into(),
            applied_input: input.map(InputSnapshot::provenance),
        }
    }

    pub fn provenance(&self) -> AudioInputProvenance {
        AudioInputProvenance {
            key: self.key,
            name: self.name.clone(),
            separation: self.separation.clone(),
            filter: self.filter.clone(),
            stem: self.stem.clone(),
            binding: None,
            lineage: self.lineage.clone(),
        }
    }
}
impl AudioInputProvenance {
    pub fn description(&self) -> String {
        let stage = |name: &str,
                     separation: Option<&SeparationMetadata>,
                     filter: Option<&FilterMetadata>,
                     stem: Option<&StemMetadata>| {
            if let Some(s) = stem {
                return format!(
                    "{name} ({} · {}; {})",
                    s.settings.model.name(),
                    s.settings.stem,
                    s.adapter_version
                );
            }
            if let Some(f) = filter {
                return format!(
                    "{name} ({} EQ bands; {})",
                    f.settings.bands.iter().filter(|b| b.enabled).count(),
                    f.version
                );
            }
            separation.map_or_else(
                || name.to_owned(),
                |s| {
                    format!(
                        "{name} ({}; time {:?}, frequency {:?})",
                        s.version, s.settings.time, s.settings.frequency
                    )
                },
            )
        };
        if self.lineage.is_empty() {
            stage(
                &self.name,
                self.separation.as_ref(),
                self.filter.as_ref(),
                self.stem.as_ref(),
            )
        } else {
            self.lineage
                .iter()
                .map(|s| {
                    stage(
                        &s.name,
                        s.separation.as_ref(),
                        s.filter.as_ref(),
                        s.stem.as_ref(),
                    )
                })
                .collect::<Vec<_>>()
                .join(" → ")
        }
    }
}
