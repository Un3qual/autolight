//! Neural beat/stem inference, pinned resources and shared-operation lifetimes.
//!
//! Beat This! weights are embedded and checksum-verified at build time. Stem
//! resources are verified on use: environment override, app-bundle resources,
//! then the development assets directory. Setup scripts live at the repo root.
//! Inference adapters, chunking and the native bridge stay private; consumers
//! use the beat detector or the stem catalog and sealed admission API.
pub mod beat_detection;
pub mod stem_separation;
