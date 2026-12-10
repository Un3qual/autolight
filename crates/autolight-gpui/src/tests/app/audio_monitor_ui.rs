use super::*;
use gpui_kit::{TestAppContext, test::TestWindowExt};

#[gpui_kit::test]
fn meter_readout_stays_fixed_across_digits_and_silence(cx: &mut TestAppContext) {
    let (monitor, cx) = cx.add_window_view(|_, _| OutputMonitor::default());
    let mut first = None;
    for peak in [Some(-11.1), Some(-58.8), Some(-9.9), Some(0.0), None] {
        monitor.update(cx, |monitor, cx| {
            monitor.reading.active = peak.is_some();
            monitor.meter.peak_db = peak.unwrap_or(-60.0);
            cx.notify();
        });
        cx.run_until_parked();
        let bounds = cx.update(|window, _| window.find("output-meter-readout").bounds());
        if let Some(first) = first {
            assert_eq!(bounds, first, "readout moved for {peak:?}");
        } else {
            first = Some(bounds);
        }
    }
}

#[gpui_kit::test]
fn eq_spectrum_pause_fade_terminates(cx: &mut TestAppContext) {
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let playback = autolight_playback::Playback::offline(std::sync::Arc::new(source));
    let (monitor, cx) = cx.add_window_view(|_, _| OutputMonitor::default());
    monitor.update(cx, |v, cx| {
        let desired = playback.desired();
        v.last_transport = (desired.source_revision, desired.seek_revision);
        v.eq_reading.spectrum = Some(std::sync::Arc::new(
            crate::processing::eq::spectrum::SpectrumReading {
                generation: 1,
                sample_rate: 48000,
                frequencies_hz: vec![1000.0],
                bins_dbfs: vec![0.0],
            },
        ));
        v.eq_reading.pre_spectrum = v.eq_reading.spectrum.clone();
        v.poll(&playback, true, cx);
    });
    for _ in 0..90 {
        cx.executor().advance_clock(Duration::from_millis(16));
        cx.run_until_parked();
    }
    monitor.read_with(cx, |v, _| {
        assert!(v.eq_reading.spectrum.is_none());
        assert!(v.eq_reading.pre_spectrum.is_none());
        assert!(!v.fading);
    });
}

#[gpui_kit::test]
fn eq_spectrum_seek_and_source_change_cancel_obsolete_pause_fade(cx: &mut TestAppContext) {
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let mut playback = autolight_playback::Playback::offline(std::sync::Arc::new(source));
    let (monitor, cx) = cx.add_window_view(|_, _| OutputMonitor::default());
    for replace in [false, true] {
        monitor.update(cx, |v, cx| {
            let desired = playback.desired();
            v.last_transport = (desired.source_revision, desired.seek_revision);
            v.eq_reading.spectrum = Some(std::sync::Arc::new(
                crate::processing::eq::spectrum::SpectrumReading {
                    generation: 1,
                    sample_rate: 48000,
                    frequencies_hz: vec![1000.0],
                    bins_dbfs: vec![0.0],
                },
            ));
            v.eq_reading.pre_spectrum = v.eq_reading.spectrum.clone();
            v.poll(&playback, true, cx);
            assert!(v.fading);
        });
        if replace {
            let source = playback.desired().source.unwrap();
            playback.replace_source_at(source, 0.2, false);
        } else {
            playback.seek(0.1);
        }
        monitor.update(cx, |v, cx| v.poll(&playback, true, cx));
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        monitor.read_with(cx, |v, _| {
            assert!(v.eq_reading.spectrum.is_none());
            assert!(v.eq_reading.pre_spectrum.is_none());
            assert!(!v.fading);
        });
    }
}
