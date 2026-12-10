use super::{
    BLOCK, EqReading, HISTORY, POINTS, QUEUE, Reading,
    capture::{Chunk, EqBlock, Frames, OutputBlock},
};
use autolight_audio::eq::spectrum::{Analyzer, Settings, SpectrumReading};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

pub(super) struct Incoming<P> {
    pub(super) consumer: rtrb::Consumer<Chunk<P>>,
    pub(super) latest: Arc<AtomicU64>,
    pub(super) window: usize,
    last_sequence: u64,
}

struct Position {
    sequence: u64,
    lag: u64,
    // None for blocks too old for the live meter or EQ activity.
    contiguous: Option<bool>,
}

impl<P> Incoming<P> {
    pub(super) fn new(
        consumer: rtrb::Consumer<Chunk<P>>,
        latest: Arc<AtomicU64>,
        rate: u32,
    ) -> Self {
        Self {
            consumer,
            latest,
            window: (rate as usize / 50).clamp(2, HISTORY / 2),
            last_sequence: 0,
        }
    }

    fn drain(&mut self, generation: u64, mut visit: impl FnMut(&P, Position)) -> u64 {
        let latest = self.latest.load(Ordering::Acquire);
        let max_lag = (self.window / BLOCK).max(1) as u64;
        for _ in 0..QUEUE {
            let Ok(chunk) = self.consumer.pop() else {
                break;
            };
            if chunk.generation != generation {
                continue;
            }
            let lag = latest.saturating_sub(chunk.sequence);
            let contiguous = (lag <= max_lag).then(|| {
                let contiguous = chunk.sequence == self.last_sequence + 1;
                self.last_sequence = chunk.sequence;
                contiguous
            });
            visit(
                &chunk.payload,
                Position {
                    sequence: chunk.sequence,
                    lag,
                    contiguous,
                },
            );
        }
        latest
    }

    fn expired(&self, latest: u64) -> bool {
        latest.saturating_sub(self.last_sequence) > (self.window / BLOCK).max(1) as u64
    }
}

struct Spectra<const N: usize> {
    analyzers: Option<[Analyzer; N]>,
    last_sequence: u64,
    rate: u32,
    updated: Instant,
}

impl<const N: usize> Spectra<N> {
    fn new(rate: u32) -> Self {
        Self {
            analyzers: None,
            last_sequence: 0,
            rate,
            updated: Instant::now(),
        }
    }

    fn configure(&mut self, enabled: bool, settings: Settings) {
        if !enabled {
            self.analyzers = None;
            return;
        }
        let analyzers = self.analyzers.get_or_insert_with(|| {
            self.last_sequence = 0;
            std::array::from_fn(|_| Analyzer::new(self.rate))
        });
        for analyzer in analyzers {
            analyzer.configure(settings);
        }
    }

    fn reset(&mut self, generation: u64) {
        self.last_sequence = 0;
        for analyzer in self.analyzers.iter_mut().flatten() {
            analyzer.reset(generation);
        }
    }

    fn push(
        &mut self,
        frames: [&Frames; N],
        generation: u64,
        position: &Position,
        post_changing: bool,
    ) {
        if position.lag < QUEUE as u64
            && let Some(analyzers) = &mut self.analyzers
        {
            let contiguous = position.sequence == self.last_sequence + 1;
            for (analyzer, frames) in analyzers.iter_mut().zip(frames) {
                analyzer.push_frames(frames, generation, contiguous);
            }
            if post_changing && let Some(post) = analyzers.last_mut() {
                post.filter_changing();
            }
            self.last_sequence = position.sequence;
        }
    }

    fn read(
        &mut self,
        elapsed: std::time::Duration,
        generation: u64,
        latest: u64,
    ) -> [Option<Arc<SpectrumReading>>; N] {
        std::array::from_fn(|i| {
            let analyzer = &mut self.analyzers.as_mut()?[i];
            if latest.saturating_sub(self.last_sequence) >= QUEUE as u64 {
                analyzer.reset(generation);
            }
            analyzer.reading(elapsed)
        })
    }

    fn elapsed(&mut self) -> std::time::Duration {
        let elapsed = self.updated.elapsed();
        self.updated = Instant::now();
        elapsed
    }
}

pub(crate) struct OutputReader {
    spectra: Spectra<1>,
    history: Vec<[f32; 2]>,
    write: usize,
    count: usize,
    reading: Reading,
}

impl OutputReader {
    pub(super) fn new(rate: u32) -> Self {
        Self {
            spectra: Spectra::new(rate),
            history: vec![[0.0; 2]; HISTORY],
            write: 0,
            count: 0,
            reading: Reading::default(),
        }
    }

    pub(super) fn read(
        &mut self,
        incoming: &mut Incoming<OutputBlock>,
        generation: u64,
        enabled: bool,
        settings: Settings,
    ) -> Reading {
        let elapsed = self.spectra.elapsed();
        self.spectra.configure(enabled, settings);
        if self.reading.generation != generation {
            incoming.last_sequence = 0;
            self.spectra.reset(generation);
            self.clear(generation);
        }
        let (mut peak, mut squares, mut samples) = (0.0_f32, 0.0_f64, 0_usize);
        let latest = incoming.drain(generation, |block, position| {
            self.spectra
                .push([&block.frames], generation, &position, false);
            let Some(contiguous) = position.contiguous else {
                return;
            };
            if !contiguous {
                self.count = 0;
            }
            for &frame in &block.frames {
                self.history[self.write] = frame;
                self.write = (self.write + 1) % HISTORY;
                self.count = (self.count + 1).min(HISTORY);
            }
            peak = peak.max(block.peak);
            squares += block.squares;
            samples += block.samples;
        });
        if samples > 0 {
            self.reading.peak = peak;
            self.reading.rms = (squares / samples as f64).sqrt() as f32;
            self.reading.active = true;
            self.update_scope(incoming.window);
        } else if incoming.expired(latest) {
            self.clear(generation);
        }
        [self.reading.spectrum] = self.spectra.read(elapsed, generation, latest);
        self.reading.clone()
    }

    fn clear(&mut self, generation: u64) {
        self.count = 0;
        self.reading = Reading {
            generation,
            ..Default::default()
        };
    }

    fn at(&self, index: usize) -> [f32; 2] {
        self.history[(self.write + HISTORY - self.count + index) % HISTORY]
    }

    fn update_scope(&mut self, window: usize) {
        let window = window.min(self.count);
        let end = self.count - window;
        let peak_channels = (end..self.count).fold([0.0_f32; 2], |max, i| {
            let frame = self.at(i);
            [max[0].max(frame[0].abs()), max[1].max(frame[1].abs())]
        });
        let channel = usize::from(peak_channels[1] > peak_channels[0]);
        let start = ((end.saturating_sub(window) + 1)..=end)
            .rev()
            .find(|&i| self.at(i - 1)[channel] <= 0.0 && self.at(i)[channel] > 0.0)
            .unwrap_or(end);
        for i in 0..POINTS {
            self.reading.scope[i] = self.at(start + i * (window - 1) / (POINTS - 1));
        }
    }
}

pub(crate) struct EqReader {
    spectra: Spectra<2>,
    reading: EqReading,
}

impl EqReader {
    pub(super) fn new(rate: u32) -> Self {
        Self {
            spectra: Spectra::new(rate),
            reading: EqReading::default(),
        }
    }

    pub(super) fn read(
        &mut self,
        incoming: &mut Incoming<EqBlock>,
        generation: u64,
        enabled: bool,
        settings: Settings,
    ) -> EqReading {
        let elapsed = self.spectra.elapsed();
        self.spectra.configure(enabled, settings);
        if self.reading.generation != generation {
            incoming.last_sequence = 0;
            self.spectra.reset(generation);
            self.reading.generation = generation;
            self.reading.active = false;
        }
        let mut recent = false;
        let latest = incoming.drain(generation, |block, position| {
            recent |= position.contiguous.is_some();
            self.spectra.push(
                [&block.pre, &block.post],
                generation,
                &position,
                block.changing,
            );
        });
        self.reading.active = recent || (self.reading.active && !incoming.expired(latest));
        [self.reading.pre_spectrum, self.reading.spectrum] =
            self.spectra.read(elapsed, generation, latest);
        self.reading.clone()
    }
}
