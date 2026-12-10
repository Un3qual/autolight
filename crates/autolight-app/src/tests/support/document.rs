//! Test-fixture construction only; these mutable shortcuts do not exist in production.
use crate::document::{
    layers::{LayerId, Layers, Record},
    settings::{Settings, descriptors as signal_descriptors},
};
use autolight_analysis::{energy_detection::methods, section_detection::dsp};
impl Layers {
    pub fn sections(&self, id: LayerId) -> Option<dsp::Settings> {
        match self.record(id)?.settings {
            Settings::Sections(c) => Some(c),
            _ => None,
        }
    }

    pub fn energy_mut(&mut self, id: LayerId) -> Option<&mut methods::Config> {
        match &mut self.record_mut(id)?.settings {
            Settings::Energy(c) => Some(c),
            _ => None,
        }
    }
    pub fn sections_mut(&mut self, id: LayerId) -> Option<&mut dsp::Settings> {
        match &mut self.record_mut(id)?.settings {
            Settings::Sections(c) => Some(c),
            _ => None,
        }
    }
    pub fn descriptor_mut(&mut self, id: LayerId) -> Option<&mut signal_descriptors::Settings> {
        match &mut self.record_mut(id)?.settings {
            Settings::Descriptor(c) => Some(c),
            _ => None,
        }
    }
    pub fn eq_mut(
        &mut self,
        id: LayerId,
    ) -> Option<&mut autolight_audio::eq::settings::EqSettings> {
        match &mut self.record_mut(id)?.settings {
            Settings::Eq(c) => Some(c),
            _ => None,
        }
    }
}

impl Layers {
    pub fn test_record_mut(&mut self, id: LayerId) -> Option<&mut Record> {
        self.record_mut(id)
    }
    pub fn test_records_mut(&mut self) -> &mut Vec<Record> {
        &mut self.items
    }
    pub fn appearance_mut(
        &mut self,
        id: LayerId,
    ) -> Option<&mut crate::document::appearance::AudioAppearance> {
        self.record_mut(id)?.audio.as_mut()
    }
    pub fn detector_mut(
        &mut self,
        id: LayerId,
    ) -> Option<&mut crate::document::settings::events::Config> {
        match &mut self.record_mut(id)?.settings {
            Settings::Detector(c) => Some(c),
            _ => None,
        }
    }
}

impl crate::layers::Layers {
    pub fn offset(&self, id: LayerId) -> Option<f32> {
        match self.record(id)?.settings {
            crate::document::settings::Settings::Beat { offset_ms } => Some(offset_ms),
            _ => None,
        }
    }
}
