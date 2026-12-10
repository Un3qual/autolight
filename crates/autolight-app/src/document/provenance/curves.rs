use crate::document::{
    layers::{InputBinding, LayerId},
    provenance::audio::AudioInputProvenance,
};
use autolight_analysis::{
    beat_grid::BeatGrid, energy_detection::methods, signal_curve::SignalCurve,
};
use std::{borrow::Cow, sync::Arc};
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CurveProducerSettings {
    Descriptor {
        settings: crate::document::settings::descriptors::Settings,
        events: Option<Arc<crate::document::results::descriptors::EventSeriesInput>>,
    },
    OnsetStrength {
        processor: Cow<'static, str>,
        version: Cow<'static, str>,
    },
    Energy {
        config: methods::Config,
        grid: Option<BeatGrid>,
    },
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CurveInput {
    pub binding: InputBinding,
    pub parent: LayerId,
    pub parent_binding: InputBinding,
    pub parent_run: u64,
    pub audio_input: AudioInputProvenance,
    pub producer: CurveProducerSettings,
}
#[derive(Clone)]
pub struct CurveSnapshot {
    pub input: Arc<CurveInput>,
    pub curve: Arc<SignalCurve>,
}
