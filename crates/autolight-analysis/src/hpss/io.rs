use super::{Component, Settings, dsp};
use autolight_audio::{
    pcm::read_samples,
    source::{PcmWriter, WaveformSource},
};
use std::sync::{Arc, atomic::AtomicBool};

pub fn validate_size(frames: u64, channels: usize) -> Result<(), String> {
    if !autolight_audio::source::float32_wav_size_supported(frames, channels) {
        return Err("Audio is too large for a float32 WAV, or has no complete frames".into());
    }
    Ok(())
}
pub fn separate(
    source: &WaveformSource,
    component: Component,
    settings: Settings,
    cancel: &AtomicBool,
    progress: impl FnMut(u64),
) -> Result<Arc<WaveformSource>, String> {
    validate_size(source.frames, usize::from(source.channels))?;
    dsp::check_cancel(cancel)?;
    let cache = tempfile::Builder::new()
        .prefix("autolight-hpss-")
        .suffix(".wav")
        .tempfile()
        .map_err(|e| format!("Cannot create separation cache: {e}"))?;
    write_source(source, component, settings, cancel, cache, progress)
}
pub fn write_source(
    source: &WaveformSource,
    component: Component,
    settings: Settings,
    cancel: &AtomicBool,
    cache: tempfile::NamedTempFile,
    mut progress: impl FnMut(u64),
) -> Result<Arc<WaveformSource>, String> {
    let channels = usize::from(source.channels);
    validate_size(source.frames, channels)?;
    dsp::check_cancel(cancel)?;
    let mut reader = source.open_pcm()?;
    let mut writer = PcmWriter::with_cache(source.sample_rate, source.channels, cache)?;
    let mut written = 0_u64;
    let stats = dsp::process(
        channels,
        source.frames,
        component,
        settings,
        cancel,
        |buffer| {
            let mut index = 0;
            read_samples(&mut reader, buffer.len() as u64, |v| {
                buffer[index] = v;
                index += 1;
            })
        },
        |buffer| {
            writer.write(buffer)?;
            written += buffer.len() as u64;
            progress(written / channels as u64);
            Ok(())
        },
    )?;
    debug_assert!(stats.working_bytes > 0);
    source.validate_audio(reader.into_inner().get_ref())?;
    dsp::check_cancel(cancel)?;
    let output = writer.finish(source, source.frames)?;
    dsp::check_cancel(cancel)?;
    Ok(output)
}
