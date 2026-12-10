//! Source-specific EQ spectra calculated off the audio callback.
use super::{
    dsp::{CompiledEq, Processor},
    spectrum::{Analyzer, Settings, SpectrumReading},
};
use crate::{
    pcm::{PcmReader, read_samples},
    source::WaveformSource,
};
use std::{sync::Arc, time::Duration};

pub type Pair = (Option<Arc<SpectrumReading>>, Option<Arc<SpectrumReading>>);
/// Retains a validated PCM reader, filter state and FFT histories for one input.
/// Call on a background worker; this never opens an audio output device.
pub struct SourceAnalyzer {
    source: Arc<WaveformSource>,
    reader: PcmReader,
    processor: Processor,
    pre: Analyzer,
    post: Analyzer,
    end: Option<u64>,
    seek: u64,
    generation: u64,
    input: Vec<[f32; 2]>,
    output: Vec<[f32; 2]>,
}
impl SourceAnalyzer {
    pub fn new(source: Arc<WaveformSource>, plan: &CompiledEq) -> Result<Self, String> {
        let reader = source.open_pcm()?;
        if plan.sample_rate() != source.sample_rate {
            return Err("EQ spectrum input does not match its PCM source".into());
        }
        Ok(Self {
            processor: Processor::new(plan, usize::from(source.channels))?,
            pre: Analyzer::new(source.sample_rate),
            post: Analyzer::new(source.sample_rate),
            source,
            reader,
            end: None,
            seek: 0,
            generation: 0,
            input: Vec::new(),
            output: Vec::new(),
        })
    }
    /// Measures actual input/output PCM ending at the transport time. Seeks and
    /// long gaps prime at most one second of filter history plus the FFT window.
    pub fn read_at(
        &mut self,
        seconds: f64,
        seek: u64,
        plan: &CompiledEq,
        settings: Settings,
        elapsed: Duration,
    ) -> Result<Pair, String> {
        if !seconds.is_finite() || plan.sample_rate() != self.source.sample_rate {
            return Err("Invalid EQ spectrum position or sample rate".into());
        }
        self.source
            .validate_audio(self.reader.get_ref().get_ref())?;
        let rate = u64::from(self.source.sample_rate);
        let target = ((seconds.max(0.0) * rate as f64).round() as u64).min(self.source.frames);
        let window = settings.resolution.samples() as u64;
        let discontinuity = self.seek != seek
            || self
                .end
                .is_none_or(|end| target < end || target - end > rate / 4);
        self.pre.configure(settings);
        self.post.configure(settings);
        let start = if discontinuity {
            self.generation = self.generation.wrapping_add(1);
            self.seek = seek;
            self.processor = Processor::new(plan, usize::from(self.source.channels))?;
            self.pre.reset(self.generation);
            self.post.reset(self.generation);
            let start = target.saturating_sub(rate + window);
            self.reader
                .seek(u32::try_from(start).map_err(|_| "EQ spectrum position is too large")?)
                .map_err(|e| format!("Cannot seek EQ spectrum: {e}"))?;
            // Preserve the time origin before the first complete FFT window.
            if target < window {
                let silence = vec![[0.0; 2]; (window - target) as usize];
                self.pre.push_frames(&silence, self.generation, true);
                self.post.push_frames(&silence, self.generation, true);
            }
            start
        } else {
            self.processor.set_target(plan);
            self.end.unwrap()
        };
        self.input.clear();
        self.output.clear();
        let filter_changing = !self.processor.settled();
        let channels = usize::from(self.source.channels);
        let mut channel = 0;
        let (mut input, mut output) = ([0.0; 2], [0.0; 2]);
        read_samples(
            &mut self.reader,
            (target - start) * channels as u64,
            |sample| {
                let processed = self.processor.process_sample(sample, channel);
                input[channel] = sample;
                output[channel] = processed;
                channel += 1;
                if channel == channels {
                    if channels == 1 {
                        input[1] = input[0];
                        output[1] = output[0];
                    }
                    self.input.push(input);
                    self.output.push(output);
                    channel = 0;
                }
            },
        )?;
        if self.processor.failed() {
            return Err("EQ spectrum processing failed".into());
        }
        self.source
            .validate_audio(self.reader.get_ref().get_ref())?;
        self.end = Some(target);
        self.pre.push_frames(&self.input, self.generation, true);
        self.post.push_frames(&self.output, self.generation, true);
        if filter_changing {
            self.post.filter_changing();
        }
        Ok((self.pre.reading(elapsed), self.post.reading(elapsed)))
    }
}

#[cfg(test)]
#[path = "../tests/eq/spectrum_source.rs"]
mod tests;
