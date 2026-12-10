//! Completed curves share one frozen producer stamp and optional numerical basis.
use crate::document::results::descriptors::Basis;
use autolight_analysis::signal_curve::SignalCurve;
use std::sync::Arc;

pub use crate::document::results::curves::CurveAnalysis;
/// Numerical curve work shared by explicit scans and cached settings updates.
#[derive(Clone)]
pub enum Request {
    Strength(Arc<SignalCurve>),
    Energy {
        features: Arc<autolight_analysis::energy_detection::methods::Profile>,
        config: autolight_analysis::energy_detection::methods::Config,
        grid: Option<autolight_analysis::beat_grid::BeatGrid>,
    },
    Descriptor {
        basis: Basis,
        settings: crate::document::settings::descriptors::Settings,
    },
}
impl Request {
    pub fn description(&self) -> String {
        match self {
            Self::Strength(_) => "Spectral flux".into(),
            Self::Energy { config, .. } => config.description(),
            Self::Descriptor { settings, .. } => settings.description(),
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
                Self::Descriptor {
                    basis: a,
                    settings: sa,
                },
                Self::Descriptor {
                    basis: b,
                    settings: sb,
                },
            ) => a.equivalent(b) && sa == sb,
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
            Self::Descriptor { basis, settings } => {
                return basis.derive(
                    *settings,
                    input.provenance(),
                    input.audio.source.duration_seconds(),
                    cancel,
                );
            }
        };
        output.audio_input = Some(input.provenance());
        Ok(output)
    }
}
