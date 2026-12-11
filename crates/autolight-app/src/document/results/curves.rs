use super::descriptors::EventSeriesInput;
use crate::document::{
    layers::LayerKind,
    provenance::{
        audio::AudioInputProvenance, curves::CurveProducerSettings, events::EventSnapshot,
    },
    settings::descriptors::Settings,
};
use autolight_analysis::{
    beat_grid::BeatGrid,
    energy_detection::methods,
    signal_curve::SignalCurve,
    signal_descriptors::{BalanceConfig, DensityConfig},
};
use std::sync::{Arc, atomic::AtomicBool};

#[derive(Clone)]
pub struct CurveAnalysis {
    pub audio_input: Option<AudioInputProvenance>,
    pub curve: Arc<SignalCurve>,
    pub source: CurveSource,
}

#[derive(Clone)]
pub enum CurveSource {
    Strength {
        processor: &'static str,
        version: &'static str,
    },
    Energy(Energy),
    Density {
        events: EventSnapshot,
        config: DensityConfig,
        series: Arc<EventSeriesInput>,
    },
    Balance {
        features: Arc<methods::Profile>,
        config: BalanceConfig,
    },
}

#[derive(Clone)]
pub struct Energy {
    pub features: Arc<methods::Profile>,
    pub config: methods::Config,
    pub grid: Option<BeatGrid>,
}

impl CurveSource {
    pub fn kind(&self) -> LayerKind {
        match self {
            Self::Strength { .. } => LayerKind::OnsetStrength,
            Self::Energy(_) => LayerKind::Energy,
            Self::Density { .. } => LayerKind::Density,
            Self::Balance { .. } => LayerKind::FrequencyBalance,
        }
    }

    /// Project only the serializable stamp when a downstream input is captured.
    pub(crate) fn producer(&self) -> CurveProducerSettings {
        match self {
            Self::Strength { processor, version } => CurveProducerSettings::OnsetStrength {
                processor: (*processor).into(),
                version: (*version).into(),
            },
            Self::Energy(e) => CurveProducerSettings::Energy {
                config: e.config,
                grid: e.grid,
            },
            Self::Density { config, series, .. } => CurveProducerSettings::Descriptor {
                settings: Settings::Density(*config),
                events: Some(series.clone()),
            },
            Self::Balance { config, .. } => CurveProducerSettings::Descriptor {
                settings: Settings::Balance(*config),
                events: None,
            },
        }
    }
}

impl CurveAnalysis {
    pub fn strength(audio_input: Option<AudioInputProvenance>, curve: Arc<SignalCurve>) -> Self {
        Self {
            audio_input,
            curve,
            source: CurveSource::Strength {
                processor: LayerKind::OnsetStrength.processor(),
                version: autolight_analysis::onset_detection::VERSION,
            },
        }
    }

    pub fn energy(&self) -> Option<&Energy> {
        match &self.source {
            CurveSource::Energy(e) => Some(e),
            _ => None,
        }
    }

    pub fn features(&self) -> Option<&Arc<methods::Profile>> {
        match &self.source {
            CurveSource::Energy(Energy { features, .. })
            | CurveSource::Balance { features, .. } => Some(features),
            _ => None,
        }
    }

    pub fn descriptor_settings(&self) -> Option<Settings> {
        match &self.source {
            CurveSource::Density { config, .. } => Some(Settings::Density(*config)),
            CurveSource::Balance { config, .. } => Some(Settings::Balance(*config)),
            _ => None,
        }
    }

    pub fn from_features(
        features: Arc<methods::Profile>,
        config: methods::Config,
        grid: Option<BeatGrid>,
        cancel: &AtomicBool,
    ) -> Result<Self, String> {
        let curve = Arc::new(features.derive(config, grid, cancel)?);
        let grid = grid.filter(|_| config.aggregation != methods::Aggregation::Time);
        Ok(Self {
            audio_input: None,
            curve,
            source: CurveSource::Energy(Energy {
                config,
                grid,
                features,
            }),
        })
    }
}
