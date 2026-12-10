//! Layer processing, source lineage and background job coordination.
pub(crate) mod beat_detection;
pub(crate) mod curves;
pub(crate) mod energy_detection;
pub(crate) mod eq;
pub(crate) mod event_detection;
pub(crate) mod graph;
pub(crate) mod hpss;
pub(crate) mod inputs;
pub(crate) mod job_progress;
pub(crate) mod jobs;
pub(crate) mod onset_detection;
pub(crate) mod queue;
pub(crate) mod section_detection;
pub(crate) mod signal_descriptors;
pub(crate) mod stem_separation;

#[cfg(test)]
#[path = "../tests/processing/completed_reuse.rs"]
mod completed_reuse_tests;
