//! Authored cue data/editing, gestures and frozen acceptance identity; no native UI state.
mod acceptance;
mod editor;
mod gestures;
mod suggestions;
mod types;
pub(crate) use acceptance::EventKey;
use std::sync::Arc;
pub use types::{
    Cue, CueColor, CueCopy, CuePart, CueProvenance, CurveEventProvenance, EventFilterProvenance,
    EventFilterStage,
};
struct Gesture {
    id: u64,
    before: Option<Cue>,
    part: Option<CuePart>,
    anchor: u64,
    selection: Option<u64>,
}

#[derive(Default)]
pub struct CueEditor {
    revision: u64,
    frames: u64,
    rate: u32,
    next_id: u64,
    cues: Arc<Vec<Cue>>,
    starts: std::cell::OnceCell<Vec<u64>>,
    accepted_events: std::cell::OnceCell<std::collections::HashSet<EventKey<'static>>>,
    #[cfg(any(test, feature = "test-support"))]
    pub acceptance_scans: std::cell::Cell<usize>,
    selection: Option<u64>,
    gesture: Option<Gesture>,
}

#[cfg(test)]
#[path = "../../tests/annotations/cues.rs"]
mod tests;

impl Clone for CueEditor {
    fn clone(&self) -> Self {
        self.snapshot()
    }
}
impl std::fmt::Debug for CueEditor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CueEditor")
            .field("revision", &self.revision)
            .field("cues", &self.cues)
            .finish()
    }
}
impl PartialEq for CueEditor {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision && self.frames == other.frames && self.rate == other.rate
    }
}

#[cfg(any(test, feature = "test-support"))]
#[path = "../../tests/support/cues.rs"]
mod fixture_queries;

#[cfg(test)]
#[path = "../../tests/document/cues_provenance.rs"]
mod provenance_tests;
