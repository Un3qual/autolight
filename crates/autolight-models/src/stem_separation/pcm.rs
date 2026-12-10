use autolight_audio::{
    pcm::{PcmReader, read_samples},
    resample::{BLOCK_FRAMES as BLOCK, FftBlocks},
    source::{DecodedAudio, WaveformSource},
};
use std::{
    io::{Read, Seek},
    sync::Arc,
};

pub(super) use autolight_audio::source::PcmWriter;

/// Delay-compensated bounded resampling, with model stereo expansion / source mono folding.
pub(super) fn resample<R: Read>(
    reader: &mut PcmReader<R>,
    frames: u64,
    rate: u32,
    channels: u16,
    expected: u64,
    checkpoint: impl Fn() -> Result<(), String>,
    mut emit: impl FnMut(&[f32]) -> Result<(), String>,
) -> Result<(), String> {
    let input_rate = reader.spec().sample_rate;
    let input_channels = usize::from(reader.spec().channels);
    let channels = usize::from(channels);
    let mut resampler = (rate != input_rate)
        .then(|| FftBlocks::new(input_rate, rate, channels, expected))
        .transpose()?;
    let mut remaining = frames;
    let mut emitted = 0;
    let mut input = vec![vec![0.0; BLOCK]; channels];
    let capacity = resampler.as_ref().map_or(BLOCK, FftBlocks::output_capacity);
    let mut interleaved = Vec::with_capacity(BLOCK * input_channels);
    let mut block = Vec::with_capacity(capacity * channels);
    let mut zeros = 0;
    while emitted < expected {
        checkpoint()?;
        for channel in &mut input {
            channel.fill(0.0);
        }
        let count = remaining.min(BLOCK as u64) as usize;
        interleaved.clear();
        read_samples(reader, (count * input_channels) as u64, |v| {
            interleaved.push(v)
        })?;
        for frame in 0..count {
            for channel in 0..channels {
                input[channel][frame] = if channels == 1 && input_channels == 2 {
                    (interleaved[frame * 2] + interleaved[frame * 2 + 1]) * 0.5
                } else {
                    interleaved[frame * input_channels + channel.min(input_channels - 1)]
                };
            }
        }
        remaining -= count as u64;
        let (planar, valid) = if let Some(resampler) = &mut resampler {
            resampler.process(&input)?
        } else {
            (
                input.as_slice(),
                0..count.min((expected - emitted) as usize),
            )
        };
        let length = valid.len();
        block.clear();
        block.extend(valid.flat_map(|frame| planar.iter().map(move |v| v[frame])));
        emit(&block)?;
        emitted += length as u64;
        if count == 0 {
            zeros += 1;
            if zeros > 64 || (resampler.is_none() && emitted != expected) {
                return Err("Resampler did not cover source duration".into());
            }
        }
    }
    Ok(())
}
pub(super) fn mix(
    sources: &[&WaveformSource],
    checkpoint: impl Fn() -> Result<(), String>,
    progress: &autolight_audio::job_progress::JobProgress,
) -> Result<Arc<WaveformSource>, String> {
    let source = *sources.first().ok_or("No non-vocal stems available")?;
    let domain = (source.frames, source.sample_rate, source.channels);
    if sources
        .iter()
        .any(|s| (s.frames, s.sample_rate, s.channels) != domain)
    {
        return Err("Cannot mix stems with different audio domains".into());
    }
    let mut readers = sources
        .iter()
        .map(|s| s.open_pcm())
        .collect::<Result<Vec<_>, _>>()?;
    let mut writer = PcmWriter::new(source.sample_rate, source.channels)?;
    let mut buffer = vec![0.0; 1024 * usize::from(source.channels)];
    let mut done = 0;
    while done < source.frames {
        checkpoint()?;
        let frames = (source.frames - done).min(1024);
        let samples = frames as usize * usize::from(source.channels);
        buffer[..samples].fill(0.0);
        for reader in &mut readers {
            let mut at = 0;
            read_samples(reader, samples as u64, |value| {
                buffer[at] += value;
                at += 1;
            })?;
        }
        writer.write(&buffer[..samples])?;
        done += frames;
        progress.report(done, source.frames);
    }
    for (source, reader) in sources.iter().zip(readers) {
        source.validate_audio(reader.into_inner().get_ref())?;
    }
    checkpoint()?;
    writer.finish(source, source.frames)
}

/// Owns converted PCM only when the model cannot read the input snapshot directly.
pub(super) struct PreparedInput {
    pub reader: PcmReader,
    pub frames: u64,
    pub mean: f32,
    pub std: f32,
    cache: Option<DecodedAudio>,
}
pub(super) fn prepare_input(
    source: &WaveformSource,
    model: super::Model,
    checkpoint: impl Fn() -> Result<(), String>,
) -> Result<PreparedInput, String> {
    checkpoint()?;
    let mut reader = source.open_pcm()?;
    let frames = ((source.frames * 44100 + u64::from(source.sample_rate) / 2)
        / u64::from(source.sample_rate))
    .max(1);
    let mut stats = (model != super::Model::BsRoformer).then(Normalization::default);
    let cache = if source.sample_rate == 44100 && source.channels == 2 {
        if let Some(stats) = &mut stats {
            scan(&mut reader, frames, &checkpoint, |block| stats.add(block))?;
            source.open_audio()?;
        }
        None
    } else {
        let mut writer = PcmWriter::raw(44100, 2)?;
        resample(
            &mut reader,
            source.frames,
            44100,
            2,
            frames,
            &checkpoint,
            |block| {
                if let Some(stats) = &mut stats {
                    stats.add(block);
                }
                writer.write(block)
            },
        )?;
        source.validate_audio(reader.into_inner().get_ref())?;
        let cache = writer.finish_pcm(frames)?;
        reader = cache.open_pcm(44100, 2, frames)?;
        Some(cache)
    };
    let (mean, std) = if let Some(stats) = stats {
        stats.finish(&mut reader, frames, &checkpoint)?
    } else {
        (0.0, 1.0)
    };
    reader.seek(0).map_err(|e| e.to_string())?;
    checkpoint()?;
    Ok(PreparedInput {
        reader,
        frames,
        mean,
        std,
        cache,
    })
}
impl PreparedInput {
    pub fn validate(self, source: &WaveformSource) -> Result<(), String> {
        let reader = self.reader.into_inner();
        match self.cache {
            Some(cache) => cache.validate(reader.get_ref()),
            None => source.validate_audio(reader.get_ref()),
        }
    }
}
#[derive(Default)]
struct Normalization {
    sum: f64,
    squares: f64,
}
impl Normalization {
    fn add(&mut self, samples: &[f32]) {
        for frame in samples.chunks_exact(2) {
            let mono = (f64::from(frame[0]) + f64::from(frame[1])) * 0.5;
            self.sum += mono;
            self.squares += mono * mono;
        }
    }
    fn finish<R: Read + Seek>(
        self,
        reader: &mut PcmReader<R>,
        frames: u64,
        checkpoint: impl Fn() -> Result<(), String>,
    ) -> Result<(f32, f32), String> {
        let mean = self.sum / frames as f64;
        let variance =
            ((self.squares - self.sum * mean) / frames.saturating_sub(1).max(1) as f64).max(0.0);
        let std = if variance > 1e-12 {
            (variance.sqrt() as f32).max(1e-8)
        } else {
            // Preserve the centered pass for silence/phase cancellation: subtracting
            // large raw square sums here would lose the quiet signal's variance.
            reader.seek(0).map_err(|e| e.to_string())?;
            let mut squares = 0.0_f64;
            scan(reader, frames, checkpoint, |block| {
                for &sample in block {
                    squares += (f64::from(sample) - mean).powi(2);
                }
            })?;
            ((squares / (frames * 2) as f64).sqrt() as f32).max(1e-8)
        };
        Ok((mean as f32, std))
    }
}
fn scan<R: Read>(
    reader: &mut PcmReader<R>,
    frames: u64,
    checkpoint: impl Fn() -> Result<(), String>,
    mut consume: impl FnMut(&[f32]),
) -> Result<(), String> {
    let mut buffer = [0.0; 2048];
    let mut remaining = frames * 2;
    while remaining > 0 {
        checkpoint()?;
        let count = remaining.min(buffer.len() as u64) as usize;
        let mut at = 0;
        read_samples(reader, count as u64, |sample| {
            buffer[at] = sample;
            at += 1;
        })?;
        consume(&buffer[..count]);
        remaining -= count as u64;
    }
    Ok(())
}
