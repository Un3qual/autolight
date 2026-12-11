use crate::document::{
    provenance::{audio::AudioInputProvenance, curves::CurveProducerSettings},
    results::descriptors::Basis,
};
use autolight_analysis::signal_curve::SignalCurve;
use std::sync::Arc;
#[derive(Clone)]
pub struct CurveAnalysis {
    pub audio_input: Option<AudioInputProvenance>,
    pub producer: CurveProducerSettings,
    pub curve: Arc<SignalCurve>,
    pub basis: Basis,
}
impl CurveAnalysis {
    pub(crate) fn matches_layer(&self, kind: crate::layers::LayerKind) -> bool {
        use crate::{document::settings::descriptors::Settings, layers::LayerKind};
        use CurveProducerSettings as Producer;
        matches!(
            (kind, &self.producer, &self.basis),
            (LayerKind::Energy, Producer::Energy { .. }, Basis::Audio(_))
                | (
                    LayerKind::OnsetStrength,
                    Producer::OnsetStrength { .. },
                    Basis::Strength
                )
                | (
                    LayerKind::Density,
                    Producer::Descriptor {
                        settings: Settings::Density(_),
                        events: Some(_)
                    },
                    Basis::Density(_)
                )
                | (
                    LayerKind::FrequencyBalance,
                    Producer::Descriptor {
                        settings: Settings::Balance(_),
                        events: None
                    },
                    Basis::Audio(_)
                )
        )
    }
    pub fn strength(audio_input: Option<AudioInputProvenance>, curve: Arc<SignalCurve>) -> Self {
        Self {
            audio_input,
            curve,
            basis: Basis::Strength,
            producer: CurveProducerSettings::OnsetStrength {
                processor: crate::document::layers::LayerKind::OnsetStrength
                    .processor()
                    .into(),
                version: autolight_analysis::onset_detection::VERSION.into(),
            },
        }
    }
    pub fn config(&self) -> autolight_analysis::energy_detection::methods::Config {
        let CurveProducerSettings::Energy { config, .. } = self.producer else {
            unreachable!("energy result")
        };
        config
    }
    pub fn applied_grid(&self) -> Option<autolight_analysis::beat_grid::BeatGrid> {
        let CurveProducerSettings::Energy { grid, .. } = self.producer else {
            unreachable!("energy result")
        };
        grid
    }
    pub fn features(&self) -> &Arc<autolight_analysis::energy_detection::methods::Profile> {
        let Basis::Audio(features) = &self.basis else {
            unreachable!("audio features")
        };
        features
    }
    pub fn settings(&self) -> crate::document::settings::descriptors::Settings {
        let CurveProducerSettings::Descriptor { settings, .. } = self.producer else {
            unreachable!("descriptor result")
        };
        settings
    }
    pub fn from_features(
        features: Arc<autolight_analysis::energy_detection::methods::Profile>,
        config: autolight_analysis::energy_detection::methods::Config,
        grid: Option<autolight_analysis::beat_grid::BeatGrid>,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<Self, String> {
        let curve = Arc::new(features.derive(config, grid, cancel)?);
        let grid = grid.filter(|_| {
            config.aggregation != autolight_analysis::energy_detection::methods::Aggregation::Time
        });
        Ok(Self {
            audio_input: None,
            curve,
            producer: CurveProducerSettings::Energy { config, grid },
            basis: Basis::Audio(features),
        })
    }
}
