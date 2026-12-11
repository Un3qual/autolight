//! Live EQ diagnostic switches; bounded controls and retirement stay crate-private.
use crate::playback::{EqControl, EqSessionId};
use autolight_audio::eq::dsp::{CompiledEq, Processor};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
#[cfg(test)]
use std::time::Instant;
static DIAG_COUNT: AtomicU64 = AtomicU64::new(0);
static DIAG_LAST_US: AtomicU64 = AtomicU64::new(0);
static DIAG_MAX_US: AtomicU64 = AtomicU64::new(0);
static DIAGNOSTICS: AtomicBool = AtomicBool::new(false);
static PROFILING: AtomicBool = AtomicBool::new(false);
static COUNT: AtomicU64 = AtomicU64::new(0);
static LAST_US: AtomicU64 = AtomicU64::new(0);
static MAX_US: AtomicU64 = AtomicU64::new(0);
pub fn set_diagnostics(enabled: bool) {
    DIAGNOSTICS.store(enabled, Ordering::Relaxed);
}
pub fn reset_diagnostic_max() {
    DIAG_MAX_US.store(0, Ordering::Relaxed);
}
pub(crate) fn control_metrics() -> (u64, u64, u64) {
    (
        DIAG_COUNT.load(Ordering::Acquire),
        DIAG_LAST_US.load(Ordering::Relaxed),
        DIAG_MAX_US.load(Ordering::Relaxed),
    )
}
pub fn set_profiling(enabled: bool) {
    PROFILING.store(enabled, Ordering::Relaxed);
}
pub(crate) fn metrics_since(seen: &mut u64) -> Option<(u64, u64, u64)> {
    let count = COUNT.load(Ordering::Acquire);
    if count == *seen {
        return None;
    }
    *seen = count;
    Some((
        count,
        LAST_US.load(Ordering::Relaxed),
        MAX_US.load(Ordering::Relaxed),
    ))
}
pub(crate) struct Sender {
    producer: rtrb::Producer<EqControl>,
    pending: Option<EqControl>,
    session: EqSessionId,
    revision: u64,
    retired: rtrb::Consumer<Processor>,
    retired_controls: rtrb::Consumer<EqControl>,
    failure: Arc<AtomicBool>,
}
pub(crate) struct Receiver {
    consumer: rtrb::Consumer<EqControl>,
    processor: Option<Processor>,
    audition: Option<Processor>,
    retire: rtrb::Producer<Processor>,
    retire_controls: rtrb::Producer<EqControl>,
    failure: Arc<AtomicBool>,
    session: EqSessionId,
    revision: u64,
    frames: u64,
}
/// Creates a bounded control channel and preallocated callback processors.
/// Keep the sender on the worker until `Sender::abandoned` reports that the
/// receiver has retired its processors; their heap storage is freed there.
pub(crate) fn channel(
    session: EqSessionId,
    plan: &CompiledEq,
    channels: usize,
) -> Result<(Sender, Receiver), String> {
    let processor = Processor::new(plan, channels)?;
    let identity = autolight_audio::eq::settings::EqSettings {
        bands: Vec::new(),
        next_band_id: 1,
    }
    .compile(plan.sample_rate())?;
    let audition = Processor::new(&identity, channels)?;
    let (producer, consumer) = rtrb::RingBuffer::new(2);
    let (retire, retired) = rtrb::RingBuffer::new(2);
    let (retire_controls, retired_controls) = rtrb::RingBuffer::new(2);
    let failure = Arc::new(AtomicBool::new(false));
    Ok((
        Sender {
            producer,
            pending: None,
            session,
            revision: 0,
            retired,
            retired_controls,
            failure: failure.clone(),
        },
        Receiver {
            consumer,
            processor: Some(processor),
            audition: Some(audition),
            retire,
            retire_controls,
            failure,
            session,
            revision: 0,
            frames: 0,
        },
    ))
}
impl Sender {
    #[cfg(test)]
    pub fn offer(&mut self, epoch: u64, revision: u64, plan: CompiledEq) {
        self.offer_control_at(epoch, revision, plan, None, Instant::now(), Arc::default());
    }
    #[cfg(test)]
    pub fn offer_control_at(
        &mut self,
        epoch: u64,
        revision: u64,
        plan: CompiledEq,
        audition: Option<CompiledEq>,
        requested: Instant,
        received: Arc<AtomicU64>,
    ) {
        self.offer_control(EqControl {
            session: EqSessionId(epoch),
            revision,
            plan,
            audition,
            requested,
            received,
        });
    }
    /// Keep the latest edit for this session even when the callback falls behind.
    pub(crate) fn offer_control(&mut self, control: EqControl) {
        if control.session != self.session || control.revision <= self.revision {
            return;
        }
        self.revision = control.revision;
        self.pending = Some(control);
        self.flush();
    }
    pub fn flush(&mut self) {
        while self.retired_controls.pop().is_ok() {}
        if let Some(target) = self.pending.take()
            && let Err(rtrb::PushError::Full(target)) = self.producer.push(target)
        {
            self.pending = Some(target);
        }
    }
    #[cfg(test)]
    pub fn queued(&self) -> usize {
        self.producer.buffer().capacity() - self.producer.slots()
    }
    pub fn abandoned(&mut self) -> bool {
        if self.producer.is_abandoned() {
            while self.retired_controls.pop().is_ok() {}
            while self.retired.pop().is_ok() {}
            true
        } else {
            false
        }
    }
    pub fn failed(&self) -> bool {
        self.failure.load(Ordering::Relaxed)
    }
    #[cfg(test)]
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
}
impl Receiver {
    pub(crate) fn changing(&self) -> bool {
        [&self.processor, &self.audition]
            .into_iter()
            .flatten()
            .any(|processor| !processor.settled())
    }
    /// Processes interleaved samples in channel order, starting with channel 0.
    /// The channel index must be below the count passed to `channel`.
    /// This main-EQ stage advances the control clock and installs queued main/audition targets.
    /// For listening, pass its result to [`Self::heard`] at the same channel index.
    /// Processing failures are latched; the listening stage then emits silence.
    pub fn process(&mut self, sample: f32, channel: usize) -> f32 {
        if channel == 0 {
            if self.frames.is_multiple_of(64) {
                let mut latest = None;
                // Reserve retirement capacity before popping any owned plan.
                // A worker can free slots concurrently, but cannot take ours.
                let available = self.retire_controls.slots().min(2);
                for _ in 0..available {
                    if let Ok(target) = self.consumer.pop() {
                        if target.session == self.session && target.revision > self.revision {
                            if let Some(previous) = latest.replace(target) {
                                let _ = self.retire_controls.push(previous);
                            }
                        } else {
                            let _ = self.retire_controls.push(target);
                        }
                    }
                }
                if let Some(target) = latest {
                    self.processor.as_mut().unwrap().set_target(&target.plan);
                    let audition = self.audition.as_mut().unwrap();
                    if let Some(plan) = &target.audition {
                        audition.set_target(plan);
                    } else {
                        audition.clear_target();
                    }
                    self.revision = target.revision;
                    // Receipt belongs to the logical session/edit, not this receiver.
                    // Track it even with capture off, and retire its Arc with the target.
                    let first_receipt = target
                        .received
                        .fetch_max(target.revision, Ordering::Relaxed)
                        < target.revision;
                    if first_receipt
                        && (PROFILING.load(Ordering::Relaxed)
                            || DIAGNOSTICS.load(Ordering::Relaxed))
                    {
                        let micros = target
                            .requested
                            .elapsed()
                            .as_micros()
                            .min(u128::from(u64::MAX)) as u64;
                        if PROFILING.load(Ordering::Relaxed) {
                            LAST_US.store(micros, Ordering::Relaxed);
                            MAX_US.fetch_max(micros, Ordering::Relaxed);
                            COUNT.fetch_add(1, Ordering::Release);
                        }
                        if DIAGNOSTICS.load(Ordering::Relaxed) {
                            DIAG_LAST_US.store(micros, Ordering::Relaxed);
                            DIAG_MAX_US.fetch_max(micros, Ordering::Relaxed);
                            DIAG_COUNT.fetch_add(1, Ordering::Release);
                        }
                    }
                    let _ = self.retire_controls.push(target);
                }
            }
            self.frames = self.frames.wrapping_add(1);
        }
        let processor = self.processor.as_mut().unwrap();
        let value = processor.process_sample(sample, channel);
        if processor.failed() {
            self.failure.store(true, Ordering::Relaxed);
        }
        value
    }
    /// Applies the temporary audition filter to the output of [`Self::process`].
    /// Call both stages once per sample in the same channel order. This stage does not
    /// receive queued controls or advance the control clock, and emits silence after failure.
    pub fn heard(&mut self, sample: f32, channel: usize) -> f32 {
        if self.failure.load(Ordering::Relaxed) {
            return 0.0;
        }
        let processor = self.audition.as_mut().unwrap();
        let value = processor.process_sample(sample, channel);
        if processor.failed() {
            self.failure.store(true, Ordering::Relaxed);
        }
        value
    }
    #[cfg(test)]
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        for processor in [self.processor.take(), self.audition.take()]
            .into_iter()
            .flatten()
        {
            // Two preallocated processors retire together; worker retains the consumer
            // until the target queue reports abandonment.
            let _ = self.retire.push(processor);
        }
    }
}

#[cfg(test)]
#[path = "tests/live.rs"]
mod tests;
