//! Device playback, callback-safe live EQ transport and output monitoring.
//!
//! Numerical EQ, source inspection and owned PCM remain in `autolight-audio`.
//! [`Playback`] owns latest intent; device sessions and retirement stay private.
//! `test-support` exposes device-free intent setup for application tests.
//! The worker owns decoding, device setup and resource reclamation; callbacks
//! consume bounded buffers and retire owned controls without allocating/freeing.
//! Dropping Playback signals shutdown; the worker completes its own cleanup.
pub mod audio_monitor;
pub mod live;
mod playback;
pub use playback::{Desired, Diagnostics, EqSessionId, Playback, Snapshot};
#[cfg(test)]
#[path = "tests/allocation_counter.rs"]
mod allocation_counter;
