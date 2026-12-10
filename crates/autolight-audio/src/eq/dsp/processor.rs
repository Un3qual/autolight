use super::{
    CompiledEq,
    plan::{CompiledBand, CompiledData, MAX_SECTIONS},
};
use crate::eq::settings::MAX_BANDS;

struct FilterBank {
    plan: Box<CompiledData>,
    states: Vec<[[f64; 2]; MAX_SECTIONS]>,
}
impl FilterBank {
    fn new(plan: &CompiledData, channels: usize) -> Self {
        Self {
            plan: Box::new(*plan),
            states: vec![[[0.0; 2]; MAX_SECTIONS]; channels * MAX_BANDS],
        }
    }
    fn reset(&mut self, plan: &CompiledData) {
        *self.plan = *plan;
        self.states.fill([[0.0; 2]; MAX_SECTIONS]);
    }
    fn process_sample(&mut self, sample: f32, channel: usize) -> f64 {
        let mut value = f64::from(sample);
        for (index, band) in self.plan.bands[..self.plan.len].iter().enumerate() {
            let slot = channel * MAX_BANDS + index;
            for (c, z) in band.coefficients[..band.sections]
                .iter()
                .zip(&mut self.states[slot])
            {
                let output = c.b[0] * value + z[0];
                z[0] = c.b[1] * value - c.a[0] * output + z[1];
                z[1] = c.b[2] * value - c.a[1] * output;
                value = output;
            }
        }
        value
    }
}
/// Crossfade fixed-coefficient banks instead of changing coefficients around
/// existing recursive state. Stable individual biquads do not guarantee bounded
/// output under coefficient modulation. Both banks allocate before the callback.
pub struct Processor {
    banks: [FilterBank; 2],
    active: usize,
    fading: bool,
    position: u32,
    ramp: u32,
    warming: u32,
    pending: Box<CompiledData>,
    has_pending: bool,
    channels: usize,
    failed: bool,
}
impl Processor {
    /// Creates a processor for the plan's sample rate and allocates its filter banks.
    ///
    /// Supply one sample per channel in interleaved frame order, or use
    /// [`Self::process_interleaved`] to handle that ordering automatically.
    ///
    /// # Errors
    /// Returns an error unless `channels` is 1 (mono) or 2 (stereo).
    ///
    /// # Examples
    /// ```
    /// use autolight_audio::eq::settings::EqSettings;
    /// use autolight_audio::eq::dsp::Processor;
    /// let plan = EqSettings::default().compile(48_000)?;
    /// let mut processor = Processor::new(&plan, 2)?;
    /// let mut stereo = [0.0; 32];
    /// processor.process_interleaved(&mut stereo)?;
    /// assert!(!processor.failed());
    /// # Ok::<(), String>(())
    /// ```
    pub fn new(plan: &CompiledEq, channels: usize) -> Result<Self, String> {
        crate::validate_channels(channels)?;
        let ramp = (plan.sample_rate() / 50).max(1);
        Ok(Self {
            banks: [
                FilterBank::new(&plan.data, channels),
                FilterBank::new(&plan.data, channels),
            ],
            active: 0,
            fading: false,
            position: ramp,
            ramp,
            warming: 0,
            pending: Box::new(*plan.data),
            has_pending: false,
            channels,
            failed: false,
        })
    }
    /// Reports latched processing failure; a failed processor emits silence until replaced.
    pub fn failed(&self) -> bool {
        self.failed
    }
    #[cfg(test)]
    pub fn stable(&self) -> bool {
        self.banks.iter().all(|bank| {
            bank.plan.bands[..bank.plan.len]
                .iter()
                .all(|b| b.coefficients.iter().all(|c| c.stable()))
        })
    }
    /// Whether the current crossfade and its pending target have both finished.
    pub fn settled(&self) -> bool {
        !self.fading && !self.has_pending
    }
    /// Crossfades to a plan at the processor's sample rate; other rates are ignored.
    /// During a fade, only the newest pending target is retained and applied after
    /// the current fade completes. This does not clear a latched failure.
    pub fn set_target(&mut self, plan: &CompiledEq) {
        self.set_data_target(&plan.data);
    }
    /// Crossfades to an identity response using the existing preallocated banks.
    /// Like `set_target`, this retains a latched processing failure.
    pub fn clear_target(&mut self) {
        self.set_data_target(&CompiledData {
            sample_rate: self.banks[self.active].plan.sample_rate,
            bands: [CompiledBand::EMPTY; MAX_BANDS],
            len: 0,
        });
    }
    fn set_data_target(&mut self, plan: &CompiledData) {
        if plan.sample_rate != self.banks[self.active].plan.sample_rate {
            return;
        }
        if self.fading {
            // Finish a bounded 20 ms fade, then apply only the newest target.
            // Resetting the incoming bank on every pointer event prevents settling.
            self.has_pending = plan != self.banks[1 - self.active].plan.as_ref();
            *self.pending = *plan;
        } else if plan != self.banks[self.active].plan.as_ref() {
            self.start_fade(plan);
        }
    }
    fn start_fade(&mut self, plan: &CompiledData) {
        let [left, right] = &mut self.banks;
        let (current, incoming) = if self.active == 0 {
            (left, right)
        } else {
            (right, left)
        };
        incoming.reset(plan);
        // Unchanged upstream filters still receive identical input. Preserve their
        // settled state; changed filters and their downstream filters start fresh.
        let prefix = current.plan.bands[..current.plan.len]
            .iter()
            .zip(&incoming.plan.bands[..incoming.plan.len])
            .take_while(|(a, b)| a.coefficients == b.coefficients && a.sections == b.sections)
            .count();
        for channel in 0..self.channels {
            let base = channel * MAX_BANDS;
            incoming.states[base..base + prefix]
                .copy_from_slice(&current.states[base..base + prefix]);
        }
        self.warming = incoming.plan.bands[prefix..incoming.plan.len]
            .iter()
            .map(|band| band.warmup_frames)
            .fold(0_u32, u32::saturating_add)
            .min(incoming.plan.sample_rate);
        self.position = 0;
        self.fading = true;
    }
    /// Processes one sample, called in channel order `0..channels` for every frame.
    /// Channel 0 advances the fade clock; the last channel completes warmup and
    /// bank transitions. Prefer [`Self::process_interleaved`] for complete buffers.
    /// Invalid channels, nonfinite audio or output outside f32's range latch
    /// failure and silence output.
    #[inline]
    pub fn process_sample(&mut self, sample: f32, channel: usize) -> f32 {
        if self.failed || channel >= self.channels || !sample.is_finite() {
            self.failed = true;
            return 0.0;
        }
        if channel == 0 && self.fading && self.warming == 0 {
            self.position += 1;
        }
        let current = self.banks[self.active].process_sample(sample, channel);
        let value = if self.fading {
            let incoming = self.banks[1 - self.active].process_sample(sample, channel);
            let wet = f64::from(self.position) / f64::from(self.ramp);
            current * (1.0 - wet) + incoming * wet
        } else {
            current
        };
        if channel + 1 == self.channels && self.warming > 0 {
            self.warming -= 1;
        }
        if self.fading && self.position == self.ramp && channel + 1 == self.channels {
            self.active = 1 - self.active;
            self.fading = false;
            if self.has_pending {
                self.has_pending = false;
                if *self.pending != *self.banks[self.active].plan {
                    let plan = *self.pending;
                    self.start_fade(&plan);
                }
            }
        }
        if !value.is_finite() || value.abs() > f64::from(f32::MAX) {
            // Once recursive processing fails, silence this session until replaced.
            self.failed = true;
            0.0
        } else {
            value as f32
        }
    }
    /// Processes complete interleaved frames in place, preserving channel order.
    ///
    /// # Errors
    /// Returns an error for an incomplete frame or latched processing failure.
    pub fn process_interleaved(&mut self, samples: &mut [f32]) -> Result<(), String> {
        if !samples.len().is_multiple_of(self.channels) {
            return Err("Incomplete EQ audio frame".into());
        }
        for frame in samples.chunks_exact_mut(self.channels) {
            for (ch, value) in frame.iter_mut().enumerate() {
                *value = self.process_sample(*value, ch);
            }
        }
        if self.failed {
            return Err("EQ encountered nonfinite audio".into());
        }
        Ok(())
    }
}
