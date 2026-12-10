pub(crate) mod editing;
pub(crate) mod lane;
pub(crate) mod review;
pub mod ui;
mod workspace;

pub use crate::document::results::sections::SectionAnalysis;
use crate::document::results::sections::check_cancel;
#[cfg(test)]
pub use autolight_analysis::section_detection::analyze;
pub use autolight_analysis::section_detection::{analyze_profile, dsp};

#[cfg(test)]
#[path = "../../tests/processing/section_detection/mod.rs"]
mod tests;
