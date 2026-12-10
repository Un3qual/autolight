use crate::document::{
    layers::{InputBinding, LayerId},
    provenance::curves::CurveInput,
    results::events::EventAnalysis,
};
use autolight_analysis::event_detection::RegionSettings;
use std::sync::Arc;
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RegionInput {
    pub layer: LayerId,
    pub binding: InputBinding,
    pub run: u64,
    pub settings: RegionSettings,
    pub curve: Arc<CurveInput>,
}
#[derive(Clone, Debug)]
pub struct RegionSnapshot {
    pub input: Arc<RegionInput>,
    pub output: Arc<EventAnalysis>,
}
impl RegionSnapshot {
    pub fn equivalent(&self, other: &Self) -> bool {
        self.input == other.input && Arc::ptr_eq(&self.output, &other.output)
    }
}
