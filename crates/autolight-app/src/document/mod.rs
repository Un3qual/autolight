//! Authored data, immutable completed results and frozen input contracts.
//! No widgets, native windows, running jobs or renderer strategies live here.
//! Runtime-aware mutation/publication and UI adapters remain outside this boundary.
pub mod appearance;
pub mod cues;
pub mod history;
pub mod layers;
pub mod parameters;
pub mod provenance;
pub mod results;
pub mod selection;
pub mod settings;

#[cfg(test)]
#[path = "../tests/document/contracts.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/document/review.rs"]
mod review_tests;

#[cfg(test)]
#[path = "../tests/document/history.rs"]
mod history_tests;
