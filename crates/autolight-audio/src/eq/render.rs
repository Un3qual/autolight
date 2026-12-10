use super::{dsp::Processor, settings::EqSettings};
use crate::{
    pcm::read_samples,
    source::{PcmWriter, WaveformSource},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
fn check(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("EQ cancelled".into())
    } else {
        Ok(())
    }
}
pub fn render(
    source: &WaveformSource,
    settings: &EqSettings,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<Arc<WaveformSource>, String> {
    let channels = usize::from(source.channels);
    if !crate::source::float32_wav_size_supported(source.frames, channels) {
        return Err("Audio is too large for EQ or has no complete frames".into());
    }
    check(cancel)?;
    let mut processor = Processor::new(&settings.compile(source.sample_rate)?, channels)?;
    let mut reader = source.open_pcm()?;
    let mut writer = PcmWriter::new(source.sample_rate, source.channels)?;
    let mut done = 0;
    let mut buffer = Vec::with_capacity(4096 * channels);
    while done < source.frames {
        check(cancel)?;
        buffer.clear();
        let count = (source.frames - done).min(4096);
        read_samples(&mut reader, count * channels as u64, |v| buffer.push(v))?;
        processor.process_interleaved(&mut buffer)?;
        writer.write(&buffer)?;
        done += count;
        progress(done, source.frames);
    }
    source.validate_audio(reader.into_inner().get_ref())?;
    check(cancel)?;
    let output = writer.finish(source, source.frames)?;
    check(cancel)?;
    Ok(output)
}
