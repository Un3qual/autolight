//! Output capture, visualizer readings and meter response.
mod capture;
mod meter;
mod reader;

use autolight_audio::eq::spectrum::{Settings, SpectrumReading};
use capture::{Capture, EqBlock, OutputBlock};
pub(crate) use capture::{EqCapture, Tap};
pub use meter::{Ballistics, db};
use reader::{EqReader, Incoming, OutputReader};
use rodio::Source;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

pub const POINTS: usize = 256;
const BLOCK: usize = 256;
const QUEUE: usize = 32;
const HISTORY: usize = 4096;

#[derive(Clone, PartialEq)]
pub struct Reading {
    pub scope: [[f32; 2]; POINTS],
    pub rms: f32,
    pub peak: f32,
    pub generation: u64,
    pub active: bool,
    pub spectrum: Option<Arc<SpectrumReading>>,
}
impl Default for Reading {
    fn default() -> Self {
        Self {
            scope: [[0.0; 2]; POINTS],
            rms: 0.0,
            peak: 0.0,
            generation: 0,
            active: false,
            spectrum: None,
        }
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct EqReading {
    pub generation: u64,
    pub active: bool,
    pub spectrum: Option<Arc<SpectrumReading>>,
    pub pre_spectrum: Option<Arc<SpectrumReading>>,
}

pub(crate) type Monitor = TapMonitor<OutputBlock, OutputReader>;
pub(crate) type EqMonitor = TapMonitor<EqBlock, EqReader>;

pub(crate) struct TapMonitor<P, R> {
    dropped: Arc<AtomicU64>,
    generation: Arc<AtomicU64>,
    spectrum_enabled: AtomicBool,
    spectrum_settings: Mutex<Settings>,
    reader: Mutex<Option<(Incoming<P>, R)>>,
    // Keep queue storage and its sequence counter alive until the producer drops.
    retired: Mutex<Vec<Incoming<P>>>,
}

impl<P, R> Default for TapMonitor<P, R> {
    fn default() -> Self {
        Self {
            dropped: Arc::default(),
            generation: Arc::default(),
            spectrum_enabled: AtomicBool::default(),
            spectrum_settings: Mutex::default(),
            reader: Mutex::default(),
            retired: Mutex::default(),
        }
    }
}

impl Monitor {
    /// Allocate and connect on the audio worker, never in the output callback.
    pub fn tap<S: Source>(&self, source: S) -> Tap<S> {
        let rate = source.sample_rate().get();
        let capture = self.connect(
            usize::from(source.channels().get()),
            rate,
            OutputReader::new(rate),
        );
        Tap { source, capture }
    }

    pub fn read(&self) -> Reading {
        self.read_with(OutputReader::read)
    }
}

impl EqMonitor {
    pub fn capture(&self, channels: usize, rate: u32) -> EqCapture {
        self.connect(channels, rate, EqReader::new(rate))
    }

    pub fn read(&self) -> EqReading {
        self.read_with(EqReader::read)
    }
}

impl<P: Default, R> TapMonitor<P, R> {
    /// Blocks dropped by the visualizer capture queue; audio playback continues.
    pub fn capture_drops(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    pub fn set_spectrum_enabled(&self, enabled: bool) {
        self.spectrum_enabled.store(enabled, Ordering::Release);
    }

    pub fn set_spectrum_settings(&self, settings: Settings) {
        *self.spectrum_settings.lock().unwrap() = settings.resolved();
    }

    fn connect(&self, channels: usize, rate: u32, state: R) -> Capture<P> {
        self.reset();
        let (producer, consumer) = rtrb::RingBuffer::new(QUEUE);
        let latest = Arc::new(AtomicU64::new(0));
        let mut reader = self.reader.lock().unwrap();
        let mut retired = self.retired.lock().unwrap();
        retired.retain(|queue| !queue.consumer.is_abandoned());
        if let Some((old, _)) = reader.take() {
            retired.push(old);
        }
        *reader = Some((Incoming::new(consumer, latest.clone(), rate), state));
        Capture::new(
            producer,
            self.dropped.clone(),
            latest,
            self.generation.clone(),
            channels,
        )
    }

    pub fn reset(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }

    fn read_with<T: Default>(
        &self,
        read: impl FnOnce(&mut R, &mut Incoming<P>, u64, bool, Settings) -> T,
    ) -> T {
        self.retired
            .lock()
            .unwrap()
            .retain(|queue| !queue.consumer.is_abandoned());
        let generation = self.generation.load(Ordering::Acquire);
        let settings = *self.spectrum_settings.lock().unwrap();
        self.reader
            .lock()
            .unwrap()
            .as_mut()
            .map_or_else(T::default, |(incoming, state)| {
                read(
                    state,
                    incoming,
                    generation,
                    self.spectrum_enabled.load(Ordering::Acquire),
                    settings,
                )
            })
    }
}

#[cfg(test)]
#[path = "../tests/audio_monitor.rs"]
mod tests;
