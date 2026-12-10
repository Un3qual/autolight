use super::*;

fn events(latest: [Option<f64>; 5]) -> [(LayerId, Option<f64>); 5] {
    let ids = [
        LayerId::Beats,
        LayerId::Downbeats,
        LayerId::Annotations,
        LayerId::Events,
        LayerId::Changes,
    ];
    std::array::from_fn(|i| (ids[i], latest[i]))
}

fn clock(seconds: f64) -> (Desired, Snapshot) {
    let mut desired = Desired::default();
    desired.playing = true;
    (
        desired,
        Snapshot {
            playing: true,
            seconds,
            ..Snapshot::default()
        },
    )
}

#[test]
fn crossing_events_pulses_only_their_layers_and_fades_on_audio_time() {
    let mut activity = LayerActivity::default();
    let (desired, mut audio) = clock(0.9);
    activity.update(&desired, &audio, events([None; 5]));
    audio.seconds = 1.0;
    activity.update(
        &desired,
        &audio,
        events([Some(1.0), None, Some(1.0), None, None]),
    );
    assert_eq!(activity.intensity(LayerId::Beats, 1.0), 1.0);
    assert_eq!(activity.intensity(LayerId::Annotations, 1.0), 1.0);
    assert_eq!(activity.intensity(LayerId::Downbeats, 1.0), 0.0);
    assert!((activity.intensity(LayerId::Beats, 1.08) - 0.5).abs() < 1e-6);
    assert_eq!(activity.intensity(LayerId::Beats, 1.2), 0.0);
}

#[test]
fn seek_clears_old_pulses_and_skipped_events_but_keeps_target_event() {
    let mut activity = LayerActivity::default();
    let (mut desired, mut audio) = clock(1.0);
    activity.update(&desired, &audio, events([Some(1.0); 5]));
    desired.seek_revision = 1;
    desired.revision = 1;
    desired.seconds = 5.0;
    activity.update(&desired, &audio, events([Some(1.0); 5]));
    assert_eq!(activity.intensity(LayerId::Beats, 1.0), 0.0);
    audio.seek_revision = 1;
    audio.revision = 1;
    audio.seconds = 5.02;
    activity.update(
        &desired,
        &audio,
        events([Some(4.99), None, None, Some(5.0), None]),
    );
    assert_eq!(activity.intensity(LayerId::Beats, 5.02), 0.0);
    assert!((activity.intensity(LayerId::Events, 5.02) - 0.875).abs() < 1e-6);
}

#[test]
fn pause_resume_and_source_change_do_not_replay_old_events() {
    let mut activity = LayerActivity::default();
    let (mut desired, mut audio) = clock(1.0);
    activity.update(&desired, &audio, events([Some(1.0); 5]));
    desired.playing = false;
    audio.playing = false;
    audio.seconds = 1.01;
    activity.update(&desired, &audio, events([Some(1.0); 5]));
    assert_eq!(activity.intensity(LayerId::Events, 1.01), 0.0);
    desired.playing = true;
    audio.playing = true;
    audio.seconds = 1.02;
    activity.update(&desired, &audio, events([Some(1.0); 5]));
    assert_eq!(activity.intensity(LayerId::Events, 1.02), 0.0);
    desired.source_revision = 1;
    audio.source_revision = 1;
    desired.seconds = 0.0;
    audio.seconds = 0.02;
    activity.update(&desired, &audio, events([None; 5]));
    assert_eq!(activity.intensity(LayerId::Events, 0.02), 0.0);
}

#[test]
fn event_lookup_keeps_exact_boundaries_and_empty_outputs() {
    assert_eq!(latest_event(&[0.0, 1.0, 2.0], 1.0), Some(1.0));
    assert_eq!(latest_event(&[1.0], 0.99), None);
    assert_eq!(latest_event(&[], 1.0), None);
}

#[test]
fn initial_paused_seek_target_event_flashes_when_playback_starts() {
    let mut activity = LayerActivity::default();
    let (mut desired, mut audio) = clock(0.0);
    desired.playing = false;
    audio.playing = false;
    activity.update(&desired, &audio, events([Some(0.0); 5]));
    desired.playing = true;
    audio.playing = true;
    audio.seconds = 0.01;
    activity.update(&desired, &audio, events([Some(0.0); 5]));
    assert!(activity.intensity(LayerId::Beats, 0.01) > 0.9);
}

#[test]
fn two_instances_of_the_same_kind_flash_independently() {
    let first = LayerId::Beats;
    let second = LayerId::new(crate::layers::LayerKind::Beats, 42);
    let mut activity = LayerActivity::default();
    let (desired, mut audio) = clock(0.9);
    activity.update(&desired, &audio, [(first, None), (second, None)]);
    audio.seconds = 1.0;
    activity.update(&desired, &audio, [(first, Some(1.0)), (second, None)]);
    assert_eq!(activity.intensity(first, 1.0), 1.0);
    assert_eq!(activity.intensity(second, 1.0), 0.0);
    audio.seconds = 1.1;
    activity.update(&desired, &audio, [(first, Some(1.0)), (second, Some(1.1))]);
    assert_eq!(activity.intensity(second, 1.1), 1.0);
    assert!((activity.intensity(first, 1.1) - 0.375).abs() < 1e-6);
}
