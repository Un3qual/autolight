//! Playback intent and public controls; decoding, buffering and device sessions stay internal.
mod buffer;
mod stream;
mod worker;
use crate::{
    audio_monitor::{EqMonitor, EqReading, Monitor, Reading},
    live,
};
use autolight_audio::{eq::dsp::CompiledEq, source::WaveformSource};
#[cfg(test)]
use buffer::pcm_buffer;
use std::{
    sync::{Arc, Condvar, Mutex, atomic::AtomicU64},
    time::Instant,
};
#[cfg(test)]
use stream::WavStream;
use worker::run;
#[cfg(test)]
use worker::{Output, PreparedAudio, Session, prepare_latest, run_with_output};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EqSessionId(pub(crate) u64);
#[derive(Clone)]
pub(crate) struct EqControl {
    pub(crate) session: EqSessionId,
    pub(crate) revision: u64,
    pub(crate) plan: CompiledEq,
    pub(crate) audition: Option<CompiledEq>,
    pub(crate) requested: Instant,
    // Transport reinstallation shares receipt history with the old receiver.
    pub(crate) received: Arc<AtomicU64>,
}

#[derive(Clone, Default)]
pub struct Desired {
    pub revision: u64,
    pub source_revision: u64,
    pub seek_revision: u64,
    pub source: Option<Arc<WaveformSource>>,
    pub seconds: f64,
    pub playing: bool,
    pub(crate) eq: Option<EqControl>,
    pub(crate) eq_revision: u64,
}
impl Desired {
    fn target(&self) -> (u64, u64) {
        (self.source_revision, self.seek_revision)
    }

    /// Whether the requested source has a live EQ stage.
    pub fn eq_active(&self) -> bool {
        self.eq.is_some()
    }
    /// Revision of the requested EQ settings or audition stage.
    pub fn eq_revision(&self) -> u64 {
        self.eq_revision
    }

    fn load(&mut self, source: Arc<WaveformSource>) {
        self.eq = None;
        self.eq_revision += 1;
        self.source = Some(source);
        self.seconds = 0.0;
        self.playing = false;
        self.source_revision += 1;
        self.seek_revision += 1;
        self.revision += 1;
    }
    fn replace_source_at(&mut self, source: Arc<WaveformSource>, seconds: f64, playing: bool) {
        self.load(source);
        self.seek(seconds);
        self.set_playing(playing);
    }
    fn replace_source_with_eq_at(
        &mut self,
        source: Arc<WaveformSource>,
        plan: CompiledEq,
        seconds: f64,
        playing: bool,
    ) -> EqSessionId {
        self.replace_source_at(source, seconds, playing);
        let session = EqSessionId(self.source_revision);
        self.eq_revision += 1;
        self.eq = Some(EqControl {
            session,
            revision: self.eq_revision,
            plan,
            audition: None,
            requested: Instant::now(),
            received: Arc::default(),
        });
        session
    }
    fn clear_audition(&mut self) {
        if let Some(eq) = &mut self.eq
            && eq.audition.take().is_some()
        {
            self.eq_revision += 1;
            eq.revision = self.eq_revision;
            eq.requested = Instant::now();
        }
    }
    fn seek(&mut self, seconds: f64) {
        if seconds.is_finite()
            && let Some(source) = &self.source
        {
            let duration = source.duration_seconds();
            self.clear_audition();
            self.seconds = seconds.clamp(0.0, duration);
            self.seek_revision += 1;
            self.revision += 1;
        }
    }
    fn set_playing(&mut self, playing: bool) {
        if self.source.is_some() {
            if !playing {
                self.clear_audition();
            }
            self.playing = playing;
            self.revision += 1;
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Snapshot {
    pub revision: u64,
    pub source_revision: u64,
    pub seek_revision: u64,
    pub seconds: f64,
    pub playing: bool,
    pub error: Option<String>,
}
#[derive(Clone, Default, Debug, serde::Serialize)]
pub struct Diagnostics {
    pub requested_device: Option<String>,
    pub last_error: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
    pub buffer_frames: Option<u32>,
    pub sample_format: Option<String>,
    pub stream_errors: u64,
    pub capture_drops: u64,
    pub eq_capture_drops: u64,
    pub eq_controls: u64,
    pub eq_last_us: Option<u64>,
    pub eq_max_us: Option<u64>,
}
#[derive(Default)]
struct State {
    diagnostics: Diagnostics,
    desired: Desired,
    snapshot: Snapshot,
    device_error: Option<String>,
    shutdown: bool,
}
impl State {
    fn publish(&mut self, snapshot: Snapshot) {
        // A slow seek, EOF or error must never overwrite a newer user command.
        if snapshot.revision == self.desired.revision {
            self.desired.playing = snapshot.playing;
            if snapshot.error.is_some() {
                self.desired.seconds = snapshot.seconds;
            }
            self.snapshot = snapshot;
        }
    }
}
#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    monitor: Arc<Monitor>,
    eq_monitor: Arc<EqMonitor>,
}

/// UI requests only lock long enough to replace the latest intent. The worker
/// never holds this mutex during decoding, output setup or audio control.
#[derive(Default)]
pub struct Playback {
    shared: Arc<Shared>,
    started: bool,
}
impl Playback {
    /// Creates playback intent without opening an output device or starting a worker.
    #[cfg(any(test, feature = "test-support"))]
    pub fn offline(source: Arc<WaveformSource>) -> Self {
        let mut playback = Self::default();
        playback.started = true;
        playback.load(source);
        playback
    }

    /// Installs an imported source, resets position/playing intent and starts the
    /// worker on first use. The worker may open the device while paused.
    /// Startup/device failures are reported through `snapshot()`, not this call.
    pub fn load(&mut self, source: Arc<WaveformSource>) {
        self.shared.state.lock().unwrap().desired.load(source);
        self.shared.monitor.reset();
        self.shared.eq_monitor.reset();
        if !self.started {
            let shared = self.shared.clone();
            match std::thread::Builder::new()
                .name("autolight-audio".into())
                .spawn(move || run(shared))
            {
                Ok(_) => self.started = true,
                Err(error) => {
                    let mut state = self.shared.state.lock().unwrap();
                    let desired = state.desired.clone();
                    state.publish(Snapshot {
                        revision: desired.revision,
                        source_revision: desired.source_revision,
                        seek_revision: desired.seek_revision,
                        error: Some(format!("Cannot start audio worker: {error}")),
                        ..Default::default()
                    });
                }
            }
        }
        self.shared.wake.notify_one();
    }
    /// Replaces the source on an initialized playback worker and sets its position.
    /// Call `load` first; replacement itself does not start a worker.
    pub fn replace_source_at(&mut self, source: Arc<WaveformSource>, seconds: f64, playing: bool) {
        self.shared
            .state
            .lock()
            .unwrap()
            .desired
            .replace_source_at(source, seconds, playing);
        self.shared.monitor.reset();
        self.shared.eq_monitor.reset();
        self.shared.wake.notify_one();
    }
    /// Replaces the source and returns the opaque live-EQ session for updates.
    /// Like `replace_source_at`, this requires a worker initialized by `load`.
    pub fn replace_source_with_eq_at(
        &mut self,
        source: Arc<WaveformSource>,
        plan: CompiledEq,
        seconds: f64,
        playing: bool,
    ) -> EqSessionId {
        let session = self
            .shared
            .state
            .lock()
            .unwrap()
            .desired
            .replace_source_with_eq_at(source, plan, seconds, playing);
        self.shared.monitor.reset();
        self.shared.eq_monitor.reset();
        self.shared.wake.notify_one();
        session
    }
    pub fn update_eq(&self, session: EqSessionId, plan: CompiledEq) -> bool {
        let mut state = self.shared.state.lock().unwrap();
        let desired = &mut state.desired;
        let Some(current) = desired
            .eq
            .as_ref()
            .filter(|eq| eq.session == session && eq.plan.sample_rate() == plan.sample_rate())
        else {
            return false;
        };
        let audition = current.audition.clone();
        let received = current.received.clone();
        desired.eq_revision += 1;
        desired.eq = Some(EqControl {
            session,
            revision: desired.eq_revision,
            plan,
            audition,
            requested: Instant::now(),
            received,
        });
        self.shared.wake.notify_one();
        true
    }
    pub fn set_eq_audition(&self, session: EqSessionId, audition: Option<CompiledEq>) -> bool {
        let mut state = self.shared.state.lock().unwrap();
        let desired = &mut state.desired;
        let Some(mut control) = desired
            .eq
            .as_ref()
            .filter(|eq| eq.session == session)
            .cloned()
        else {
            return false;
        };
        if audition
            .as_ref()
            .is_some_and(|p| p.sample_rate() != control.plan.sample_rate())
            || (audition.is_some() && !desired.playing)
        {
            return false;
        }
        if control.audition == audition {
            return true;
        }
        desired.eq_revision += 1;
        control.revision = desired.eq_revision;
        if control.audition.is_some() != audition.is_some() {
            self.shared.eq_monitor.reset();
        }
        control.audition = audition;
        control.requested = Instant::now();
        desired.eq = Some(control);
        self.shared.wake.notify_one();
        true
    }
    pub fn eq_audition_active(&self) -> bool {
        self.shared
            .state
            .lock()
            .unwrap()
            .desired
            .eq
            .as_ref()
            .is_some_and(|eq| eq.audition.is_some())
    }
    pub fn seek(&mut self, seconds: f64) {
        let changed = {
            let mut state = self.shared.state.lock().unwrap();
            let revision = state.desired.seek_revision;
            state.desired.seek(seconds);
            revision != state.desired.seek_revision
        };
        if changed {
            self.shared.monitor.reset();
            self.shared.eq_monitor.reset();
        }
        self.shared.wake.notify_one();
    }
    pub fn set_playing(&mut self, playing: bool) {
        {
            let mut state = self.shared.state.lock().unwrap();
            if state.desired.playing != playing {
                self.shared.monitor.reset();
                self.shared.eq_monitor.reset();
            }
            state.desired.set_playing(playing);
        }
        self.shared.wake.notify_one();
    }
    pub fn desired(&self) -> Desired {
        self.shared.state.lock().unwrap().desired.clone()
    }
    pub fn diagnostics(&self) -> Diagnostics {
        let state = self.shared.state.lock().unwrap();
        let mut snapshot = state.diagnostics.clone();
        snapshot.last_error = state.snapshot.error.clone();
        drop(state);
        snapshot.capture_drops = self.shared.monitor.capture_drops();
        snapshot.eq_capture_drops = self.shared.eq_monitor.capture_drops();
        let (count, last, max) = live::control_metrics();
        snapshot.eq_controls = count;
        snapshot.eq_last_us = (count > 0).then_some(last);
        snapshot.eq_max_us = (count > 0).then_some(max);
        snapshot
    }
    pub fn snapshot(&self) -> Snapshot {
        self.shared.state.lock().unwrap().snapshot.clone()
    }
    pub fn set_spectrum_enabled(&self, enabled: bool) {
        self.shared.monitor.set_spectrum_enabled(enabled);
    }
    pub fn set_spectrum_settings(&self, settings: autolight_audio::eq::spectrum::Settings) {
        self.shared.monitor.set_spectrum_settings(settings);
        self.set_eq_spectrum_settings(settings);
    }
    pub fn set_eq_spectrum_settings(&self, settings: autolight_audio::eq::spectrum::Settings) {
        self.shared.eq_monitor.set_spectrum_settings(settings);
    }
    pub fn set_eq_spectrum_enabled(&self, enabled: bool) {
        self.shared.eq_monitor.set_spectrum_enabled(enabled);
    }
    pub fn eq_reading(&self) -> EqReading {
        let state = self.shared.state.lock().unwrap();
        let active = state.desired.eq.is_some()
            && state.desired.playing
            && state.snapshot.playing
            && state.desired.revision == state.snapshot.revision
            && state.snapshot.error.is_none();
        drop(state);
        if active {
            self.shared.eq_monitor.read()
        } else {
            EqReading::default()
        }
    }
    pub fn output_reading(&self) -> Reading {
        let active = {
            let state = self.shared.state.lock().unwrap();
            state.desired.playing
                && state.snapshot.playing
                && state.desired.revision == state.snapshot.revision
                && state.snapshot.error.is_none()
        };
        if active {
            self.shared.monitor.read()
        } else {
            Reading::default()
        }
    }
}
impl Drop for Playback {
    fn drop(&mut self) {
        self.shared.state.lock().unwrap().shutdown = true;
        self.shared.wake.notify_one();
    }
}

#[cfg(test)]
#[path = "../tests/playback.rs"]
pub(crate) mod tests;
