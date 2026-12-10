//! Selection, review and acceptance of generated events.
mod acceptance;
mod data;
mod interaction;
pub(crate) mod regions;

pub use crate::document::selection::EventSelection;
pub use interaction::EventDrag;
pub(crate) mod review;
pub use review::EventEditor;

#[cfg(test)]
#[path = "../../tests/annotations/event_selection.rs"]
mod tests;
