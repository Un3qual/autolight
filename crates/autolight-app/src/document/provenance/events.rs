use crate::document::{
    layers::{InputBinding, LayerId},
    provenance::audio::AudioInputProvenance,
    results::events::EventAnalysis,
};
use autolight_analysis::event_detection::DetectorSettings;
use std::sync::Arc;
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EventInput {
    pub binding: InputBinding,
    pub parent: LayerId,
    pub parent_binding: InputBinding,
    pub parent_run: u64,
    pub parent_settings: DetectorSettings,
    pub audio_input: AudioInputProvenance,
}
#[derive(Clone, Debug)]
pub struct EventSnapshot {
    pub input: Arc<EventInput>,
    pub parent: Arc<EventAnalysis>,
}
impl EventSnapshot {
    pub fn equivalent(&self, other: &Self) -> bool {
        self.input == other.input && Arc::ptr_eq(&self.parent, &other.parent)
    }
}
