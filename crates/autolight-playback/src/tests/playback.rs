use super::*;
use autolight_audio::audio_import::load_audio;
use std::sync::atomic::Ordering;
use std::{fs::File, io::BufReader, time::Duration};

#[test]
fn audit_live_eq_never_regresses_revision_under_backpressure() {
    let plan = autolight_audio::eq::settings::EqSettings::default()
        .compile(48000)
        .unwrap();
    let (mut sender, mut receiver) = live::channel(crate::EqSessionId(1), &plan, 2).unwrap();
    sender.offer(1, 9, plan.clone());
    sender.offer(1, 8, plan.clone());
    receiver.process(0.0, 0);
    assert_eq!(receiver.revision(), 9);
    let (mut sender, mut receiver) = live::channel(crate::EqSessionId(1), &plan, 2).unwrap();
    for revision in [1, 2, 9, 8] {
        sender.offer(1, revision, plan.clone());
    }
    receiver.process(0.0, 0);
    sender.flush();
    for _ in 0..128 {
        receiver.process(0.0, 0);
        receiver.process(0.0, 1);
    }
    assert_eq!(receiver.revision(), 9);
}

#[test]
fn audit_pcm_buffer_covers_worker_cadence_at_high_rates_for_mono_and_stereo() {
    for (channels, rate) in [(2, 48000), (1, 192000), (2, 96000), (1, 48000), (2, 192000)] {
        let (mut writer, mut stream) = pcm_buffer(channels, rate);
        let mut samples = std::iter::repeat(0.25);
        let samples_per_tick = rate as usize * usize::from(channels) * 8 / 1000;
        for _ in 0..10 {
            writer.fill(&mut samples);
            for _ in 0..samples_per_tick {
                assert_eq!(stream.next(), Some(0.25));
            }
        }
        assert_eq!(
            stream.clock.samples.load(Ordering::Relaxed),
            (samples_per_tick * 10) as u64
        );
    }
}

#[test]
fn audit_buffered_callback_drop_does_not_free_frame_storage() {
    let (writer, stream) = pcm_buffer(2, 48000);
    let _clock = stream.clock.clone();
    let _gain = stream.gain_target.clone();
    assert_eq!(crate::allocation_counter::measure(|| drop(stream)), 0);
    drop(writer);
}

#[test]
fn audit_initial_eq_rejects_source_rate_mismatch() {
    let fixture = Fixture::new();
    let source = fixture.source();
    let mut prepared = PreparedAudio::new(WavStream::open(&source, 0.0).unwrap());
    let control = |rate| EqControl {
        session: EqSessionId(1),
        revision: 1,
        plan: autolight_audio::eq::settings::EqSettings::default()
            .compile(rate)
            .unwrap(),
        audition: None,
        requested: Instant::now(),
        received: Arc::default(),
    };
    assert!(
        prepared
            .set_eq(Some(control(2000)), &EqMonitor::default())
            .is_err()
    );
    assert!(prepared.stream.eq.is_none());
    assert!(
        prepared
            .set_eq(Some(control(8000)), &EqMonitor::default())
            .is_ok()
    );
}

#[test]
fn live_output_requires_current_acknowledged_playback_and_clears_on_controls() {
    let fixture = Fixture::new();
    let mut playback = Playback::offline(fixture.source());
    let mut output = playback
        .shared
        .monitor
        .tap(rodio::buffer::SamplesBuffer::new(
            rodio::nz!(2),
            rodio::nz!(48000),
            vec![0.5; 16384],
        ));
    let render = |output: &mut crate::audio_monitor::Tap<rodio::buffer::SamplesBuffer>| {
        for _ in 0..512 {
            output.next().unwrap();
        }
    };
    let acknowledge = |playback: &Playback, playing: bool| {
        let desired = playback.desired();
        playback.shared.state.lock().unwrap().publish(Snapshot {
            revision: desired.revision,
            source_revision: desired.source_revision,
            seek_revision: desired.seek_revision,
            playing,
            ..Default::default()
        });
    };
    playback.set_playing(true);
    render(&mut output);
    assert!(!playback.output_reading().active);
    acknowledge(&playback, true);
    assert_eq!(playback.output_reading().peak, 0.5);
    playback.seek(0.5);
    assert!(!playback.output_reading().active);
    acknowledge(&playback, true);
    assert!(!playback.output_reading().active);
    render(&mut output);
    assert_eq!(playback.output_reading().peak, 0.5);
    playback.set_playing(false);
    assert!(!playback.output_reading().active);
    playback.set_playing(true);
    acknowledge(&playback, true);
    render(&mut output);
    assert!(playback.output_reading().active);
    // EOF is acknowledged by the worker as not playing.
    acknowledge(&playback, false);
    assert!(!playback.output_reading().active);
    playback.load(fixture.source());
    assert!(!playback.output_reading().active);
}

#[test]
fn eq_control_latency_counts_edits_once_across_seeks_and_capture_changes() {
    struct Capture;
    impl Drop for Capture {
        fn drop(&mut self) {
            live::set_diagnostics(false);
        }
    }
    let _capture = Capture;
    live::set_diagnostics(true);
    let fixture = Fixture::new();
    let source = fixture.source();
    let mut playback = Playback::offline(source.clone());
    let plan = autolight_audio::eq::settings::EqSettings::default()
        .compile(8000)
        .unwrap();
    let session = playback.replace_source_with_eq_at(source.clone(), plan.clone(), 0.0, true);
    let receive = |playback: &Playback| {
        let desired = playback.desired();
        let mut audio = PreparedAudio::new(WavStream::open(&source, desired.seconds).unwrap());
        audio.set_eq(desired.eq, &EqMonitor::default()).unwrap();
        assert_eq!(
            crate::allocation_counter::measure(|| {
                assert!(audio.stream.next().is_some());
            }),
            0
        );
    };
    // Old synthetic request ages dominate unrelated normal tests' fresh controls,
    // so the global maximum can test receipt without depending on global counts.
    let age_request = |playback: &Playback, hours: u64| {
        playback
            .shared
            .state
            .lock()
            .unwrap()
            .desired
            .eq
            .as_mut()
            .unwrap()
            .requested = Instant::now() - Duration::from_secs(hours * 3600);
    };
    age_request(&playback, 1);
    receive(&playback);
    let first = live::control_metrics().2;
    assert!(first >= 3_600_000_000);
    playback.seek(0.25);
    receive(&playback);
    assert_eq!(
        live::control_metrics().2,
        first,
        "seek remeasured an applied edit"
    );

    assert!(playback.update_eq(session, plan.clone()));
    age_request(&playback, 2);
    playback.seek(0.5); // The new edit has not reached any receiver yet.
    receive(&playback);
    let pending = live::control_metrics().2;
    assert!(
        pending >= 7_200_000_000,
        "seek lost the pending request's age"
    );
    playback.seek(0.6);
    receive(&playback);
    assert_eq!(live::control_metrics().2, pending);

    live::set_diagnostics(false);
    assert!(playback.update_eq(session, plan));
    age_request(&playback, 3);
    receive(&playback);
    live::set_diagnostics(true);
    playback.seek(0.75);
    receive(&playback);
    assert_eq!(
        live::control_metrics().2,
        pending,
        "capture remeasured an old edit"
    );
}

struct Fixture(tempfile::NamedTempFile);
impl Fixture {
    fn new() -> Self {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut writer = hound::WavWriter::create(
            file.path(),
            hound::WavSpec {
                channels: 2,
                sample_rate: 8000,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .unwrap();
        for frame in 0..8000 {
            writer.write_sample(frame as f32 / 8000.0).unwrap();
            writer.write_sample(-(frame as f32 / 8000.0)).unwrap();
        }
        writer.finalize().unwrap();
        Self(file)
    }
    fn source(&self) -> Arc<WaveformSource> {
        Arc::new(
            load_audio(
                self.0.path(),
                &autolight_audio::job_progress::JobProgress::default(),
            )
            .unwrap(),
        )
    }
}
struct OfflineWorker {
    shared: Arc<Shared>,
    handle: Option<std::thread::JoinHandle<()>>,
}
impl OfflineWorker {
    fn start(
        shared: Arc<Shared>,
        opener: impl FnMut(&Arc<Shared>) -> Result<Output, String> + Send + 'static,
    ) -> Self {
        let worker_shared = shared.clone();
        Self {
            shared,
            handle: Some(std::thread::spawn(move || {
                run_with_output(worker_shared, opener);
            })),
        }
    }
    fn wait_for_snapshot(&self, ready: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let start = Instant::now();
        loop {
            let snapshot = self.shared.state.lock().unwrap().snapshot.clone();
            if ready(&snapshot) {
                return snapshot;
            }
            assert!(start.elapsed() < Duration::from_secs(2), "{snapshot:?}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
impl Drop for OfflineWorker {
    fn drop(&mut self) {
        self.shared.state.lock().unwrap().shutdown = true;
        self.shared.wake.notify_one();
        self.handle.take().unwrap().join().unwrap();
    }
}

#[test]
fn failed_output_setup_waits_for_play_before_retrying() {
    let fixture = Fixture::new();
    let mut playback = Playback::offline(fixture.source());
    let (attempted, attempts) = std::sync::mpsc::channel();
    let worker = OfflineWorker::start(playback.shared.clone(), move |_| {
        attempted.send(()).unwrap();
        Err("unavailable output".into())
    });
    attempts.recv_timeout(Duration::from_secs(2)).unwrap();
    let snapshot = worker.wait_for_snapshot(|s| s.error.is_some());
    assert!(!snapshot.playing);
    assert_eq!(snapshot.seconds, 0.0);
    assert_eq!(snapshot.error.as_deref(), Some("unavailable output"));
    assert!(matches!(
        attempts.recv_timeout(Duration::from_millis(40)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    playback.set_playing(true);
    attempts.recv_timeout(Duration::from_secs(2)).unwrap();
    worker.wait_for_snapshot(|s| s.revision == playback.desired().revision);
    assert!(matches!(
        attempts.recv_timeout(Duration::from_millis(40)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
}

#[test]
fn mixer_replacements_keep_pcm_storage_and_controls_off_the_callback() {
    let fixture = Fixture::new();
    let source = fixture.source();
    let (mixer, mut callback) = rodio::mixer::mixer(rodio::nz!(2), rodio::nz!(1000));
    mixer.add(rodio::source::Zero::new(rodio::nz!(2), rodio::nz!(1000)));
    let monitor = EqMonitor::default();
    let mut prepared = PreparedAudio::new(WavStream::open(&source, 0.0).unwrap());
    prepared
        .set_eq(
            Some(EqControl {
                session: EqSessionId(1),
                revision: 1,
                plan: autolight_audio::eq::settings::EqSettings::default()
                    .compile(8000)
                    .unwrap(),
                audition: None,
                requested: Instant::now(),
                received: Arc::default(),
            }),
            &monitor,
        )
        .unwrap();
    let eof = Arc::downgrade(&prepared.stream.eof);
    let clock = Arc::downgrade(&prepared.stream.clock);
    let gain = Arc::downgrade(&prepared.stream.gain_target);
    let mut retired = Vec::new();
    let mut session = None;
    Session::install(
        &mut session,
        prepared,
        &mixer,
        &Desired {
            playing: true,
            ..Default::default()
        },
        &mut retired,
    );
    for _ in 0..20 {
        callback.next();
    }
    // Several seeks can arrive before the callback consumes the stop controls.
    for seconds in [0.2, 0.3, 0.4] {
        Session::install(
            &mut session,
            PreparedAudio::new(WavStream::open(&source, seconds).unwrap()),
            &mixer,
            &Desired {
                playing: true,
                ..Default::default()
            },
            &mut retired,
        );
    }
    assert_eq!(retired.len(), 3);
    assert!(retired[0].eq.is_some());
    let frees = crate::allocation_counter::measure_deallocations(65_536, || {
        for _ in 0..256 {
            callback.next();
        }
    });
    assert_eq!(frees, 0, "PCM storage was freed during callback retirement");
    for owner in [
        eof.strong_count(),
        clock.strong_count(),
        gain.strong_count(),
    ] {
        assert_eq!(owner, 1, "the worker must retain retired callback controls");
    }
    let frees = crate::allocation_counter::measure_deallocations(65_536, || {
        retired.retain_mut(|audio| !audio.abandoned());
    });
    assert_eq!(frees, 3, "the worker must reclaim all abandoned PCM rings");
    assert!(retired.is_empty());
    for owner in [
        eof.strong_count(),
        clock.strong_count(),
        gain.strong_count(),
    ] {
        assert_eq!(owner, 0, "retired callback controls must be reclaimed");
    }
}

#[test]
fn worker_generic_error_keeps_pcm_storage_off_the_callback() {
    assert_worker_error_keeps_pcm_storage_off_the_callback(false);
}

#[test]
fn worker_device_error_keeps_pcm_storage_off_the_callback() {
    assert_worker_error_keeps_pcm_storage_off_the_callback(true);
}

fn assert_worker_error_keeps_pcm_storage_off_the_callback(device_error: bool) {
    let fixture = Fixture::new();
    let source = fixture.source();
    let mut playback = Playback::offline(source.clone());
    playback.set_playing(true);
    let (mixer, mut callback) = rodio::mixer::mixer(rodio::nz!(2), rodio::nz!(1000));
    mixer.add(rodio::source::Zero::new(rodio::nz!(2), rodio::nz!(1000)));
    let (attempted, attempts) = std::sync::mpsc::channel();
    let worker = OfflineWorker::start(playback.shared.clone(), move |_| {
        attempted.send(()).unwrap();
        Ok(Output {
            _device: None,
            mixer: mixer.clone(),
        })
    });
    attempts.recv_timeout(Duration::from_secs(2)).unwrap();
    worker.wait_for_snapshot(|s| s.playing);
    for _ in 0..20 {
        callback.next();
    }
    if device_error {
        playback.shared.state.lock().unwrap().device_error = Some("disconnected".into());
        playback.shared.wake.notify_one();
    } else {
        let wrong_rate = autolight_audio::eq::settings::EqSettings::default()
            .compile(2000)
            .unwrap();
        playback.replace_source_with_eq_at(source, wrong_rate, 0.2, true);
    }
    let error = worker.wait_for_snapshot(|s| s.error.is_some()).error;
    // A maintenance wake must not prepare the failed source again either.
    std::fs::remove_file(fixture.0.path()).unwrap();
    assert!(matches!(
        attempts.recv_timeout(Duration::from_millis(40)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    assert_eq!(playback.snapshot().error, error);
    let frees = crate::allocation_counter::measure_deallocations(65_536, || {
        for _ in 0..256 {
            callback.next();
        }
    });
    assert_eq!(
        frees, 0,
        "callback PCM free after device_error={device_error}"
    );
}

#[test]
fn seek_starts_on_the_requested_stereo_frame() {
    let fixture = Fixture::new();
    let source = fixture.source();
    let mut stream = WavStream::open(&source, 0.7319).unwrap();
    assert_eq!(stream.start_frame, 5855);
    assert_eq!(stream.next(), Some(0.731875));
    assert_eq!(stream.next(), Some(-0.731875));
    assert_eq!(stream.count(), 4288);
}

#[test]
fn integer_playback_uses_the_same_full_scale_as_import() {
    for (bits, values) in [
        (8, [-64, 64]),
        (16, [-16384, 16384]),
        (24, [-4194304, 4194304]),
        (32, [-1073741824, 1073741824]),
    ] {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut writer = hound::WavWriter::create(
            file.path(),
            hound::WavSpec {
                channels: 2,
                sample_rate: 48000,
                bits_per_sample: bits,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for value in values {
            writer.write_sample(value).unwrap();
        }
        writer.finalize().unwrap();
        let source = load_audio(
            file.path(),
            &autolight_audio::job_progress::JobProgress::default(),
        )
        .unwrap();
        let stream = WavStream::open(&source, 0.0).unwrap();
        assert_eq!(stream.collect::<Vec<_>>(), [-0.5, 0.5]);
        assert_eq!(
            source.levels[0].peaks,
            [autolight_audio::waveform::Peak {
                min: -0.5,
                max: 0.5
            }]
        );
    }
}

#[test]
fn requests_coalesce_and_stale_eof_cannot_pause_a_newer_play() {
    let fixture = Fixture::new();
    let mut playback = Desired::default();
    playback.load(fixture.source());
    playback.set_playing(true);
    let old = playback.clone();
    for target in 0..1000 {
        playback.seek(target as f64 / 1000.0);
    }
    let latest = playback.clone();
    assert_eq!(latest.seconds, 0.999);
    assert!(latest.playing);
    assert!(latest.seek_revision > old.seek_revision);
    let mut state = State {
        desired: latest,
        ..Default::default()
    };
    state.publish(Snapshot {
        revision: old.revision,
        playing: false,
        ..Default::default()
    });
    assert!(state.desired.playing);
    assert_eq!(state.snapshot.revision, 0);
}

#[test]
fn invalid_seeks_are_inert_and_valid_seeks_clamp_without_playing() {
    let fixture = Fixture::new();
    let mut playback = Desired::default();
    playback.load(fixture.source());
    playback.seek(5.0);
    assert_eq!(playback.clone().seconds, 1.0);
    playback.seek(-2.0);
    assert_eq!(playback.clone().seconds, 0.0);
    let revision = playback.clone().revision;
    for target in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        playback.seek(target);
    }
    assert_eq!(playback.clone().revision, revision);
    assert!(!playback.clone().playing);
}

#[test]
fn rendered_clock_stays_paused_and_eof_can_seek_backward() {
    let fixture = Fixture::new();
    let source = fixture.source();
    let (mixer, mut output) = rodio::mixer::mixer(rodio::nz!(2), rodio::nz!(1000));
    let mut retired = Vec::new();
    let mut session = None;
    Session::install(
        &mut session,
        PreparedAudio::new(WavStream::open(&source, 0.5).unwrap()),
        &mixer,
        &Desired::default(),
        &mut retired,
    );
    for _ in 0..200 {
        output.next();
    }
    assert_eq!(session.as_ref().unwrap().position(), (0.5, false));
    session.as_ref().unwrap().player.play();
    for _ in 0..200 {
        output.next();
    }
    assert!((session.as_ref().unwrap().position().0 - 0.6).abs() < 0.006);
    session.as_ref().unwrap().player.pause();
    for _ in 0..400 {
        output.next();
    }
    let paused = session.as_ref().unwrap().position();
    for _ in 0..400 {
        output.next();
    }
    assert_eq!(session.as_ref().unwrap().position(), paused);
    session.as_ref().unwrap().player.play();
    for _ in 0..2000 {
        output.next();
    }
    assert!(session.as_ref().unwrap().player.empty());
    assert_eq!(session.as_ref().unwrap().position(), (1.0, true));
    Session::install(
        &mut session,
        PreparedAudio::new(WavStream::open(&source, 0.25).unwrap()),
        &mixer,
        &Desired::default(),
        &mut retired,
    );
    for _ in 0..100 {
        output.next();
    }
    assert_eq!(session.as_ref().unwrap().position(), (0.25, false));
}

#[test]
fn truncated_pcm_reports_a_decoder_error_even_after_a_successful_read() {
    let fixture = Fixture::new();
    let source = fixture.source();
    let mut bytes = std::fs::read(source.audio_path()).unwrap();
    bytes.truncate(bytes.len() - 4);
    let mut stream = WavStream::from_reader(&source, std::io::Cursor::new(bytes), 0.0).unwrap();
    assert!(stream.next().is_some());
    assert!(stream.error.is_none());
    stream.by_ref().for_each(drop);
    assert!(stream.error.take().unwrap().contains("truncated"));
    assert!(WavStream::open(&source, 0.0).unwrap().error.is_none());
}

#[test]
fn frame_times_round_trip_without_rounding_fractional_seeks_up() {
    use autolight_audio::test_support::AudioFixture;
    for (rate, frames) in [(8000, 8001), (44100, 44109), (48000, 48005)] {
        let fixture = AudioFixture::new(rate, 2, frames, |_, _| 0.25);
        let open = |t| WavStream::open(&fixture.source, t).unwrap();
        let end = fixture.source.duration_seconds();
        for t in [end, end + 1.0] {
            let mut stream = open(t);
            assert_eq!(stream.start_frame as u64, fixture.source.frames);
            assert_eq!(stream.next(), None);
        }
        let rate = f64::from(rate);
        assert_eq!(open(8001.0 / rate).start_frame, 8001);
        assert_eq!(open(8000.9 / rate).start_frame, 8000);
        assert_eq!(open(0.0).start_frame, 0);
    }
}

#[test]
fn seek_then_drain_publishes_exact_eof_and_allows_restart() {
    use autolight_audio::test_support::AudioFixture;

    // At this split the two separately rounded times undershoot the duration.
    let fixture = AudioFixture::new(48_000, 2, 102, |_, _| 0.25);
    let mut playback = Playback::offline(fixture.source.clone());
    playback.seek(10.0 / 48_000.0);
    playback.set_playing(true);
    let (mixer, mut callback) = rodio::mixer::mixer(rodio::nz!(2), rodio::nz!(48000));
    let worker = OfflineWorker::start(playback.shared.clone(), move |_| {
        Ok(Output {
            _device: None,
            mixer: mixer.clone(),
        })
    });
    worker.wait_for_snapshot(|s| s.playing);
    for _ in 0..4096 {
        callback.next();
    }
    let ended = worker.wait_for_snapshot(|s| s.seconds > 101.75 / 48_000.0);
    assert_eq!(ended.seconds, 0.002125);
    assert!(!ended.playing && ended.error.is_none());
    assert!(!playback.desired().playing);

    playback.seek(0.0);
    playback.set_playing(true);
    let revision = playback.desired().revision;
    let restarted = worker.wait_for_snapshot(|s| s.revision == revision);
    assert_eq!(restarted.seconds, 0.0);
    assert!(restarted.playing);
}

#[test]
fn callback_remains_nonblocking_while_worker_reader_is_delayed() {
    let fixture = Fixture::new();
    let (writer, mut callback) = pcm_buffer(2, 1000);
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    struct DelayedReader {
        inner: File,
        entered: std::sync::mpsc::Sender<()>,
        release: std::sync::mpsc::Receiver<()>,
        delay: Arc<std::sync::atomic::AtomicBool>,
    }
    impl std::io::Read for DelayedReader {
        fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
            if self.delay.swap(false, std::sync::atomic::Ordering::Relaxed) {
                self.entered.send(()).unwrap();
                self.release.recv().unwrap();
            }
            std::io::Read::read(&mut self.inner, bytes)
        }
    }
    impl std::io::Seek for DelayedReader {
        fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
            std::io::Seek::seek(&mut self.inner, pos)
        }
    }
    let delay = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let reader = DelayedReader {
        inner: File::open(fixture.0.path()).unwrap(),
        entered: entered_tx,
        release: release_rx,
        delay: delay.clone(),
    };
    let mut wav = WavStream::from_reader(&fixture.source(), reader, 0.0).unwrap();
    delay.store(true, std::sync::atomic::Ordering::Relaxed);
    let worker = std::thread::spawn(move || {
        let mut writer = writer;
        writer.fill(&mut wav);
    });
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let (callback_tx, callback_rx) = std::sync::mpsc::channel();
    let audio = std::thread::spawn(move || {
        let sample = callback.next();
        callback_tx
            .send((
                sample,
                callback
                    .clock
                    .samples
                    .load(std::sync::atomic::Ordering::Relaxed),
            ))
            .unwrap();
    });
    let result = callback_rx.recv_timeout(Duration::from_millis(500));
    release_tx.send(()).unwrap();
    worker.join().unwrap();
    audio.join().unwrap();
    assert_eq!(result.unwrap(), (Some(0.0), 0)); // Starvation emits silence without advancing source time.
}

#[test]
fn final_fill_after_a_short_read_still_drains_the_complete_frame() {
    for channels in [1, 2] {
        let (mut writer, mut stream) = pcm_buffer(channels, 48000);
        let frame = [0.75, -0.75];
        let n = usize::from(channels);
        // Keep the producer alive so the callback observes EOF without abandonment.
        let (tx, rx) = std::sync::mpsc::channel();
        stream.on_short_read = Some(Box::new(move || {
            writer.fill(&mut frame[..n].iter().copied());
            tx.send(writer).unwrap();
        }));
        for &sample in &frame[..n] {
            assert_eq!(stream.next(), Some(sample));
        }
        let _writer = rx.recv().unwrap();
        assert_eq!(stream.next(), None);
        assert_eq!(stream.clock.samples.load(Ordering::Relaxed), n as u64);
    }
}

#[test]
fn buffered_pcm_keeps_order_with_bounded_production_and_exact_eof() {
    let (mut producer, mut callback) = pcm_buffer(1, 1000);
    let decoded = std::cell::Cell::new(0);
    let mut samples = (0..100000).map(|i| {
        decoded.set(decoded.get() + 1);
        i as f32
    });
    producer.fill(&mut samples);
    assert!(decoded.get() <= 17 * 1024);
    for expected in 0..100000 {
        producer.fill(&mut samples);
        assert_eq!(callback.next(), Some(expected as f32));
    }
    producer.fill(&mut samples);
    assert_eq!(callback.next(), None);
    assert_eq!(callback.next(), None);
    assert_eq!(
        callback
            .clock
            .samples
            .load(std::sync::atomic::Ordering::Relaxed),
        100000
    );
}

#[test]
fn slow_preparation_cannot_install_superseded_seeks_or_sources() {
    let first = Fixture::new();
    let replacement = Fixture::new();
    for replace in [false, true] {
        let shared = Arc::new(Shared::default());
        shared.state.lock().unwrap().desired.load(first.source());
        let old = shared.state.lock().unwrap().desired.clone();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let worker_shared = shared.clone();
        let worker = std::thread::spawn(move || {
            prepare_latest(&worker_shared, &old, || {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                Ok(PreparedAudio::new(WavStream::open(
                    old.source.as_ref().unwrap(),
                    old.seconds,
                )?))
            })
        });
        entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        {
            let mut state = shared.state.lock().unwrap();
            for i in 0..1000 {
                state.desired.seek(i as f64 / 1000.0);
            }
            if replace {
                state.desired.load(replacement.source());
            }
            state.desired.set_playing(true);
        }
        release_tx.send(()).unwrap();
        assert!(worker.join().unwrap().unwrap().is_none());
        let state = shared.state.lock().unwrap();
        assert!(state.desired.playing);
        assert_eq!(state.desired.seconds, if replace { 0.0 } else { 0.999 });
        assert_eq!(state.snapshot.revision, 0);
    }
}

#[test]
fn output_error_keeps_the_confirmed_position_for_retry() {
    let fixture = Fixture::new();
    let mut state = State::default();
    state.desired.load(fixture.source());
    state.desired.set_playing(true);
    state.publish(Snapshot {
        revision: state.desired.revision,
        source_revision: state.desired.source_revision,
        seek_revision: state.desired.seek_revision,
        seconds: 0.731,
        error: Some("device stopped".into()),
        ..Default::default()
    });
    assert!(!state.desired.playing);
    assert_eq!(state.desired.seconds, 0.731);
}

#[test]
fn missing_or_changed_source_returns_an_error() {
    let fixture = Fixture::new();
    let source = fixture.source();
    std::fs::write(source.audio_path(), b"invalid WAV").unwrap();
    assert!(WavStream::open(&source, 0.0).is_err());
}

#[test]
fn compressed_playback_and_seek_match_the_waveform_pcm_and_keep_it_alive() {
    for name in autolight_audio::test_support::FORMATS {
        let path = autolight_audio::test_support::fixture(name);
        let source = autolight_audio::audio_import::load_audio(
            &path,
            &autolight_audio::job_progress::JobProgress::default(),
        )
        .unwrap();
        let cache_path = source.audio_path().to_path_buf();
        let expected = hound::WavReader::new(BufReader::new(source.open_audio().unwrap()))
            .unwrap()
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let stream = WavStream::open(&source, 0.0).unwrap();
        assert_eq!(stream.collect::<Vec<_>>(), expected, "{name}");
        let stream = WavStream::open(&source, 0.537).unwrap();
        let frame = (0.537 * f64::from(source.sample_rate)).floor() as usize;
        assert_eq!(stream.start_frame as usize, frame);
        let from = frame * usize::from(source.channels);
        drop(source);
        assert!(cache_path.exists());
        assert_eq!(stream.collect::<Vec<_>>(), expected[from..], "{name}");
        assert!(!cache_path.exists());
    }
}

#[test]
fn replacement_preserves_transport_and_latest_seek_or_switch_wins() {
    let fixture = Fixture::new();
    let mut playback = Playback::offline(fixture.source());
    for playing in [false, true] {
        playback.replace_source_at(fixture.source(), 0.731, playing);
        assert_eq!(playback.desired().seconds, 0.731);
        assert_eq!(playback.desired().playing, playing);
        let old = playback.desired();
        playback.seek(0.25);
        assert!(
            prepare_latest(&playback.shared, &old, || Ok(()))
                .unwrap()
                .is_none()
        );
        let before = playback.desired();
        playback.replace_source_at(fixture.source(), 0.3, playing);
        assert!(
            prepare_latest(&playback.shared, &before, || Ok(()))
                .unwrap()
                .is_none()
        );
        assert_eq!(playback.desired().seconds, 0.3);
    }
}
#[test]
fn source_switch_gain_ramp_is_five_milliseconds_and_channel_coherent() {
    let (mut writer, mut stream) = pcm_buffer(2, 1000);
    writer.fill(&mut std::iter::repeat_n(1.0, 40));
    stream.gain = 0.0;
    let fade: Vec<_> = stream.by_ref().take(10).collect();
    assert_eq!(fade[0], fade[1]);
    assert!((fade[0] - 0.2).abs() < 1e-6);
    assert!((fade[8] - 1.0).abs() < 1e-6);
    stream.gain_target.store(false, Ordering::Relaxed);
    let fade: Vec<_> = stream.take(10).collect();
    assert!((fade[0] - 0.8).abs() < 1e-6);
    assert!(fade[8].abs() < 1e-6);
    assert_eq!(fade[8], fade[9]);
}

#[test]
fn eq_live_updates_preserve_transport_and_monitor() {
    let fixture = Fixture::new();
    let source = fixture.source();
    let mut playback = Playback::offline(source.clone());
    let plan = autolight_audio::eq::settings::EqSettings::default()
        .compile(8000)
        .unwrap();
    let id = playback.replace_source_with_eq_at(source, plan.clone(), 0.731, true);
    let before = playback.desired();
    playback.shared.state.lock().unwrap().publish(Snapshot {
        revision: before.revision,
        source_revision: before.source_revision,
        seek_revision: before.seek_revision,
        seconds: 0.731,
        playing: true,
        ..Default::default()
    });
    let mut tap = playback
        .shared
        .monitor
        .tap(rodio::buffer::SamplesBuffer::new(
            rodio::nz!(2),
            rodio::nz!(1000),
            vec![0.5; 8192],
        ));
    for _ in 0..512 {
        tap.next();
    }
    assert!(playback.output_reading().active);
    for _ in 0..100 {
        assert!(playback.update_eq(id, plan.clone()));
    }
    let after = playback.desired();
    assert_eq!(
        (
            after.revision,
            after.source_revision,
            after.seek_revision,
            after.seconds,
            after.playing
        ),
        (
            before.revision,
            before.source_revision,
            before.seek_revision,
            before.seconds,
            before.playing
        )
    );
    assert!(playback.output_reading().active);
    assert_eq!(playback.snapshot().seconds, 0.731);
    playback.seek(0.25);
    assert!(playback.update_eq(id, plan.clone()));
    playback.replace_source_at(fixture.source(), 0.3, true);
    assert!(!playback.update_eq(id, plan.clone()));
}

#[test]
fn eq_live_session_seek_and_target_storm() {
    use crate::live;
    use autolight_audio::eq::settings::BandKind;
    use autolight_audio::eq::settings::EqSettings;
    let initial = EqSettings::default().compile(48000).unwrap();
    let (mut sender, mut receiver) = live::channel(crate::EqSessionId(7), &initial, 2).unwrap();
    let mut settings = EqSettings::default();
    settings.bands.clear();
    settings.add_band(BandKind::Bell, 1000.0, 48000).unwrap();
    for i in 0..1000 {
        settings.bands[0].gain_millidb = i;
        sender.offer(7, (i + 1) as u64, settings.compile(48000).unwrap());
    }
    assert!(sender.queued() <= 2);
    assert!(sender.pending());
    receiver.process(0.1, 0);
    receiver.process(-0.1, 1);
    sender.flush();
    for _ in 0..128 {
        receiver.process(0.1, 0);
        receiver.process(-0.1, 1);
    }
    assert_eq!(receiver.revision(), 1000);
    sender.offer(6, 1001, initial);
    sender.flush();
    for _ in 0..128 {
        receiver.process(0.1, 0);
        receiver.process(-0.1, 1);
    }
    assert_eq!(receiver.revision(), 1000);
    let allocations = crate::allocation_counter::measure(|| {
        for _ in 0..8192 {
            receiver.process(0.01, 0);
            receiver.process(-0.01, 1);
        }
    });
    assert_eq!(allocations, 0);
}

#[test]
fn eq_live_callback_retires_owned_state_without_freeing_it() {
    let plan = autolight_audio::eq::settings::EqSettings::default()
        .compile(48000)
        .unwrap();
    let (sender, receiver) = crate::live::channel(crate::EqSessionId(7), &plan, 2).unwrap();
    let allocations = crate::allocation_counter::measure(|| drop(receiver));
    assert_eq!(allocations, 0);
    drop(sender);
}

#[test]
fn eq_live_installation_contains_source_and_plan_before_wakeup() {
    let fixture = Fixture::new();
    let mut desired = Desired::default();
    let plan = autolight_audio::eq::settings::EqSettings::default()
        .compile(8000)
        .unwrap();
    let session = desired.replace_source_with_eq_at(fixture.source(), plan.clone(), 0.731, true);
    assert_eq!(desired.eq.as_ref().unwrap().session, session);
    assert_eq!(desired.eq.as_ref().unwrap().plan, plan);
    assert_eq!(desired.eq.as_ref().unwrap().revision, desired.eq_revision);
    desired.seek(0.25);
    assert_eq!(desired.eq.as_ref().unwrap().plan, plan);
    assert!(desired.playing);
}

#[test]
fn live_spectrum_band_edits_release_faster_than_input_without_callback_allocations() {
    use autolight_audio::eq::settings::BandKind;
    use autolight_audio::eq::{settings::EqSettings, spectrum::Settings};
    let monitor = EqMonitor::default();
    monitor.set_spectrum_enabled(true);
    monitor.set_spectrum_settings(Settings {
        release_ms: 2000,
        ..Settings::default()
    });
    let mut eq = EqSettings {
        bands: vec![],
        next_band_id: 1,
    };
    eq.add_band(BandKind::Bell, 937.5, 48000).unwrap();
    let plan = eq.compile(48000).unwrap();
    let (mut sender, receiver) = live::channel(crate::EqSessionId(1), &plan, 2).unwrap();
    let (mut writer, mut stream) = pcm_buffer(2, 48000);
    stream.eq = Some(receiver);
    stream.capture = Some(monitor.capture(2, 48000));
    let mut signal = (0..48000).flat_map(|i| {
        let x = (std::f32::consts::TAU * 937.5 * i as f32 / 48000.0).sin() * 0.25;
        [x, -x]
    });
    for _ in 0..8 {
        writer.fill(&mut signal);
        for _ in 0..2048 {
            stream.next();
        }
        monitor.read();
    }
    eq.bands[0].gain_millidb = -24000;
    sender.offer(1, 1, eq.compile(48000).unwrap());
    let mut reading = EqReading::default();
    for _ in 0..12 {
        writer.fill(&mut signal);
        let allocations = crate::allocation_counter::measure(|| {
            for _ in 0..2048 {
                stream.next();
            }
        });
        assert_eq!(allocations, 0);
        // Monitor ballistics use elapsed wall time; keep polling near display cadence.
        std::thread::sleep(Duration::from_millis(17));
        reading = monitor.read();
    }
    let peak = |s: Option<Arc<autolight_audio::eq::spectrum::SpectrumReading>>| {
        s.unwrap().bins_dbfs.iter().copied().fold(-140.0, f32::max)
    };
    let (pre, post) = (peak(reading.pre_spectrum), peak(reading.spectrum));
    assert!((pre + 12.04).abs() < 0.3);
    assert!(pre - post > 18.0, "Edit response: pre={pre}, post={post}");
}

#[test]
fn live_eq_capture_pairs_actual_input_output_without_callback_allocations() {
    let monitor = EqMonitor::default();
    monitor.set_spectrum_enabled(true);
    let mut settings = autolight_audio::eq::settings::EqSettings::default();
    settings.bands.clear();
    let id = settings
        .add_band(
            autolight_audio::eq::settings::BandKind::LowShelf,
            1000.0,
            48000,
        )
        .unwrap();
    settings
        .bands
        .iter_mut()
        .find(|b| b.id == id)
        .unwrap()
        .gain_millidb = -12000;
    let plan = settings.compile(48000).unwrap();
    let (_sender, receiver) = live::channel(crate::EqSessionId(1), &plan, 2).unwrap();
    let (mut writer, mut stream) = pcm_buffer(2, 48000);
    stream.eq = Some(receiver);
    stream.capture = Some(monitor.capture(2, 48000));
    let mut signal = (0..16000).flat_map(|i| {
        let x = (std::f32::consts::TAU * 100.0 * i as f32 / 48000.0).sin() * 0.5;
        [x, -x]
    });
    let mut reading = EqReading::default();
    for _ in 0..32 {
        writer.fill(&mut signal);
        let allocations = crate::allocation_counter::measure(|| {
            for _ in 0..1024 {
                stream.next();
            }
        });
        assert_eq!(allocations, 0);
        reading = monitor.read();
    }
    let pre = reading.pre_spectrum.unwrap();
    let post = reading.spectrum.unwrap();
    assert_eq!(pre.generation, post.generation);
    assert_eq!(pre.sample_rate, 48000);
    assert_eq!(pre.frequencies_hz, post.frequencies_hz);
    let i = pre.frequencies_hz.iter().position(|f| *f >= 100.0).unwrap();
    assert!(pre.bins_dbfs[i] - post.bins_dbfs[i] > 10.0);
    monitor.reset();
    assert!(monitor.read().pre_spectrum.is_none());
    assert!(monitor.read().spectrum.is_none());
}

#[test]
fn eq_band_audition_changes_only_heard_signal_and_restores_without_allocations() {
    use autolight_audio::eq::settings::BandKind;
    use autolight_audio::eq::settings::EqSettings;
    let normal = EqSettings {
        bands: vec![],
        next_band_id: 1,
    }
    .compile(48000)
    .unwrap();
    let mut settings = EqSettings {
        bands: vec![],
        next_band_id: 1,
    };
    settings.add_band(BandKind::LowPass, 250.0, 48000).unwrap();
    let audition = settings.bands[0].audition_plan(48000).unwrap();
    let (mut sender, mut receiver) = live::channel(crate::EqSessionId(1), &normal, 2).unwrap();
    sender.offer_control_at(
        1,
        1,
        normal.clone(),
        Some(audition),
        Instant::now(),
        Arc::default(),
    );
    let mut power = 0.0;
    let allocations = crate::allocation_counter::measure(|| {
        for i in 0..12000 {
            let x = (std::f32::consts::TAU * 4000.0 * i as f32 / 48000.0).sin() * 0.1;
            let post = receiver.process(x, 0);
            assert_eq!(post, x);
            let heard = receiver.heard(post, 0);
            let post_r = receiver.process(-x, 1);
            assert_eq!(post_r, -x);
            assert!((receiver.heard(post_r, 1) + heard).abs() < 1e-6);
            if i > 4000 {
                power += heard * heard;
            }
        }
    });
    assert_eq!(allocations, 0);
    assert!(power < 0.001, "audition power={power}");
    sender.offer_control_at(1, 2, normal, None, Instant::now(), Arc::default());
    for i in 0..4000 {
        let x = (std::f32::consts::TAU * 4000.0 * i as f32 / 48000.0).sin() * 0.1;
        let post = receiver.process(x, 0);
        let heard = receiver.heard(post, 0);
        if i > 3000 {
            assert!((heard - x).abs() < 1e-6);
        }
        receiver.process(-x, 1);
        receiver.heard(-x, 1);
    }
}

#[test]
fn eq_band_audition_preserves_transport_and_cancels_on_seek_pause_source_change() {
    let fixture = Fixture::new();
    let source = fixture.source();
    let mut playback = Playback::offline(source.clone());
    let plan = autolight_audio::eq::settings::EqSettings::default()
        .compile(8000)
        .unwrap();
    let session = playback.replace_source_with_eq_at(source.clone(), plan.clone(), 0.2, true);
    let before = playback.desired();
    assert!(playback.set_eq_audition(session, Some(plan.clone())));
    assert!(playback.eq_audition_active());
    let after = playback.desired();
    assert_eq!(
        (
            before.revision,
            before.source_revision,
            before.seek_revision,
            before.seconds,
            before.playing
        ),
        (
            after.revision,
            after.source_revision,
            after.seek_revision,
            after.seconds,
            after.playing
        )
    );
    assert_eq!(after.eq.unwrap().plan, plan);
    playback.seek(0.3);
    assert!(!playback.eq_audition_active());
    assert!(playback.set_eq_audition(session, Some(plan.clone())));
    playback.set_playing(false);
    assert!(!playback.eq_audition_active());
    assert!(!playback.set_eq_audition(session, Some(plan.clone())));
    playback.set_playing(true);
    assert!(playback.set_eq_audition(session, Some(plan.clone())));
    playback.replace_source_at(source, 0.0, true);
    assert!(!playback.eq_audition_active());
    assert!(!playback.set_eq_audition(session, Some(plan.clone())));
}

#[test]
fn eq_band_audition_pipeline_capture_matches_temporary_listening_filter() {
    use autolight_audio::eq::settings::BandKind;
    use autolight_audio::eq::settings::EqSettings;
    let normal = EqSettings {
        bands: vec![],
        next_band_id: 1,
    }
    .compile(48000)
    .unwrap();
    let mut settings = EqSettings {
        bands: vec![],
        next_band_id: 1,
    };
    settings.add_band(BandKind::LowPass, 250.0, 48000).unwrap();
    let monitor = EqMonitor::default();
    monitor.set_spectrum_enabled(true);
    let (mut sender, receiver) = live::channel(crate::EqSessionId(1), &normal, 2).unwrap();
    sender.offer_control_at(
        1,
        1,
        normal,
        Some(settings.bands[0].audition_plan(48000).unwrap()),
        Instant::now(),
        Arc::default(),
    );
    let (mut writer, mut stream) = pcm_buffer(2, 48000);
    stream.eq = Some(receiver);
    stream.capture = Some(monitor.capture(2, 48000));
    let mut signal = (0..16384).flat_map(|i| {
        let x = (std::f32::consts::TAU * 4000.0 * i as f32 / 48000.0).sin() * 0.5;
        [x, -x]
    });
    let mut power = 0.0;
    for block in 0..32 {
        if block == 8 {
            monitor.reset();
        }
        writer.fill(&mut signal);
        let mut block_power = 0.0;
        for _ in 0..1024 {
            let x = stream.next().unwrap();
            block_power += x * x;
        }
        let reading = monitor.read();
        if block > 8 {
            assert!(reading.active);
            assert!((block_power / 1024.0_f32).sqrt() < 0.001);
            power += block_power;
        }
    }
    assert!(power < 0.005);
    let reading = monitor.read();
    let input_peak = reading
        .pre_spectrum
        .unwrap()
        .bins_dbfs
        .iter()
        .copied()
        .fold(-140.0, f32::max);
    let output_peak = reading
        .spectrum
        .unwrap()
        .bins_dbfs
        .iter()
        .copied()
        .fold(-140.0, f32::max);
    assert!(
        input_peak > -7.0 && output_peak < -60.0,
        "input {input_peak}, heard audition {output_peak}"
    );
}

#[test]
fn installed_session_applies_live_cut_controls_without_replacing_source() {
    use autolight_audio::eq::settings::EqSettings;
    use autolight_audio::test_support::AudioFixture;
    let fixture = AudioFixture::new(48000, 2, 240000, |frame, _| {
        (std::f32::consts::TAU * 100.0 * frame as f32 / 48000.0).sin() * 0.01
    });
    let mut playback = Playback::offline(fixture.source.clone());
    let mut settings = EqSettings::default();
    let session = playback.replace_source_with_eq_at(
        fixture.source.clone(),
        settings.compile(48000).unwrap(),
        0.0,
        true,
    );
    let before = playback.desired();
    let (mixer, mut callback) = rodio::mixer::mixer(rodio::nz!(2), rodio::nz!(48000));
    mixer.add(rodio::source::Zero::new(rodio::nz!(2), rodio::nz!(48000)));
    let worker = OfflineWorker::start(playback.shared.clone(), move |_| {
        Ok(Output {
            _device: None,
            mixer: mixer.clone(),
        })
    });
    worker.wait_for_snapshot(|s| s.playing);
    let mut initial = 0.0;
    for _ in 0..16 {
        for _ in 0..1024 {
            let sample = callback.next().unwrap();
            initial += sample * sample;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    assert!(
        initial > 0.1,
        "Initial EQ must actually be heard: {initial}"
    );
    settings.bands[1].frequency_millihz = 20_000;
    assert!(playback.update_eq(session, settings.compile(48000).unwrap()));
    for tick in 0..16 {
        settings.bands[1].frequency_millihz = 20_000 + tick * 100;
        assert!(playback.update_eq(session, settings.compile(48000).unwrap()));
        for _ in 0..1024 {
            callback.next().unwrap();
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    let (revision, received) = {
        let state = playback.shared.state.lock().unwrap();
        let control = state.desired.eq.as_ref().unwrap();
        (control.revision, control.received.clone())
    };
    // Retargeted banks have phase-dependent transients. Test final attenuation
    // after receipt, rather than treating elapsed sleeps as a settled response.
    const WINDOW_SAMPLES: usize = 8192;
    let window_seconds = WINDOW_SAMPLES as f64 / (48000.0 * 2.0);
    let clock_before = playback.snapshot().seconds;
    let started = Instant::now();
    let mut quiet_windows = 0;
    let mut samples = 0;
    loop {
        let after: f32 = (0..WINDOW_SAMPLES)
            .map(|_| callback.next().unwrap().powi(2))
            .sum();
        samples += WINDOW_SAMPLES;
        let applied = received.load(std::sync::atomic::Ordering::Relaxed) >= revision;
        if applied && after > 0.0 && after < initial * 0.001 {
            quiet_windows += 1;
        } else {
            quiet_windows = 0;
        }
        if quiet_windows == 2 {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "Live controls never reached the requested attenuation: {after} / {initial}; received={applied}"
        );
        std::thread::sleep(Duration::from_secs_f64(window_seconds));
    }
    // Count actual source frames as well: silence from a starved mock callback
    // must not satisfy the attenuation check.
    let expected_seconds = clock_before + samples as f64 / (48000.0 * 2.0);
    let heard = worker.wait_for_snapshot(|s| s.seconds + 1.0 / 48000.0 >= expected_seconds);
    assert!(heard.playing && heard.error.is_none());
    assert_eq!(heard.source_revision, before.source_revision);
}

#[test]
#[ignore = "frozen release playback boundary comparison"]
fn playback_boundary_comparison() {
    use autolight_audio::eq::{settings::EqSettings, spectrum::Settings};
    use autolight_audio::test_support::AudioFixture;
    use sha2::{Digest, Sha256};
    use std::{hint::black_box, time::Instant};

    let fixture = AudioFixture::new(48000, 2, 32768, |frame, channel| {
        let phase = std::f32::consts::TAU * frame as f32 / 48000.0;
        let sample = (phase * 100.0).sin() * 0.1 + (phase * 4000.0).sin() * 0.05;
        if channel == 0 { sample } else { -sample }
    });
    for (name, eq, audition, spectrum) in [
        ("plain", false, false, false),
        ("live-eq", true, false, true),
        ("audition", true, true, true),
        ("hidden-eq", true, false, false),
    ] {
        let mut total = [0_u128; 9];
        let mut callback = [0_u128; 9];
        let mut reader = [0_u128; 9];
        let mut fingerprint = None;
        let mut drops = None;
        for trial in 0..9 {
            let start = Instant::now();
            let monitor = EqMonitor::default();
            monitor.set_spectrum_enabled(spectrum);
            monitor.set_spectrum_settings(Settings::default());
            let mut settings = EqSettings::default();
            let mut audio = PreparedAudio::new(WavStream::open(&fixture.source, 0.0).unwrap());
            audio
                .set_eq(
                    eq.then(|| EqControl {
                        session: EqSessionId(7),
                        revision: 0,
                        plan: settings.compile(48000).unwrap(),
                        audition: None,
                        requested: Instant::now(),
                        received: Arc::default(),
                    }),
                    &monitor,
                )
                .unwrap();
            // Match Session::install: worker owners outlive callback retirement.
            let _clock = audio.stream.clock.clone();
            let _gain_target = audio.stream.gain_target.clone();
            let output_monitor = Monitor::default();
            let mut stream = output_monitor.tap(audio.stream);
            let mut samples = Vec::with_capacity(48 * 1024);
            let mut callback_ns = 0;
            let mut reader_ns = 0;
            for block in 0..48 {
                if let Some(sender) = &mut audio.eq {
                    settings.bands[1].frequency_millihz =
                        if block % 2 == 0 { 2_000_000 } else { 6_000_000 };
                    sender.offer_control_at(
                        7,
                        block + 1,
                        settings.compile(48000).unwrap(),
                        audition.then(|| settings.bands[1].audition_plan(48000).unwrap()),
                        Instant::now(),
                        Arc::default(),
                    );
                }
                audio.writer.fill(&mut audio.wav);
                let before = Instant::now();
                assert_eq!(
                    crate::allocation_counter::measure(|| {
                        for _ in 0..1024 {
                            samples.push(stream.next().unwrap());
                        }
                    }),
                    0,
                    "callback must neither allocate nor free"
                );
                callback_ns += before.elapsed().as_nanos();
                let before = Instant::now();
                black_box(monitor.read());
                black_box(output_monitor.read());
                reader_ns += before.elapsed().as_nanos();
                if let Some(sender) = &mut audio.eq {
                    sender.flush();
                }
            }
            callback[trial] = callback_ns;
            reader[trial] = reader_ns;
            total[trial] = start.elapsed().as_nanos();
            let mut hash = Sha256::new();
            for sample in &samples {
                assert!(sample.is_finite() && sample.abs() < 1.0);
                hash.update(sample.to_bits().to_le_bytes());
            }
            let hash: String = hash
                .finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!(fingerprint.get_or_insert(hash.clone()), &hash);
            let dropped = (monitor.capture_drops(), output_monitor.capture_drops());
            assert_eq!(*drops.get_or_insert(dropped), dropped);
            assert_eq!(crate::allocation_counter::measure(|| drop(stream)), 0);
            if let Some(sender) = &mut audio.eq {
                assert!(sender.abandoned());
            }
        }
        total.sort();
        callback.sort();
        reader.sort();
        eprintln!(
            "B02_PROBE {name} total_ns={} callback_ns={} reader_ns={} callback_allocations=0 callback_frees=0",
            total[4], callback[4], reader[4]
        );
        eprintln!(
            "B02_SCENE {name} samples=49152 sha256={} drops={:?}",
            fingerprint.unwrap(),
            drops.unwrap()
        );
    }
}

#[test]
#[ignore = "paired release playback worker probe"]
fn playback_session_timing() {
    let fixture = Fixture::new();
    let source = fixture.source();
    let mut playback = Playback::offline(source.clone());
    let (mixer, mut callback) = rodio::mixer::mixer(rodio::nz!(2), rodio::nz!(1000));
    mixer.add(rodio::source::Zero::new(rodio::nz!(2), rodio::nz!(1000)));
    let worker = OfflineWorker::start(playback.shared.clone(), move |_| {
        Ok(Output {
            _device: None,
            mixer: mixer.clone(),
        })
    });
    let wait = |playback: &Playback| {
        let desired = playback.desired();
        let start = Instant::now();
        loop {
            let guard = worker.shared.state.lock().unwrap();
            if guard.snapshot.revision == desired.revision {
                let snapshot = guard.snapshot.clone();
                drop(guard);
                assert_eq!(snapshot.source_revision, desired.source_revision);
                assert_eq!(snapshot.seek_revision, desired.seek_revision);
                assert_eq!(snapshot.playing, desired.playing);
                assert!(snapshot.error.is_none());
                break;
            }
            drop(guard);
            assert!(start.elapsed() < Duration::from_secs(2));
            std::thread::yield_now();
        }
    };
    wait(&playback);
    for name in ["play-pause", "paused-seek", "paused-replacement"] {
        let mut timings = [0_u128; 9];
        for timing in &mut timings {
            for i in 0..100 {
                let start = Instant::now();
                let seconds = [0.125, 0.25][i % 2];
                match name {
                    "play-pause" => playback.set_playing(i % 2 == 0),
                    "paused-seek" => playback.seek(seconds),
                    _ => playback.replace_source_at(source.clone(), seconds, false),
                }
                wait(&playback);
                *timing += start.elapsed().as_nanos();
                if name != "play-pause" {
                    assert!((playback.snapshot().seconds - seconds).abs() < 0.0001);
                    for _ in 0..64 {
                        std::hint::black_box(callback.next());
                    }
                }
            }
        }
        timings.sort();
        eprintln!("SESSION_PROBE {name} ns={}", timings[4] / 100);
    }
}

#[test]
#[ignore = "opens the native output device with silent PCM"]
fn native_playback_boundary() {
    use autolight_audio::{eq::settings::EqSettings, test_support::AudioFixture};
    // Exercise the real device callback without producing audible test tones.
    let fixture = AudioFixture::new(48000, 2, 144000, |_, _| 0.0);
    let mut playback = Playback::offline(fixture.source.clone());
    let mut settings = EqSettings::default();
    let session = playback.replace_source_with_eq_at(
        fixture.source.clone(),
        settings.compile(48000).unwrap(),
        0.0,
        true,
    );
    live::set_diagnostics(true);
    live::reset_diagnostic_max();
    let worker = OfflineWorker::start(playback.shared.clone(), Output::open);
    worker.wait_for_snapshot(|s| s.playing && s.seconds > 0.03);
    let source_revision = playback.desired().source_revision;
    let controls = live::control_metrics().0;
    for cutoff in [200_000, 800_000, 2_000_000] {
        settings.bands[1].frequency_millihz = cutoff;
        let before = live::control_metrics().0;
        assert!(playback.update_eq(session, settings.compile(48000).unwrap()));
        let start = Instant::now();
        while live::control_metrics().0 == before {
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "native control timeout"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    assert!(live::control_metrics().0 >= controls + 3);
    assert_eq!(playback.desired().source_revision, source_revision);
    assert!(playback.set_eq_audition(
        session,
        Some(settings.bands[1].audition_plan(48000).unwrap())
    ));
    playback.seek(0.25);
    let desired = playback.desired();
    assert!(!playback.eq_audition_active());
    worker.wait_for_snapshot(|s| s.revision == desired.revision && s.playing && s.seconds > 0.25);
    playback.set_playing(false);
    let desired = playback.desired();
    worker.wait_for_snapshot(|s| s.revision == desired.revision && !s.playing);
    playback.replace_source_at(fixture.source.clone(), 0.0, true);
    let desired = playback.desired();
    worker.wait_for_snapshot(|s| s.revision == desired.revision && s.playing && s.seconds > 0.03);
    let diagnostics = playback.diagnostics();
    assert_eq!(diagnostics.stream_errors, 0);
    assert!(diagnostics.last_error.is_none());
    eprintln!(
        "B02_NATIVE rate={:?} channels={:?} buffer_frames={:?} stream_errors={} capture_drops={} eq_capture_drops={} controls={} last_us={:?} max_us={:?}",
        diagnostics.sample_rate,
        diagnostics.channels,
        diagnostics.buffer_frames,
        diagnostics.stream_errors,
        diagnostics.capture_drops,
        diagnostics.eq_capture_drops,
        diagnostics.eq_controls,
        diagnostics.eq_last_us,
        diagnostics.eq_max_us
    );
    drop(worker);
    live::set_diagnostics(false);
}
