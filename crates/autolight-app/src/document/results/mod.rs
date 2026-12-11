//! Immutable completed data and canonical handles; no running jobs or Workspace policy.
pub mod beats;
pub mod curves;
pub mod descriptors;
pub mod events;
pub mod origin;
mod review;
pub mod sections;
use crate::document::{
    layers::{LayerId, LayerKind},
    provenance::audio::{AudioInputProvenance, SourceSnapshot},
};
use autolight_models::stem_separation::CompletedOperation;
use curves::CurveAnalysis as EnergyAnalysis;
use curves::CurveAnalysis as OnsetAnalysis;
use events::EventAnalysis;
use sections::SectionAnalysis;
use std::sync::Arc;
pub struct Completed<T> {
    pub output: Option<Arc<T>>,
    pub run: u64,
}
impl<T> Clone for Completed<T> {
    fn clone(&self) -> Self {
        Self {
            output: self.output.clone(),
            run: self.run,
        }
    }
}
impl<T> Default for Completed<T> {
    fn default() -> Self {
        Self {
            output: None,
            run: 0,
        }
    }
}
impl<T> Completed<T> {
    pub fn publish(&mut self, output: Option<T>) -> bool {
        if let Some(output) = output {
            self.output = Some(Arc::new(output));
            self.run += 1;
            true
        } else {
            false
        }
    }
}
/// Immutable result node retained by the live document, workers, and history.
#[derive(Clone)]
pub struct Computation {
    pub data: ResultData,
    pub available: bool,
    pub origin: Option<Arc<crate::document::results::origin::Origin>>,
}
impl Computation {
    pub fn new(kind: LayerKind) -> Self {
        Self {
            data: ResultData::new(kind),
            available: true,
            origin: None,
        }
    }
}
impl std::ops::Deref for Computation {
    type Target = ResultData;
    fn deref(&self) -> &Self::Target {
        &self.data
    }
}
#[derive(Clone, Default)]
pub struct AudioResult {
    /// Retained audio output and its publication revision; running work lives in `Jobs`.
    pub completed: Completed<SourceSnapshot>,
    pub set: Option<CompletedOperation>,
}
impl std::ops::Deref for AudioResult {
    type Target = Completed<SourceSnapshot>;
    fn deref(&self) -> &Self::Target {
        &self.completed
    }
}
#[derive(Clone)]
pub enum ResultData {
    None,
    Beats(crate::document::results::beats::AnalysisState),
    Curve(Completed<crate::document::results::curves::CurveAnalysis>),
    Events(Completed<EventAnalysis>),
    Sections(Completed<SectionAnalysis>),
    Audio(AudioResult),
}
impl ResultData {
    pub fn new(kind: LayerKind) -> Self {
        match kind {
            LayerKind::Beats | LayerKind::Downbeats => Self::Beats(Default::default()),
            LayerKind::OnsetStrength => Self::Curve(Default::default()),
            LayerKind::Density | LayerKind::FrequencyBalance => Self::Curve(Default::default()),
            LayerKind::Energy => Self::Curve(Default::default()),
            LayerKind::Sections => Self::Sections(Default::default()),
            kind if kind.is_event_processor() => Self::Events(Default::default()),
            kind if kind.is_audio() && kind != LayerKind::Audio => Self::Audio(Default::default()),
            _ => Self::None,
        }
    }
    pub fn has_output(&self) -> bool {
        match self {
            Self::Beats(s) => s.output.is_some(),
            Self::Curve(s) => s.output.is_some(),
            Self::Events(s) => s.output.is_some(),
            Self::Sections(s) => s.output.is_some(),
            Self::Audio(s) => s.output.is_some(),
            Self::None => false,
        }
    }
    pub fn matches_recipe(
        &self,
        id: LayerId,
        recipe: &crate::document::results::origin::Recipe,
    ) -> bool {
        use crate::document::{provenance::audio::AudioInput, settings::Settings};
        if let Self::Audio(a) = self
            && a.output
                .as_ref()
                .is_none_or(|o| o.key.provider != AudioInput::Layer(id))
        {
            return false;
        }
        match (self, &recipe.settings) {
            (Self::Beats(s), Settings::Beat { offset_ms }) => {
                s.output.is_some() && s.offset_seconds == f64::from(*offset_ms) / 1000.0
            }
            (Self::Curve(s), Settings::None) => id.kind() == LayerKind::OnsetStrength && s.output.is_some(),
            (Self::Curve(s), Settings::Descriptor(c)) => {
                s.output.as_ref().is_some_and(|o| matches!(&o.producer, crate::document::provenance::curves::CurveProducerSettings::Descriptor { settings, .. } if settings == c))
            }
            (Self::Curve(s), Settings::Energy(c)) => s
                .output
                .as_ref()
                .is_some_and(|o| matches!(&o.producer, crate::document::provenance::curves::CurveProducerSettings::Energy { config, grid } if config == c && *grid == recipe.grid)),
            (Self::Events(s), Settings::Detector(c)) => s
                .output
                .as_ref()
                .is_some_and(|o| *c == o.settings),
            (Self::Sections(s), Settings::Sections(c)) => {
                s.output.as_ref().is_some_and(|o| o.settings == *c)
            }
            (Self::Audio(s), Settings::Eq(c)) => s
                .output
                .as_ref()
                .and_then(|o| o.filter.as_ref())
                .is_some_and(|m| {
                    m.settings == *c && m.version == autolight_audio::eq::settings::VERSION
                }),
            (Self::Audio(s), Settings::Stem(c)) => s
                .output
                .as_ref()
                .and_then(|o| o.stem.as_ref())
                .is_some_and(|m| {
                    m.settings == *c
                        && m.adapter_version == autolight_models::stem_separation::ADAPTER_VERSION
                }),
            (Self::Audio(s), Settings::Separation(c)) => s
                .output
                .as_ref()
                .and_then(|o| o.separation.as_ref())
                .is_some_and(|m| m.settings == *c && Some(m.component) == id.kind().component()),
            _ => false,
        }
    }
    pub(crate) fn applied_input(&self) -> Option<&AudioInputProvenance> {
        match self {
            Self::Beats(s) => s.output.as_ref()?.audio_input.as_ref(),
            Self::Curve(s) => s.output.as_ref()?.audio_input.as_ref(),
            Self::Events(s) => Some(s.output.as_ref()?.audio_input()),
            Self::Sections(s) => s.output.as_ref()?.audio_input.as_ref(),
            Self::Audio(s) => s.output.as_ref()?.applied_input.as_ref(),
            Self::None => None,
        }
    }
}

macro_rules! result_accessors {
    ($read:ident, $(#[$write_attr:meta])* $vis:vis $write:ident, $variant:ident, $ty:ty, $id:ident, $matches:expr $(; $(#[$attr:meta])* $iter:ident)?) => {
        impl crate::document::layers::Layers {
            pub fn $read(&self, $id: &LayerId) -> Option<&$ty> {
                if !$matches {
                    return None;
                }
                match &self.record(*$id)?.computation.data {
                    ResultData::$variant(result) => Some(result),
                    _ => None,
                }
            }
            $(#[$write_attr])*
            $vis fn $write(&mut self, $id: &LayerId) -> Option<&mut $ty> {
                if !$matches {
                    return None;
                }
                match &mut self.computation_mut(*$id)?.data {
                    ResultData::$variant(result) => Some(result),
                    _ => None,
                }
            }
            $(
            $(#[$attr])*
            pub fn $iter(&self) -> impl Iterator<Item = (&LayerId, &$ty)> {
                self.records().iter().filter_map(|r| {
                    let $id = &r.header.id;
                    if !$matches {
                        return None;
                    }
                    match &r.computation.data {
                        ResultData::$variant(result) => Some(($id, result)),
                        _ => None,
                    }
                })
            }
            )?
        }
    };
}
result_accessors!(
    energy_result,
    #[cfg(any(test, feature = "test-support"))] pub energy_result_mut,
    Curve,
    Completed<EnergyAnalysis>,
    id,
    id.kind() == LayerKind::Energy; #[cfg(any(test, feature = "test-support"))] energy_results
);
result_accessors!(
    onset_strength_result,
    #[cfg(any(test, feature = "test-support"))] pub onset_strength_result_mut,
    Curve,
    Completed<OnsetAnalysis>,
    id,
    id.kind() == LayerKind::OnsetStrength; onset_strength_results
);
result_accessors!(
    events_result,
    pub events_result_mut,
    Events,
    Completed<EventAnalysis>,
    id,
    id.kind().is_event_processor(); #[cfg(any(test, feature = "test-support"))] events_results
);
result_accessors!(
    sections_result,
    pub sections_result_mut,
    Sections,
    Completed<SectionAnalysis>,
    id,
    id.kind() == LayerKind::Sections; sections_results
);
result_accessors!(
    descriptors_result,
    pub(crate) descriptors_result_mut,
    Curve,
    Completed<crate::document::results::curves::CurveAnalysis>,
    id,
    id.kind().is_descriptor()
);
result_accessors!(
    analysis_result,
    pub analysis_result_mut,
    Beats,
    crate::document::results::beats::AnalysisState,
    id,
    matches!(id.kind(), LayerKind::Beats | LayerKind::Downbeats); analysis_results
);
result_accessors!(
    hpss_result,
    #[cfg(any(test, feature = "test-support"))] pub hpss_result_mut,
    Audio,
    AudioResult,
    id,
    id.kind().component().is_some(); #[cfg(any(test, feature = "test-support"))] hpss_results
);
result_accessors!(
    stems_result,
    pub stems_result_mut,
    Audio,
    AudioResult,
    id,
    id.kind() == LayerKind::Stem; stems_results
);
result_accessors!(
    filters_result,
    pub filters_result_mut,
    Audio,
    AudioResult,
    id,
    id.kind() == LayerKind::FrequencyFilter; #[cfg(any(test, feature = "test-support"))] filters_results
);

result_accessors!(curve_result, pub(crate) curve_result_mut, Curve, crate::document::results::Completed<crate::document::results::curves::CurveAnalysis>, id, id.kind().output_type() == crate::document::layers::SignalType::Curve; curve_results);
