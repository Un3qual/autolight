//! Authored drafts and canonical active execution settings. Projection never edits the draft.
pub mod descriptors;
pub mod events;
use crate::document::layers::{LayerId, LayerKind};
use autolight_analysis::{
    energy_detection::methods, event_detection::DetectorSettings, section_detection::dsp,
};
use descriptors as signal_descriptors;
use events::Config;
#[derive(Clone, Debug, PartialEq)]
pub enum Settings<D = Config> {
    None,
    Energy(methods::Config),
    Detector(D),
    Descriptor(signal_descriptors::Settings),
    Sections(dsp::Settings),
    Beat { offset_ms: f32 },
    Separation(autolight_analysis::hpss::Settings),
    Stem(autolight_models::stem_separation::Settings),
    Eq(autolight_audio::eq::settings::EqSettings),
}
impl Settings {
    /// Execution values omit inactive detector controls; authored drafts remain intact.
    pub fn effective(&self) -> Result<Settings<DetectorSettings>, String> {
        Ok(match self {
            Self::None => Settings::None,
            Self::Energy(c) => Settings::Energy(c.resolve_for_execution()?),
            Self::Detector(c) => Settings::Detector(c.settings()?),
            Self::Descriptor(c) => Settings::Descriptor(match *c {
                signal_descriptors::Settings::Density(c) => {
                    signal_descriptors::Settings::Density(c.validate()?)
                }
                signal_descriptors::Settings::Balance(c) => {
                    signal_descriptors::Settings::Balance(c.validate()?)
                }
            }),
            Self::Sections(c) => Settings::Sections(c.resolve_for_execution()?),
            Self::Beat { offset_ms } => Settings::Beat {
                offset_ms: *offset_ms,
            },
            Self::Separation(c) => Settings::Separation(*c),
            Self::Stem(c) => Settings::Stem(c.clone()),
            Self::Eq(c) => Settings::Eq(c.clone()),
        })
    }
    pub(crate) fn new(id: LayerId, parent: Option<LayerId>) -> Self {
        match id.kind() {
            LayerKind::Energy => Self::Energy(Default::default()),
            LayerKind::Density => {
                Self::Descriptor(signal_descriptors::Settings::Density(Default::default()))
            }
            LayerKind::FrequencyBalance => {
                Self::Descriptor(signal_descriptors::Settings::Balance(Default::default()))
            }
            LayerKind::Sections => Self::Sections(Default::default()),
            LayerKind::Beats | LayerKind::Downbeats => Self::Beat { offset_ms: 0.0 },
            LayerKind::Harmonic | LayerKind::Percussive => Self::Separation(Default::default()),
            LayerKind::Stem => Self::Stem(Default::default()),
            LayerKind::FrequencyFilter => Self::Eq(Default::default()),
            kind if kind.is_event_processor() => Self::Detector(Config::new(match kind {
                LayerKind::Events
                    if parent.is_some_and(|p| p.kind() == LayerKind::OnsetStrength) =>
                {
                    DetectorSettings::AdaptivePeaks(Default::default())
                }
                LayerKind::Changes => DetectorSettings::Changes(Default::default()),
                LayerKind::Regions => DetectorSettings::Regions(Default::default()),
                LayerKind::BeatFilter => DetectorSettings::BeatFilter(Default::default()),
                LayerKind::RegionFilter => DetectorSettings::RegionFilter(Default::default()),
                _ => Default::default(),
            })),
            _ => Self::None,
        }
    }
}

impl Settings {
    pub fn constrain(&mut self) {
        if let Self::Detector(c) = self {
            let spacing = c.detector.spacing_range();
            c.spacing = c.spacing.clamp(*spacing.start(), *spacing.end());
            c.rearm = c.rearm.clamp(
                0.0,
                autolight_analysis::event_detection::CrossingSettings::maximum_rearm(c.threshold),
            );
            let range = c.region_mode.exit_range(c.entry);
            c.exit = c.exit.clamp(*range.start(), *range.end());
        }
    }
}

#[cfg(test)]
#[path = "../../tests/document/settings.rs"]
mod tests;
