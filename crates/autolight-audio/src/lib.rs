//! Mono/stereo audio decoding, owned PCM, waveform/spectrogram data and shared EQ/spectrum DSP.
//! This crate has no UI dependency. The application owns layers, history and job scheduling.
#[cfg(test)]
#[path = "tests/allocation_counter.rs"]
mod allocation_counter;
pub mod audio_import;
pub mod eq;
pub mod frequency;
pub mod job_progress;
pub mod pcm;
#[cfg(feature = "resampling")]
pub mod resample;
pub mod source;
pub mod spectrogram;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
/// Pure time-to-screen coordinates shared by waveform queries and timeline navigation.
pub mod viewport;
pub mod waveform;
pub mod window;

/// Rejects source layouts other than mono or stereo before allocating DSP state.
pub fn validate_channels(channels: usize) -> Result<(), String> {
    if matches!(channels, 1 | 2) {
        Ok(())
    } else {
        Err("Autolight supports mono or stereo audio (1 or 2 channels).".into())
    }
}

/// Supported source sample rates for imports and analysis, inclusive.
pub const SUPPORTED_SAMPLE_RATES: std::ops::RangeInclusive<u32> = 8_000..=384_000;

/// Rejects rates outside the application's supported analysis domain.
pub fn validate_sample_rate(rate: u32) -> Result<(), String> {
    if SUPPORTED_SAMPLE_RATES.contains(&rate) {
        Ok(())
    } else {
        Err("Autolight supports 8–384 kHz audio.".into())
    }
}
