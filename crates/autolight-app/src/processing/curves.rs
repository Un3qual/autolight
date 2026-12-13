//! Numerical work shared by explicit scans and cached settings updates.
use crate::document::{
    provenance::events::EventSnapshot,
    results::{curves::CurveSource, descriptors::EventSeriesInput},
    settings::descriptors::Settings,
};
use autolight_analysis::{
    beat_grid::BeatGrid,
    energy_detection::methods,
    signal_curve::SignalCurve,
    signal_descriptors::{BalanceConfig, DensityConfig, density},
};
use std::sync::Arc;

pub use crate::document::results::curves::CurveAnalysis;
#[derive(Clone)]
pub enum Request {
    Strength(Arc<SignalCurve>),
    Energy {
        features: Arc<methods::Profile>,
        config: methods::Config,
        grid: Option<BeatGrid>,
    },
    Density {
        events: EventSnapshot,
        config: DensityConfig,
    },
    Balance {
        features: Arc<methods::Profile>,
        config: BalanceConfig,
    },
}
impl Request {
    pub fn description(&self) -> String {
        match self {
            Self::Strength(_) => "Spectral flux".into(),
            Self::Energy { config, .. } => config.description(),
            Self::Density { config, .. } => Settings::Density(*config).description(),
            Self::Balance { config, .. } => Settings::Balance(*config).description(),
        }
    }
    pub fn equivalent(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Strength(a), Self::Strength(b)) => Arc::ptr_eq(a, b),
            (
                Self::Energy {
                    features: a,
                    config: ca,
                    grid: ga,
                },
                Self::Energy {
                    features: b,
                    config: cb,
                    grid: gb,
                },
            ) => Arc::ptr_eq(a, b) && ca == cb && ga == gb,
            (
                Self::Density {
                    events: a,
                    config: ca,
                },
                Self::Density {
                    events: b,
                    config: cb,
                },
            ) => a.equivalent(b) && ca == cb,
            (
                Self::Balance {
                    features: a,
                    config: ca,
                },
                Self::Balance {
                    features: b,
                    config: cb,
                },
            ) => Arc::ptr_eq(a, b) && ca == cb,
            _ => false,
        }
    }
    pub fn derive(
        &self,
        input: &crate::document::provenance::audio::InputSnapshot,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<CurveAnalysis, String> {
        let mut output = match self {
            Self::Strength(curve) => CurveAnalysis::strength(None, curve.clone()),
            Self::Energy {
                features,
                config,
                grid,
            } => CurveAnalysis::from_features(features.clone(), *config, *grid, cancel)?,
            Self::Density { events, config } => CurveAnalysis {
                audio_input: None,
                curve: Arc::new(density(
                    events.parent.events.times(),
                    input.audio.source.duration_seconds(),
                    *config,
                    cancel,
                )?),
                source: CurveSource::Density {
                    events: events.clone(),
                    config: *config,
                    series: Arc::new(EventSeriesInput::new(events)),
                },
            },
            Self::Balance { features, config } => CurveAnalysis {
                audio_input: None,
                curve: Arc::new(features.balance(*config, cancel)?),
                source: CurveSource::Balance {
                    features: features.clone(),
                    config: *config,
                },
            },
        };
        output.audio_input = Some(input.provenance());
        Ok(output)
    }
}
