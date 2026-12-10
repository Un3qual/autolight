//! Fixture-only convenience methods over the real cue editor.
use super::*;
impl CueEditor {
    pub fn accept_point(
        &mut self,
        seconds: f64,
        name: &str,
        provenance: CueProvenance,
    ) -> Option<u64> {
        (self
            .accept_points(&[(seconds, provenance)], name, CueColor::default())
            .ok()?
            > 0)
        .then_some(self.selection)
        .flatten()
    }
    pub fn add(&mut self, seconds: f64) -> Option<u64> {
        self.add_with_snap(seconds, None)
    }

    pub fn begin(&mut self, hit: Option<(u64, CuePart)>, seconds: f64) {
        self.begin_with_snap(hit, seconds, None);
    }

    pub fn drag_to(&mut self, seconds: f64) {
        self.drag_to_with_snap(seconds, None);
    }
}
