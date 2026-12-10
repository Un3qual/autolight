//! Playback worker, output sessions and retired source ownership.
use super::buffer::{AudioClock, BufferedStream, PcmWriter, pcm_buffer};
use super::stream::WavStream;
use super::{Desired, EqControl, Shared, Snapshot};
use crate::{audio_monitor::EqMonitor, live};
use rodio::{Player, mixer::Mixer};
use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};
pub(super) struct PreparedAudio {
    pub(super) stream: BufferedStream,
    pub(super) writer: PcmWriter,
    pub(super) wav: WavStream,
    pub(super) eq: Option<live::Sender>,
}
impl PreparedAudio {
    pub(super) fn new(mut wav: WavStream) -> Self {
        let (mut writer, stream) = pcm_buffer(wav.spec.channels, wav.spec.sample_rate);
        writer.fill(&mut wav);
        Self {
            stream,
            writer,
            wav,
            eq: None,
        }
    }
    pub(super) fn set_eq(
        &mut self,
        control: Option<EqControl>,
        monitor: &EqMonitor,
    ) -> Result<(), String> {
        if let Some(control) = control {
            if control.plan.sample_rate() != self.wav.spec.sample_rate
                || control
                    .audition
                    .as_ref()
                    .is_some_and(|p| p.sample_rate() != self.wav.spec.sample_rate)
            {
                return Err("EQ sample rate does not match its audio source".into());
            }
            let (mut sender, receiver) = live::channel(
                control.session.0,
                &control.plan,
                usize::from(self.wav.spec.channels),
            )?;
            sender.offer_control_at(
                control.session.0,
                control.revision,
                control.plan,
                control.audition,
                control.requested,
                control.received,
            );
            self.stream.capture = Some(monitor.capture(
                usize::from(self.wav.spec.channels),
                self.wav.spec.sample_rate,
            ));
            self.stream.eq = Some(receiver);
            self.eq = Some(sender);
        }
        Ok(())
    }
}

/// An installed session owns all mandatory playback resources together.
pub(super) struct Session {
    target: (u64, u64),
    pub(super) eq: Option<live::Sender>,
    pub(super) gain_target: Arc<std::sync::atomic::AtomicBool>,
    pub(super) player: Player,
    pub(super) decode: (PcmWriter, WavStream),
    pub(super) clock: Arc<AudioClock>,
}
pub(super) struct RetiredAudio {
    pub(super) writer: PcmWriter,
    pub(super) eq: Option<live::Sender>,
    pub(super) _clock: Arc<AudioClock>,
    pub(super) _gain_target: Arc<std::sync::atomic::AtomicBool>,
}
impl RetiredAudio {
    pub(super) fn abandoned(&mut self) -> bool {
        // rtrb's acquire load pairs with the consumer's release on final drop.
        self.writer.producer.is_abandoned() && self.eq.as_mut().is_none_or(|s| s.abandoned())
    }
}
impl Session {
    pub(super) fn retire(self, retired: &mut Vec<RetiredAudio>) {
        let Self {
            player,
            decode: (writer, wav),
            eq,
            clock,
            gain_target,
            ..
        } = self;
        // Player drop requests a stop; its queued source retires on the callback.
        drop(player);
        retired.push(RetiredAudio {
            writer,
            eq,
            _clock: clock,
            _gain_target: gain_target,
        });
        drop(wav);
    }
    pub(super) fn install(
        slot: &mut Option<Self>,
        audio: PreparedAudio,
        mixer: &Mixer,
        desired: &Desired,
        retired: &mut Vec<RetiredAudio>,
    ) {
        if let Some(previous) = slot.take() {
            previous.retire(retired);
        }
        // Pause before appending so a paused seek cannot leak the first samples.
        let player = Player::connect_new(mixer);
        player.pause();
        let clock = audio.stream.clock.clone();
        let gain_target = audio.stream.gain_target.clone();
        player.append(audio.stream);
        let session = Self {
            target: desired.target(),
            player,
            decode: (audio.writer, audio.wav),
            eq: audio.eq,
            clock,
            gain_target,
        };
        if desired.playing {
            session.player.play();
        }
        *slot = Some(session);
    }
    pub(super) fn update_eq(&mut self, control: Option<EqControl>) {
        if let (Some(sender), Some(control)) = (&mut self.eq, control) {
            sender.offer_control_at(
                control.session.0,
                control.revision,
                control.plan,
                control.audition,
                control.requested,
                control.received,
            );
        }
    }
    pub(super) fn refill(&mut self) {
        if let Some(sender) = &mut self.eq {
            sender.flush();
        }
        let (writer, wav) = &mut self.decode;
        writer.fill(wav);
    }
    pub(super) fn position(&self) -> (f64, bool) {
        let wav = &self.decode.1;
        let channels = u64::from(self.clock.channels);
        // Use the same sample boundary for EOF and the reported position after a seek.
        let samples =
            u64::from(wav.start_frame) * channels + self.clock.samples.load(Ordering::Relaxed);
        let total_samples = wav.reader.sample_count();
        let seconds = samples.min(total_samples) as f64
            / f64::from(self.clock.channels)
            / f64::from(self.clock.rate);
        (seconds, samples >= total_samples)
    }
}

pub(super) fn prepare_latest<T>(
    shared: &Shared,
    desired: &Desired,
    prepare: impl FnOnce() -> Result<T, String>,
) -> Result<Option<(Desired, T)>, String> {
    let result = prepare();
    let state = shared.state.lock().unwrap();
    if state.shutdown || state.desired.target() != desired.target() {
        return Ok(None);
    }
    result.map(|prepared| Some((state.desired.clone(), prepared)))
}

pub(super) struct Output {
    pub(super) _device: Option<rodio::MixerDeviceSink>,
    pub(super) mixer: Mixer,
}
impl Output {
    pub(super) fn open(shared: &Arc<Shared>) -> Result<Self, String> {
        let error_shared = shared.clone();
        let mut stream = rodio::DeviceSinkBuilder::from_default_device()
            .map_err(|e| format!("Cannot open audio output: {e}. Press Play to retry."))?
            .with_buffer_size(rodio::cpal::BufferSize::Fixed(512))
            .with_error_callback(move |e| {
                let mut state = error_shared.state.lock().unwrap();
                state.diagnostics.stream_errors += 1;
                state.device_error = Some(e.to_string());
                drop(state);
                error_shared.wake.notify_one();
            })
            .open_sink_or_fallback()
            .map_err(|e| format!("Cannot open audio output: {e}. Press Play to retry."))?;
        stream.log_on_drop(false);
        eprintln!("AUDIO_OUTPUT {:?}", stream.config());
        let config = stream.config();
        use rodio::cpal::traits::{DeviceTrait, HostTrait};
        let requested_device = rodio::cpal::default_host()
            .default_output_device()
            .and_then(|d| d.description().ok())
            .map(|d| d.name().to_owned());
        {
            let mut state = shared.state.lock().unwrap();
            state.diagnostics.requested_device = requested_device;
            state.diagnostics.sample_rate = Some(config.sample_rate().get());
            state.diagnostics.channels = Some(config.channel_count().get());
            state.diagnostics.buffer_frames = match config.buffer_size() {
                rodio::cpal::BufferSize::Fixed(frames) => Some(*frames),
                rodio::cpal::BufferSize::Default => None,
            };
            state.diagnostics.sample_format = Some(format!("{:?}", config.sample_format()));
        }
        let (mixer, frames) = rodio::mixer::mixer(config.channel_count(), config.sample_rate());
        // Keep the inner mixer attached while paused or between tracks.
        mixer.add(rodio::source::Zero::new(
            config.channel_count(),
            config.sample_rate(),
        ));
        stream.mixer().add(shared.monitor.tap(frames));
        Ok(Self {
            _device: Some(stream),
            mixer,
        })
    }
}
pub(super) fn run(shared: Arc<Shared>) {
    run_with_output(shared, Output::open);
}
pub(super) fn run_with_output(
    shared: Arc<Shared>,
    mut open_output: impl FnMut(&Arc<Shared>) -> Result<Output, String>,
) {
    let mut output: Option<Output> = None;
    let mut session: Option<Session> = None;
    let mut retired_audio: Vec<RetiredAudio> = Vec::new();
    let mut acknowledged_revision = 0;
    // A retry after losing the session still fades in on a different source.
    let mut last_installed_source = 0;
    let mut eq_revision = 0;
    let mut metrics_seen = 0;
    'worker: loop {
        retired_audio.retain_mut(|audio| !audio.abandoned());
        let (mut desired, device_error, previous_position) = {
            let mut state = shared.state.lock().unwrap();
            while !state.shutdown
                && state.desired.revision == acknowledged_revision
                && state.desired.eq_revision == eq_revision
                && state.device_error.is_none()
            {
                if state.snapshot.playing
                    || session
                        .as_ref()
                        .and_then(|s| s.eq.as_ref())
                        .is_some_and(|s| s.pending())
                {
                    state = shared
                        .wake
                        .wait_timeout(state, Duration::from_millis(8))
                        .unwrap()
                        .0;
                    break;
                }
                if !retired_audio.is_empty() {
                    // Reclaim stopped sources without retrying unchanged failed intent.
                    drop(
                        shared
                            .wake
                            .wait_timeout(state, Duration::from_millis(8))
                            .unwrap(),
                    );
                    continue 'worker;
                }
                state = shared.wake.wait(state).unwrap();
            }
            if state.shutdown {
                drop(state);
                drop(output.take());
                if let Some(previous) = session.take() {
                    previous.retire(&mut retired_audio);
                }
                for audio in &mut retired_audio {
                    audio.abandoned();
                }
                return;
            }
            let previous_position =
                if state.snapshot.source_revision == state.desired.source_revision {
                    state.snapshot.seconds
                } else {
                    0.0
                };
            (
                state.desired.clone(),
                state.device_error.take(),
                previous_position,
            )
        };
        let Some(source) = desired.source.clone() else {
            continue;
        };
        let device_lost = device_error.is_some();
        let result = (|| -> Result<Option<(f64, bool)>, String> {
            if let Some(error) = device_error {
                return Err(format!(
                    "Audio output stopped: {error}. Press Play to retry."
                ));
            }
            let output = match &mut output {
                Some(output) => output,
                slot => slot.insert(open_output(&shared)?),
            };
            if session
                .as_ref()
                .is_none_or(|active| active.target != desired.target())
            {
                let Some((latest, mut prepared)) = prepare_latest(&shared, &desired, || {
                    WavStream::open(&source, desired.seconds, Default::default())
                        .map(PreparedAudio::new)
                })?
                else {
                    return Ok(None);
                };
                if last_installed_source != 0 && last_installed_source != latest.source_revision {
                    if let Some(active) = &session {
                        active
                            .gain_target
                            .store(false, std::sync::atomic::Ordering::Relaxed);
                    }
                    if latest.playing {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    prepared.stream.gain = 0.0;
                }
                let Some((latest, mut prepared)) =
                    prepare_latest(&shared, &latest, || Ok(prepared))?
                else {
                    return Ok(None);
                };
                if let Some(active) = &session {
                    active.player.pause();
                }
                prepared.set_eq(latest.eq.clone(), &shared.eq_monitor)?;
                desired = latest;
                eq_revision = desired.eq_revision;
                shared.monitor.reset();
                shared.eq_monitor.reset();
                Session::install(
                    &mut session,
                    prepared,
                    &output.mixer,
                    &desired,
                    &mut retired_audio,
                );
                last_installed_source = desired.source_revision;
            }
            let active = session.as_mut().expect("matching playback session");
            if eq_revision != desired.eq_revision {
                active.update_eq(desired.eq.clone());
                eq_revision = desired.eq_revision;
            }
            active.refill();
            if let Some((count, last, max)) = live::metrics_since(&mut metrics_seen) {
                eprintln!(
                    "EQ_CONTROL_LATENCY count={count} first_sample_ms={:.3} max_first_sample_ms={:.3} transition_ms=20",
                    last as f64 / 1000.0,
                    max as f64 / 1000.0
                );
            }
            if active.eq.as_ref().is_some_and(|sender| sender.failed()) {
                return Err("Live EQ encountered invalid audio".into());
            }
            if let Some(error) = active.decode.1.error.lock().unwrap().take() {
                return Err(error);
            }
            if desired.playing {
                active.player.play();
            } else {
                active.player.pause();
            }
            Ok(Some(active.position()))
        })();
        let (seconds, at_end, error) = match result {
            Ok(Some((seconds, at_end))) => (seconds, at_end, None),
            Ok(None) => continue 'worker,
            Err(error) => (previous_position, false, Some(error)),
        };
        let playing = error.is_none() && desired.playing && !at_end;
        if !playing && let Some(active) = &session {
            active.player.pause();
        }
        if error.is_some() {
            if let Some(previous) = session.take() {
                previous.retire(&mut retired_audio);
            }
            if device_lost {
                output = None;
            }
            shared.monitor.reset();
            shared.eq_monitor.reset();
            eq_revision = desired.eq_revision;
        }
        acknowledged_revision = desired.revision;
        let snapshot = Snapshot {
            revision: acknowledged_revision,
            source_revision: desired.source_revision,
            seek_revision: desired.seek_revision,
            seconds,
            playing,
            error,
        };
        shared.state.lock().unwrap().publish(snapshot);
    }
}
