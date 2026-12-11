//! Bounded sample buffering and allocation-free device-side iteration.
use crate::live;
use rodio::Source;
use std::{sync::Arc, time::Duration};
pub(super) struct AudioClock {
    pub(super) samples: std::sync::atomic::AtomicU64,
    pub(super) channels: u16,
    pub(super) rate: u32,
}
pub(super) struct PcmWriter {
    pub(super) producer: rtrb::Producer<f32>,
    pub(super) channels: usize,
    pub(super) eof: Arc<std::sync::atomic::AtomicBool>,
}
impl PcmWriter {
    pub(super) fn fill(&mut self, source: &mut impl Iterator<Item = f32>) {
        // A finite fill bounds decoding even if the device consumes concurrently.
        let frames = self.producer.slots() / self.channels;
        let mut frame = [0.0; 2];
        for _ in 0..frames {
            for value in &mut frame[..self.channels] {
                let Some(sample) = source.next() else {
                    self.eof.store(true, std::sync::atomic::Ordering::Release);
                    return;
                };
                *value = sample;
            }
            for &value in &frame[..self.channels] {
                self.producer.push(value).unwrap();
            }
        }
    }
}
pub(super) struct BufferedStream {
    pub(super) capture: Option<crate::audio_monitor::EqCapture>,
    pub(super) eq: Option<live::Receiver>,
    pub(super) gain: f32,
    pub(super) gain_target: Arc<std::sync::atomic::AtomicBool>,
    pub(super) index: usize,
    pub(super) data_frame: bool,
    #[cfg(test)]
    pub(super) on_short_read: Option<Box<dyn FnOnce() + Send>>,
    pub(super) eof: Arc<std::sync::atomic::AtomicBool>,
    pub(super) clock: Arc<AudioClock>,
    // Drop last: abandonment tells the worker all callback owners have retired.
    pub(super) consumer: rtrb::Consumer<f32>,
}
pub(super) fn pcm_buffer(channels: u16, rate: u32) -> (PcmWriter, BufferedStream) {
    debug_assert!(matches!(channels, 1 | 2));
    let channels_len = usize::from(channels);
    // Keep at least 50 ms ahead of the worker's 8 ms poll, in complete source
    // frames. Preserve the small-format reserve; cap extreme rates at 8 MiB.
    let max_frames = (8 * 1024 * 1024 / std::mem::size_of::<f32>() / channels_len).max(1);
    let frames = (rate as usize)
        .div_ceil(20)
        .max(16_384_usize.div_ceil(channels_len))
        .min(max_frames);
    let (producer, consumer) = rtrb::RingBuffer::new(frames * channels_len);
    let eof = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let clock = Arc::new(AudioClock {
        samples: std::sync::atomic::AtomicU64::new(0),
        channels,
        rate,
    });
    (
        PcmWriter {
            producer,
            channels: channels_len,
            eof: eof.clone(),
        },
        BufferedStream {
            capture: None,
            eq: None,
            gain: 1.0,
            gain_target: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            consumer,
            index: channels_len,
            data_frame: false,
            #[cfg(test)]
            on_short_read: None,
            eof,
            clock,
        },
    )
}
impl Iterator for BufferedStream {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let channels = usize::from(self.clock.channels);
        if self.index == channels {
            self.index = 0;
            let target = if self.gain_target.load(std::sync::atomic::Ordering::Relaxed) {
                1.0
            } else {
                0.0
            };
            let step = 1.0 / (self.clock.rate as f32 * 0.005).max(1.0);
            self.gain = if self.gain < target {
                (self.gain + step).min(target)
            } else {
                (self.gain - step).max(target)
            };
            // Only take complete interleaved frames. A starvation gap cannot
            // shift channel ordering when decoding resumes halfway through it.
            self.data_frame = self.consumer.slots() >= channels;
            #[cfg(test)]
            if !self.data_frame
                && let Some(fill) = self.on_short_read.take()
            {
                fill();
            }
            if !self.data_frame
                && (self.eof.load(std::sync::atomic::Ordering::Acquire)
                    || self.consumer.is_abandoned())
            {
                // The writer may have finished a frame between the slot count
                // and publishing EOF. Re-read after observing the terminal flag.
                self.data_frame = self.consumer.slots() >= channels;
                if !self.data_frame {
                    self.index = channels;
                    return None;
                }
            }
        }
        // The consumer owns removal: a complete frame observed above cannot
        // disappear while its channels are returned one sample at a time.
        let sample = if self.data_frame {
            self.consumer.pop().unwrap()
        } else {
            0.0
        };
        let value = self
            .eq
            .as_mut()
            .map_or(sample, |eq| eq.process(sample, self.index));
        let value = self
            .eq
            .as_mut()
            .map_or(value, |eq| eq.heard(value, self.index));
        if let Some(capture) = &mut self.capture {
            capture.sample(
                sample,
                value,
                self.eq.as_ref().is_some_and(live::Receiver::changing),
            );
        }
        let value = value * self.gain;
        self.index += 1;
        if self.data_frame {
            self.clock
                .samples
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        Some(value)
    }
}
impl Source for BufferedStream {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.clock.channels.try_into().unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.clock.rate.try_into().unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
