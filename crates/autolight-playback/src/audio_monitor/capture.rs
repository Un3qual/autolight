use super::BLOCK;
use rodio::Source;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

pub(super) type Frames = [[f32; 2]; BLOCK];

pub(super) struct Chunk<P> {
    pub(super) payload: P,
    pub(super) generation: u64,
    pub(super) sequence: u64,
}

pub(crate) struct OutputBlock {
    pub(super) frames: Frames,
    pub(super) peak: f32,
    pub(super) squares: f64,
    pub(super) samples: usize,
}

impl Default for OutputBlock {
    fn default() -> Self {
        Self {
            frames: [[0.0; 2]; BLOCK],
            peak: 0.0,
            squares: 0.0,
            samples: 0,
        }
    }
}

pub(crate) struct EqBlock {
    pub(super) pre: Frames,
    pub(super) post: Frames,
    pub(super) changing: bool,
}

impl Default for EqBlock {
    fn default() -> Self {
        Self {
            pre: [[0.0; 2]; BLOCK],
            post: [[0.0; 2]; BLOCK],
            changing: false,
        }
    }
}

/// Pass-through after mixing/resampling. Audio never waits for the reader.
pub(crate) struct Tap<S> {
    pub(super) source: S,
    pub(super) capture: Capture<OutputBlock>,
}

pub(crate) type EqCapture = Capture<EqBlock>;

pub(crate) struct Capture<P> {
    pub(super) dropped: Arc<AtomicU64>,
    pub(super) producer: rtrb::Producer<Chunk<P>>,
    pub(super) latest: Arc<AtomicU64>,
    pub(super) generation: Arc<AtomicU64>,
    block: P,
    block_generation: u64,
    sequence: u64,
    channel: usize,
    channels: usize,
    index: usize,
}

impl<P: Default> Capture<P> {
    pub(super) fn new(
        producer: rtrb::Producer<Chunk<P>>,
        dropped: Arc<AtomicU64>,
        latest: Arc<AtomicU64>,
        generation: Arc<AtomicU64>,
        channels: usize,
    ) -> Self {
        Self {
            producer,
            dropped,
            latest,
            generation,
            block: P::default(),
            block_generation: 0,
            sequence: 0,
            channel: 0,
            channels,
            index: 0,
        }
    }

    fn record(&mut self, sample: impl FnOnce(&mut P, usize, usize, bool)) {
        if self.channel == 0 {
            let generation = self.generation.load(Ordering::Acquire);
            if generation != self.block_generation {
                self.block = P::default();
                self.block_generation = generation;
                self.index = 0;
            }
        }
        sample(
            &mut self.block,
            self.index,
            self.channel,
            self.channels == 1,
        );
        self.channel += 1;
        if self.channel != self.channels {
            return;
        }
        self.channel = 0;
        self.index += 1;
        if self.index == BLOCK {
            self.sequence += 1;
            // Readers can detect a stalled queue even when this block is dropped.
            self.latest.store(self.sequence, Ordering::Release);
            if self
                .producer
                .push(Chunk {
                    payload: std::mem::take(&mut self.block),
                    generation: self.block_generation,
                    sequence: self.sequence,
                })
                .is_err()
            {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
            self.index = 0;
        }
    }
}

fn finite(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

fn store_frame(frame: &mut [f32; 2], channel: usize, mono: bool, sample: f32) {
    if mono {
        *frame = [sample; 2];
    } else if channel < 2 {
        frame[channel] = sample;
    }
}

impl EqCapture {
    pub fn sample(&mut self, pre: f32, post: f32, changing: bool) {
        self.record(|block, index, channel, mono| {
            store_frame(&mut block.pre[index], channel, mono, finite(pre));
            store_frame(&mut block.post[index], channel, mono, finite(post));
            block.changing |= changing;
        });
    }
}

impl<S: Source> Iterator for Tap<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let sample = self.source.next()?;
        self.capture.record(|block, index, channel, mono| {
            let value = finite(sample);
            store_frame(&mut block.frames[index], channel, mono, value);
            block.peak = block.peak.max(value.abs());
            block.squares += f64::from(value) * f64::from(value);
            block.samples += 1;
        });
        Some(sample)
    }
}

impl<S: Source> Source for Tap<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.source.channels()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }
}
