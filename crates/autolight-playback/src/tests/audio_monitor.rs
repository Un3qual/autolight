use super::*;
use rodio::{Player, buffer::SamplesBuffer, mixer::mixer};
use std::time::Duration;

fn stereo(left: f32, right: f32, frames: usize) -> SamplesBuffer {
    SamplesBuffer::new(
        rodio::nz!(2),
        rodio::nz!(48000),
        std::iter::repeat_n([left, right], frames)
            .flatten()
            .collect::<Vec<_>>(),
    )
}
fn render(output: &mut impl Iterator<Item = f32>, frames: usize) {
    for _ in 0..frames * 2 {
        assert!(output.next().is_some());
    }
}

#[test]
fn opposing_stereo_channels_do_not_cancel_the_scope_or_meter() {
    let monitor = Monitor::default();
    let mut output = monitor.tap(stereo(0.5, -0.5, 2048));
    render(&mut output, 2048);
    let reading = monitor.read();
    assert!(reading.active);
    assert!((reading.rms - 0.5).abs() < 1e-6);
    assert_eq!(reading.peak, 0.5);
    assert!(reading.scope.iter().all(|frame| *frame == [0.5, -0.5]));
}

#[test]
fn tap_measures_mixed_player_gain_and_paused_silence() {
    let monitor = Monitor::default();
    let (mixer, source) = mixer(rodio::nz!(2), rodio::nz!(48000));
    mixer.add(rodio::source::Zero::new(rodio::nz!(2), rodio::nz!(48000)));
    let mut output = monitor.tap(source);
    let player = Player::connect_new(&mixer);
    player.pause();
    player.set_volume(0.25);
    player.append(stereo(1.0, -0.5, 8192));
    render(&mut output, 1024);
    assert_eq!(monitor.read().peak, 0.0);
    player.play();
    render(&mut output, 2048);
    let reading = monitor.read();
    assert!(
        (reading.rms - 0.19764235).abs() < 1e-6,
        "rms={}, peak={}, first={:?}",
        reading.rms,
        reading.peak,
        reading.scope[0]
    );
    assert_eq!(reading.peak, 0.25);
    assert!(reading.scope.iter().all(|frame| *frame == [0.25, -0.125]));
}

#[test]
fn reset_rejects_queued_output_from_before_the_seek() {
    let monitor = Monitor::default();
    let mut output = monitor.tap(stereo(0.75, -0.75, 2048));
    render(&mut output, 1024);
    let before = monitor.read();
    assert_eq!(before.peak, 0.75);
    render(&mut output, 256);
    monitor.reset();
    assert!(!monitor.read().active);
    render(&mut output, 512);
    let after = monitor.read();
    assert!(after.active);
    assert_ne!(after.generation, before.generation);
}

#[test]
fn full_queue_never_replays_stale_levels_when_ui_resumes() {
    let monitor = Monitor::default();
    let mut output = monitor.tap(stereo(1.0, -1.0, 96256));
    render(&mut output, 96000);
    assert!(!monitor.read().active);
    render(&mut output, 256);
    assert_eq!(monitor.read().peak, 1.0);
}

#[test]
fn meter_reads_recent_audio_instead_of_accumulated_ui_backlog() {
    let monitor = Monitor::default();
    let values = std::iter::repeat_n([0.0, 0.0], 1024)
        .chain(std::iter::repeat_n([0.5, -0.5], 1024))
        .flatten()
        .collect::<Vec<_>>();
    let mut output = monitor.tap(SamplesBuffer::new(rodio::nz!(2), rodio::nz!(48000), values));
    render(&mut output, 2048);
    assert!((monitor.read().rms - 0.5).abs() < 1e-6);
}

#[test]
fn high_output_rate_preserves_samples_between_ui_frames() {
    let monitor = Monitor::default();
    let values = std::iter::repeat_n([0.0, 0.0], 2048)
        .chain(std::iter::repeat_n([0.5, -0.5], 1024))
        .flatten()
        .collect::<Vec<_>>();
    let mut output = monitor.tap(SamplesBuffer::new(
        rodio::nz!(2),
        rodio::nz!(192000),
        values,
    ));
    render(&mut output, 3072);
    assert_eq!(monitor.read().peak, 0.5);
}

#[test]
fn meter_attack_release_and_peak_hold_have_distinct_behaviors() {
    let mut meter = Ballistics::default();
    meter.advance(0.5, 1.0, 0.1);
    assert!((meter.level_db + 6.0206).abs() < 0.1);
    assert_eq!(meter.peak_db, 0.0);
    meter.advance(0.0, 0.0, 0.25);
    assert_eq!(meter.peak_db, 0.0);
    assert!(meter.level_db < -6.0 && meter.level_db > -60.0);
    meter.advance(0.0, 0.0, 0.5);
    assert!((meter.peak_db + 5.0).abs() < 1e-6);
}

#[test]
fn mono_output_duplicates_the_trace_without_halving_its_level() {
    let monitor = Monitor::default();
    let mut output = monitor.tap(SamplesBuffer::new(
        rodio::nz!(1),
        rodio::nz!(48000),
        vec![0.25; 1024],
    ));
    for _ in 0..1024 {
        assert_eq!(output.next(), Some(0.25));
    }
    let reading = monitor.read();
    assert_eq!(reading.rms, 0.25);
    assert_eq!(reading.peak, 0.25);
    assert!(reading.scope.iter().all(|frame| *frame == [0.25, 0.25]));
}

#[test]
fn callback_keeps_running_while_ui_holds_the_reader_lock() {
    let monitor = Monitor::default();
    let output = monitor.tap(stereo(0.5, -0.5, 96000));
    let ui_lock = monitor.reader.lock().unwrap();
    let (send, recv) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || send.send(output.count()).unwrap());
    let count = recv.recv_timeout(Duration::from_secs(2));
    drop(ui_lock);
    worker.join().unwrap();
    assert_eq!(count.unwrap(), 192000);
}

#[test]
fn eq_spectrum_monitor_keeps_history_and_recent_meter() {
    let monitor = Monitor::default();
    monitor.set_spectrum_enabled(true);
    let mut output = monitor.tap(stereo(0.5, -0.5, 16384));
    for _ in 0..8 {
        render(&mut output, 1024);
        let reading = monitor.read();
        assert_eq!(reading.peak, 0.5);
        assert!((reading.rms - 0.5).abs() < 1e-6);
    }
    let reading = monitor.read();
    let spectrum = reading.spectrum.unwrap();
    assert_eq!(spectrum.sample_rate, 48000);
    assert!((spectrum.bins_dbfs.iter().copied().fold(-90.0, f32::max) + 6.0206).abs() < 0.2);
    monitor.reset();
    assert!(monitor.read().spectrum.is_none());
    monitor.set_spectrum_enabled(false);
    render(&mut output, 8192);
    assert!(monitor.read().spectrum.is_none());
}
#[test]
fn eq_spectrum_overflow_and_capture_never_block_or_allocate() {
    let monitor = Monitor::default();
    monitor.set_spectrum_enabled(true);
    let mut output = monitor.tap(stereo(0.5, -0.5, 96000));
    let allocations = crate::allocation_counter::measure(|| render(&mut output, 96000));
    assert_eq!(allocations, 0);
    assert!(monitor.read().spectrum.is_none());
    assert!(!monitor.read().active);
}

#[test]
fn eq_spectrum_monitor_hot_settings_keep_audio_and_generation() {
    use autolight_audio::eq::spectrum::Resolution;
    use autolight_audio::eq::spectrum::Settings;
    let monitor = Monitor::default();
    monitor.set_spectrum_settings(Settings {
        resolution: Resolution::Balanced,
        ..Settings::default()
    });
    monitor.set_spectrum_enabled(true);
    let mut output = monitor.tap(stereo(0.5, -0.5, 16384));
    render(&mut output, 4096);
    let initial = monitor.read();
    assert!(initial.spectrum.is_none());
    monitor.set_spectrum_settings(Settings {
        resolution: Resolution::Fast,
        ..Settings::default()
    });
    let fast = monitor.read();
    assert!(fast.spectrum.is_some());
    assert_eq!(fast.generation, initial.generation);
    assert_eq!(output.next().unwrap(), 0.5);
}

#[test]
fn replacing_pair_capture_retires_storage_off_callback() {
    let monitor = EqMonitor::default();
    let old = monitor.capture(2, 48000);
    let _new = monitor.capture(2, 48000);
    assert_eq!(crate::allocation_counter::measure(|| drop(old)), 0);
}

#[test]
fn diagnostics_capture_overflow_counts_visualizer_drops_without_dropping_audio() {
    let monitor = Monitor::default();
    let frames = BLOCK * (QUEUE + 3);
    let mut output = monitor.tap(stereo(0.5, -0.5, frames));
    render(&mut output, frames);
    assert_eq!(monitor.capture_drops(), 3);
    monitor.read();
    assert_eq!(monitor.capture_drops(), 3);
}
