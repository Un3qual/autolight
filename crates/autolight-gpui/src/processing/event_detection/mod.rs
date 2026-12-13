pub use autolight_analysis::event_detection::*;
pub mod ui;
mod workspace;
#[cfg(test)]
pub use crate::document::results::events::EventAnalysis;
pub use crate::document::results::events::EventSource;
#[cfg(test)]
pub(crate) use crate::document::settings::events::Config;

#[cfg(test)]
#[path = "../../tests/processing/event_detection/mod.rs"]
mod tests;
