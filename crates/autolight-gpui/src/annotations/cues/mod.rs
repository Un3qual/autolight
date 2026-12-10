//! Native cue actions, inspector and lane; authored data lives in document::cues.
pub(crate) mod actions;
pub(crate) mod inspector;
pub(crate) mod lane;
pub use crate::document::cues::{Cue, CueColor, CueCopy, CueEditor, CuePart};

#[cfg(test)]
pub use crate::document::cues::{CueProvenance, EventFilterStage};
