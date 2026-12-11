use super::{Layer, LayerId, LayerKind};
use crate::document::{
    appearance::AudioAppearance,
    cues::CueColor,
    settings::{Settings, descriptors as signal_descriptors, events::Config},
};
use autolight_analysis::{
    energy_detection::methods, event_detection::DetectorSettings, section_detection::dsp,
};
#[derive(Clone)]
pub struct Record {
    pub result_edit: u64,
    pub computation: std::sync::Arc<crate::document::results::Computation>,
    pub cues: Option<Box<crate::document::cues::CueEditor>>,
    pub header: Layer,
    pub settings: Settings,
    pub audio: Option<AudioAppearance>,
    pub name: Option<String>,
    pub label: String,
    pub label_color: CueColor,
}
impl std::fmt::Debug for Record {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.header.fmt(f)
    }
}
impl PartialEq for Record {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.cues == other.cues
            && self.result_edit == other.result_edit
            && self.header == other.header
            && self.settings == other.settings
            && self.audio == other.audio
            && self.name == other.name
            && self.label == other.label
            && self.label_color == other.label_color
    }
}
impl Record {
    pub fn new(header: Layer) -> Self {
        Self {
            cues: (header.id.kind() == LayerKind::Annotations).then(Default::default),
            result_edit: 0,
            computation: std::sync::Arc::new(crate::document::results::Computation::new(
                header.id.kind(),
            )),
            settings: Settings::new(header.id, header.parent),
            audio: header.id.kind().is_audio().then(AudioAppearance::default),
            name: None,
            label: String::new(),
            label_color: CueColor::Slate,
            header,
        }
    }
}
impl std::ops::Deref for Record {
    type Target = Layer;
    fn deref(&self) -> &Layer {
        &self.header
    }
}
impl super::Layers {
    pub fn record(&self, id: LayerId) -> Option<&Record> {
        self.items.iter().find(|l| l.id == id)
    }
    pub(super) fn record_mut(&mut self, id: LayerId) -> Option<&mut Record> {
        self.items.iter_mut().find(|l| l.id == id)
    }
    pub fn energy(&self, id: LayerId) -> Option<&methods::Config> {
        match &self.record(id)?.settings {
            Settings::Energy(c) => Some(c),
            _ => None,
        }
    }
    pub fn detector(&self, id: LayerId) -> Option<&Config> {
        match &self.record(id)?.settings {
            Settings::Detector(c) => Some(c),
            _ => None,
        }
    }
    pub fn descriptor(&self, id: LayerId) -> Option<signal_descriptors::Settings> {
        match self.record(id)?.settings {
            Settings::Descriptor(c) => Some(c),
            _ => None,
        }
    }
    pub fn eq(&self, id: LayerId) -> Option<&autolight_audio::eq::settings::EqSettings> {
        match &self.record(id)?.settings {
            Settings::Eq(c) => Some(c),
            _ => None,
        }
    }
    pub fn separation(&self, id: LayerId) -> Option<autolight_analysis::hpss::Settings> {
        match self.record(id)?.settings {
            Settings::Separation(c) => Some(c),
            _ => None,
        }
    }
    pub fn stem(&self, id: LayerId) -> Option<&autolight_models::stem_separation::Settings> {
        match &self.record(id)?.settings {
            Settings::Stem(c) => Some(c),
            _ => None,
        }
    }
    pub fn set_eq(&mut self, id: LayerId, c: autolight_audio::eq::settings::EqSettings) {
        self.record_mut(id).expect("installed EQ").settings = Settings::Eq(c);
    }
    pub fn set_stem(&mut self, id: LayerId, c: autolight_models::stem_separation::Settings) {
        self.record_mut(id).expect("installed stem").settings = Settings::Stem(c);
    }

    pub fn appearance(&self, id: LayerId) -> Option<&AudioAppearance> {
        self.record(id)?.audio.as_ref()
    }
    pub fn appearances(&self) -> impl Iterator<Item = (LayerId, &AudioAppearance)> {
        self.items
            .iter()
            .filter_map(|r| r.audio.as_ref().map(|a| (r.id, a)))
    }

    pub fn cue(&self, id: LayerId) -> Option<&crate::document::cues::CueEditor> {
        self.record(id)?.cues.as_deref()
    }
    pub fn cue_mut(&mut self, id: LayerId) -> Option<&mut crate::document::cues::CueEditor> {
        self.record_mut(id)?.cues.as_deref_mut()
    }
    pub fn cue_layers(&self) -> impl Iterator<Item = (LayerId, &crate::document::cues::CueEditor)> {
        self.items
            .iter()
            .filter_map(|r| r.cues.as_deref().map(|c| (r.id, c)))
    }
    pub fn cue_layers_mut(
        &mut self,
    ) -> impl Iterator<Item = (LayerId, &mut crate::document::cues::CueEditor)> {
        self.items
            .iter_mut()
            .filter_map(|r| r.cues.as_deref_mut().map(|c| (r.header.id, c)))
    }
}

macro_rules! effective_accessor {
    ($name:ident, $variant:ident, $ty:ty, $missing:literal) => {
        impl super::Layers {
            pub fn $name(&self, id: LayerId) -> Result<$ty, String> {
                match self.record(id).ok_or($missing)?.settings.effective()? {
                    Settings::$variant(c) => Ok(c),
                    _ => Err($missing.into()),
                }
            }
        }
    };
}
effective_accessor!(
    energy_config,
    Energy,
    methods::Config,
    "Missing energy settings"
);
effective_accessor!(
    detector_settings,
    Detector,
    DetectorSettings,
    "Missing detector settings"
);
effective_accessor!(
    descriptor_settings,
    Descriptor,
    signal_descriptors::Settings,
    "Missing descriptor settings"
);
effective_accessor!(
    section_settings,
    Sections,
    dsp::Settings,
    "Missing section settings"
);

impl super::Layers {
    pub fn annotation_target(&self) -> Option<LayerId> {
        self.annotation_layer
            .filter(|id| self.cue(*id).is_some())
            .or_else(|| {
                self.cue_layers()
                    .map(|(id, _)| id)
                    .min_by_key(|id| id.key())
            })
    }
    pub fn activate_annotation_layer(&mut self, id: LayerId) {
        if self.cue(id).is_some() {
            self.annotation_layer = Some(id);
        }
    }
    pub fn active_cues(&self) -> Option<&crate::document::cues::CueEditor> {
        self.cue(self.annotation_target()?)
    }
    pub fn active_cues_mut(&mut self) -> Option<&mut crate::document::cues::CueEditor> {
        self.cue_mut(self.annotation_target()?)
    }
}

#[cfg(any(test, feature = "test-support"))]
#[path = "../../tests/support/document.rs"]
mod fixtures;

use std::sync::Arc;

impl super::Layers {
    pub(crate) fn computation_mut(
        &mut self,
        id: LayerId,
    ) -> Option<&mut crate::document::results::Computation> {
        Some(Arc::make_mut(&mut self.record_mut(id)?.computation))
    }
    pub(crate) fn replace_computation(
        &mut self,
        id: LayerId,
        node: Arc<crate::document::results::Computation>,
    ) {
        self.record_mut(id).expect("installed layer").computation = node;
    }
    pub fn reset_computations(&mut self) {
        for record in &mut self.items {
            record.computation =
                Arc::new(crate::document::results::Computation::new(record.id.kind()));
        }
    }
    pub(crate) fn refresh_completed_from(&mut self, current: &Self) {
        // History has already established equality of the ordered authored records.
        debug_assert_eq!(self.items.len(), current.items.len());
        for (record, current) in self.items.iter_mut().zip(&current.items) {
            debug_assert_eq!(record.id, current.id);
            record.computation = current.computation.clone();
        }
    }
    pub fn mark_result_edited(&mut self, id: LayerId) {
        if let Some(record) = self.record_mut(id) {
            record.result_edit = record.result_edit.wrapping_add(1);
        }
    }
}

impl super::Layers {
    /// Withdraw a provider as a current input while preserving its retained output.
    pub fn make_source_unavailable(&mut self, id: LayerId) {
        if id.kind() == LayerKind::Audio {
            return;
        }
        if let Some(node) = self.computation_mut(id) {
            node.available = false;
        }
    }
}
