use super::*;

#[test]
fn audit_half_time_majority_recovers_the_full_pulse() {
    let pulse = quantized(120.0, 0.02, 800);
    let beats: Vec<_> = pulse
        .iter()
        .enumerate()
        .filter(|(i, _)| (200..400).contains(i) || i % 2 == 0)
        .map(|(_, t)| *t)
        .collect();
    let bars: Vec<_> = pulse.iter().step_by(4).copied().collect();
    let fit = fit_grid(&beats, &bars, 400.0).unwrap();
    assert!((fit.grid.bpm - 120.0).abs() < 0.002);
    assert!(fit.bar_aligned);
    assert!(fit.error_ms < 15.0);
}

#[test]
fn audit_true_slow_tempo_is_not_doubled() {
    let beats = quantized(60.0, 0.02, 400);
    let bars: Vec<_> = beats.iter().step_by(4).copied().collect();
    let fit = fit_grid(&beats, &bars, 400.0).unwrap();
    assert!((fit.grid.bpm - 60.0).abs() < 0.002);
    assert!(fit.bar_aligned);
}

#[derive(serde::Deserialize)]
struct ModelEvents {
    duration: f64,
    beats: Vec<f32>,
    downbeats: Vec<f32>,
}

#[test]
fn how_low_intro_fits_its_dominant_pulse_despite_sparse_double_time_detections() {
    let events: ModelEvents =
        serde_json::from_str(include_str!("../fixtures/beat-grid/how-low-intro.json")).unwrap();
    let fit = fit_grid(&events.beats, &events.downbeats, events.duration).unwrap();
    assert!((fit.grid.bpm - 72.0).abs() < 0.01);
    assert!((fit.grid.first_beat - 0.04).abs() < 0.01);
    assert!(fit.bar_aligned);
    assert!(fit.error_ms < 25.0);
}

#[test]
fn give_it_to_me_intro_fits_despite_extra_outro_detections() {
    let events: ModelEvents = serde_json::from_str(include_str!(
        "../fixtures/beat-grid/give-it-to-me-intro.json"
    ))
    .unwrap();
    let fit = fit_grid(&events.beats, &events.downbeats, events.duration).unwrap();
    assert!((fit.grid.bpm - 110.61).abs() < 0.02);
    assert!((fit.grid.first_beat - 2.153).abs() < 0.015);
    assert!(fit.bar_aligned);
    assert!(fit.error_ms < 45.0);
}

#[test]
fn a_long_gap_in_detections_does_not_discard_an_otherwise_aligned_grid() {
    let mut beats = quantized(128.0, 0.137, 380);
    beats.drain(170..190);
    let fit = fit_grid(&beats, &[], 180.0).unwrap();
    assert!((fit.grid.bpm - 128.0).abs() < 0.002);
    assert!(fit.error_ms < 15.0);
}

#[test]
fn continuous_tempo_drift_cannot_be_forced_into_one_grid() {
    let mut time = 0.137;
    let beats: Vec<_> = (0..400)
        .map(|i| {
            let beat = ((time / 0.02_f64).round() * 0.02) as f32;
            time += 60.0 / (120.0 + i as f64 * 0.02);
            beat
        })
        .collect();
    assert!(fit_grid(&beats, &[], 220.0).is_err());
}

#[test]
fn a_large_burst_of_off_grid_detections_still_rejects_the_grid() {
    let pulse = quantized(120.0, 0.137, 400);
    let mut beats = Vec::new();
    for (i, beat) in pulse.into_iter().enumerate() {
        beats.push(beat);
        if (260..310).contains(&i) {
            beats.push(beat + 0.18);
        }
    }
    assert!(fit_grid(&beats, &[], 205.0).is_err());
}

fn quantized(bpm: f64, phase: f64, count: usize) -> Vec<f32> {
    (0..count)
        .map(|i| (((phase + i as f64 * 60.0 / bpm) / 0.02).round() * 0.02) as f32)
        .collect()
}
#[test]
fn long_quantized_grid_recovers_rate_and_bar_phase_with_missing_beats() {
    let beats = quantized(128.0, 0.137, 380);
    let bars: Vec<_> = beats.iter().skip(2).step_by(4).copied().collect();
    let mut missing = beats;
    missing.remove(83);
    let fit = fit_grid(&missing, &bars, 180.0).unwrap();
    assert!((fit.grid.bpm - 128.0).abs() < 0.002);
    assert!((fit.grid.first_beat - 1.0745).abs() < 0.005);
    assert!(fit.bar_aligned);
    assert!(fit.error_ms < 15.0);
}
#[test]
fn tempo_step_cannot_be_forced_into_one_grid() {
    let mut beats = quantized(112.0, 0.137, 50);
    let start = f64::from(*beats.last().unwrap()) + 60.0 / 144.0;
    beats.extend(quantized(144.0, start, 60));
    assert!(fit_grid(&beats, &[], 60.0).is_err());
}
#[test]
fn half_time_sections_of_one_constant_pulse_share_a_grid() {
    let pulse = quantized(144.0, 0.02, 368);
    let beats: Vec<_> = pulse
        .iter()
        .enumerate()
        .filter(|(i, _)| (72..202).contains(i) || i % 2 == 0)
        .map(|(_, t)| *t)
        .collect();
    let bars: Vec<_> = pulse.iter().step_by(4).copied().collect();
    let fit = fit_grid(&beats, &bars, 154.0).unwrap();
    assert!((fit.grid.bpm - 144.0).abs() < 0.002);
    assert!((fit.grid.first_beat - 0.02).abs() < 0.005);
    assert!(fit.bar_aligned);
    assert!(fit.error_ms < 15.0);
}
#[test]
fn near_half_time_tempo_change_still_rejects_a_drifting_phase() {
    let mut beats = quantized(144.0, 0.02, 180);
    let start = f64::from(*beats.last().unwrap()) + 60.0 / 72.5;
    beats.extend(quantized(72.5, start, 90));
    assert!(fit_grid(&beats, &[], 155.0).is_err());
}
#[test]
fn stable_beats_without_consistent_four_beat_bars_require_manual_bar_alignment() {
    let beats = quantized(120.0, 0.24, 80);
    let bars: Vec<_> = beats.iter().step_by(3).copied().collect();
    let fit = fit_grid(&beats, &bars, 45.0).unwrap();
    assert!(!fit.bar_aligned);
    assert!((fit.grid.first_beat - 0.24).abs() < 0.005);
}
#[test]
fn aliased_or_sparse_downbeats_do_not_claim_four_beat_bars() {
    let beats = quantized(120.0, 0.24, 80);
    for bars in [
        beats.iter().step_by(8).copied().collect::<Vec<_>>(),
        vec![beats[16], beats[40], beats[72]],
    ] {
        assert!(!fit_grid(&beats, &bars, 45.0).unwrap().bar_aligned);
    }
}
#[test]
fn silence_short_invalid_and_irregular_outputs_are_rejected() {
    for beats in [
        vec![],
        vec![1.0, 2.0],
        vec![f32::NAN; 40],
        (0..60)
            .map(|i| i as f32 * 0.5 + if i % 3 == 0 { 0.15 } else { 0.0 })
            .collect(),
    ] {
        assert!(fit_grid(&beats, &[], 40.0).is_err());
    }
}

#[test]
fn detection_rejects_malformed_model_events_but_keeps_short_valid_tracks() {
    use crate::beat_detection::Detection;
    for events in [
        vec![f32::NAN],
        vec![-0.1],
        vec![2.1],
        vec![0.5, 0.5],
        vec![1.0, 0.5],
    ] {
        assert!(Detection::from_events(events.clone(), vec![], 2.0).is_err());
        assert!(Detection::from_events(vec![], events, 2.0).is_err());
    }
    let result = Detection::from_events(vec![0.0, 1.0, 2.0], vec![0.0], 2.0).unwrap();
    assert_eq!(result.beats, [0.0, 1.0, 2.0]);
    assert_eq!(result.downbeats, [0.0]);
    assert!(result.grid.is_err());
}
