use crate::source::{FileVersion, PcmWriter, WaveformSource};
use std::{
    fs::File,
    io::{BufReader, Read, Seek},
    path::Path,
};
use symphonia::core::{
    audio::conv::IntoSample,
    codecs::{
        CodecParameters,
        audio::{AudioDecoder, AudioDecoderOptions, CODEC_ID_NULL_AUDIO, well_known::CODEC_ID_MP3},
    },
    formats::{FormatOptions, FormatReader, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};

// Decode once so playback, detail and analysis all seek in the same PCM frame domain.
pub fn load_audio(
    path: &Path,
    progress: &crate::job_progress::JobProgress,
) -> Result<WaveformSource, String> {
    let mut file = File::open(path).map_err(|e| format!("Cannot read audio: {e}"))?;
    let version = FileVersion::capture_file(path, &mut file)?;
    load_audio_file(path, file, version, progress)
}
fn load_audio_file(
    path: &Path,
    file: File,
    version: FileVersion,
    progress: &crate::job_progress::JobProgress,
) -> Result<WaveformSource, String> {
    version.validate(&file, path)?;
    let (mut input, expected_frames) = Input::open(path, file)?;
    if let Some(total) = expected_frames {
        progress.report(0, total);
    }
    let mut writer: Option<PcmWriter> = None;
    let mut decoded = Vec::<f32>::new();
    while let Some((rate, channels)) = input.read_chunk(&mut decoded)? {
        crate::validate_channels(usize::from(channels))?;
        crate::validate_sample_rate(rate)?;
        if writer.is_none() {
            writer = Some(PcmWriter::new(rate, channels)?);
        }
        let writer = writer.as_mut().ok_or("Audio contains no samples")?;
        let spec = writer.spec();
        if spec.sample_rate != rate || spec.channels != channels {
            return Err(
                "Audio changes sample rate or channel count; convert it to a single format first"
                    .into(),
            );
        }
        writer.write(&decoded)?;
        if let Some(total) = expected_frames {
            progress.report(writer.frames(), total);
        }
    }
    input.verify()?;
    if let (Some(expected), Some(writer)) = (expected_frames, writer.as_ref()) {
        let frames = writer.frames();
        if frames < expected {
            return Err(format!(
                "Audio data is truncated ({frames} of {expected} frames)"
            ));
        }
    }
    progress.indeterminate();
    let writer = writer.ok_or("Audio contains no samples")?;
    let source = writer.finish_import(path)?;
    version.validate(&File::open(path).map_err(|e| e.to_string())?, path)?;
    Ok(source)
}

enum Input {
    Pcm24(hound::WavReader<BufReader<File>>),
    Symphonia {
        format: Box<dyn FormatReader>,
        decoder: Box<dyn AudioDecoder>,
        track: u32,
    },
}
impl Input {
    fn open(path: &Path, mut file: File) -> Result<(Self, Option<u64>), String> {
        file.rewind().map_err(|e| e.to_string())?;
        let mut header = [0; 12];
        let count = file.read(&mut header).map_err(|e| e.to_string())?;
        if count == 12 && &header[..4] == b"RIFF" && &header[8..] == b"WAVE" {
            file.rewind().map_err(|e| e.to_string())?;
            // Symphonia drops incomplete PCM frames, so retain Hound's header checks.
            let mut reader = hound::WavReader::new(BufReader::new(file))
                .map_err(|e| format!("Cannot read WAV: {e}"))?;
            let spec = reader.spec();
            crate::validate_sample_rate(spec.sample_rate)?;
            crate::validate_channels(usize::from(spec.channels))?;
            if reader.duration() != 0
                && !crate::source::float32_wav_size_supported(
                    u64::from(reader.duration()),
                    usize::from(spec.channels),
                )
            {
                return Err("Decoded audio exceeds the 4 GB PCM limit".into());
            }
            // Hound supports both packed PCM24 and 24 valid bits in four-byte
            // containers. Symphonia misframes/scales the latter; keep this reader
            // until upstream supports both layouts, sharing all snapshot assembly.
            if spec.sample_format == hound::SampleFormat::Int && spec.bits_per_sample == 24 {
                let frames = u64::from(reader.duration());
                return Ok((Self::Pcm24(reader), Some(frames)));
            }
            // Check supported storage widths as well as valid bits. A misleading
            // block alignment can otherwise select the wrong Symphonia decoder.
            match spec.sample_format {
                hound::SampleFormat::Int => reader.samples::<i32>().next().transpose().map(|_| ()),
                hound::SampleFormat::Float => {
                    reader.samples::<f32>().next().transpose().map(|_| ())
                }
            }
            .map_err(|e| format!("Unsupported WAV sample layout: {e}"))?;
            file = reader.into_inner().into_inner();
        }
        file.rewind().map_err(|e| e.to_string())?;
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(extension);
        }
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                MediaSourceStream::new(Box::new(file), Default::default()),
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| {
                format!("Unsupported or unreadable audio (supported sample rates: 8–384 kHz): {e}")
            })?;
        let track = format
            .default_track(TrackType::Audio)
            .filter(|t| {
                t.codec_params
                    .as_ref()
                    .and_then(CodecParameters::audio)
                    .is_some_and(|p| p.codec != CODEC_ID_NULL_AUDIO)
            })
            .or_else(|| format.first_track_known_codec(TrackType::Audio))
            .ok_or("No audio track found")?;
        let track_id = track.id;
        let params = track
            .codec_params
            .as_ref()
            .and_then(CodecParameters::audio)
            .ok_or("No audio codec parameters found")?;
        if let Some(rate) = params.sample_rate {
            crate::validate_sample_rate(rate)?;
        }
        if let Some(channels) = &params.channels {
            crate::validate_channels(channels.count())?;
        }
        // MP3 without a gapless header estimates length from bitrate, which is unsafe
        // to use as a completeness check for variable-bitrate recordings.
        let expected_frames =
            (params.codec != CODEC_ID_MP3 || track.delay.is_some() || track.padding.is_some())
                .then_some(track.num_frames)
                .flatten();
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default().verify(true))
            .map_err(|e| format!("Unsupported audio codec: {e}"))?;
        Ok((
            Self::Symphonia {
                format,
                decoder,
                track: track_id,
            },
            expected_frames,
        ))
    }

    /// Reuses interleaved sample storage; returns the decoded packet's rate/channels.
    fn read_chunk(&mut self, samples: &mut Vec<f32>) -> Result<Option<(u32, u16)>, String> {
        match self {
            Self::Pcm24(reader) => {
                samples.clear();
                for sample in reader.samples::<i32>().take(8192) {
                    let sample = sample.map_err(|e| format!("Cannot decode WAV: {e}"))?;
                    // Hound sign-extends the lower 24 bits; the library conversion
                    // scales an aligned signed32 sample consistently with other PCM.
                    samples.push((sample << 8).into_sample());
                }
                let spec = reader.spec();
                Ok((!samples.is_empty()).then_some((spec.sample_rate, spec.channels)))
            }
            Self::Symphonia {
                format,
                decoder,
                track,
            } => {
                while let Some(packet) = format
                    .next_packet()
                    .map_err(|e| format!("Cannot read audio packet: {e}"))?
                {
                    if packet.track_id != *track {
                        continue;
                    }
                    let audio = decoder
                        .decode(&packet)
                        .map_err(|e| format!("Cannot decode audio: {e}"))?;
                    let spec = audio.spec();
                    let channels = u16::try_from(spec.channels().count())
                        .map_err(|_| "Too many audio channels")?;
                    samples.resize(audio.samples_interleaved(), 0.0);
                    audio.copy_to_slice_interleaved(samples);
                    return Ok(Some((spec.rate(), channels)));
                }
                Ok(None)
            }
        }
    }

    fn verify(&mut self) -> Result<(), String> {
        if let Self::Symphonia { decoder, .. } = self
            && decoder.finalize().verify_ok == Some(false)
        {
            return Err("Audio integrity verification failed".into());
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/audio_import.rs"]
pub(crate) mod tests;
