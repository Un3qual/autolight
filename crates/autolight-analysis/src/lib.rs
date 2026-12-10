//! Headless music analysis and annotation detector kernels.
//! Audio I/O/DSP, playback and neural inference have separate library owners.
//! Document provenance and publication live in GPUI.
use autolight_audio::job_progress;
pub mod beat_detection;
#[cfg(test)]
#[path = "tests/beat_filter_dsp.rs"]
mod beat_filter_dsp_tests;
pub mod beat_grid;
mod centered_fft;
#[cfg(test)]
#[path = "tests/curve_events_dsp.rs"]
mod curve_events_dsp_tests;
#[cfg(test)]
#[path = "tests/energy_changes_dsp.rs"]
mod energy_changes_dsp_tests;
pub mod energy_detection;
pub mod event_detection;
pub mod hpss;
#[cfg(test)]
#[path = "tests/hpss/dsp.rs"]
mod hpss_dsp_tests;
#[cfg(test)]
#[path = "tests/hpss/io.rs"]
mod hpss_io_tests;
pub mod onset_detection;
mod pcm;
#[cfg(test)]
#[path = "tests/region_filter_dsp.rs"]
mod region_filter_dsp_tests;
#[cfg(test)]
#[path = "tests/regions_dsp.rs"]
mod regions_dsp_tests;
pub mod section_detection;
pub mod signal_curve;
pub mod signal_descriptors;
#[cfg(test)]
#[path = "tests/support.rs"]
mod test_support;

#[cfg(test)]
#[path = "tests/event_output.rs"]
mod event_output_tests;
