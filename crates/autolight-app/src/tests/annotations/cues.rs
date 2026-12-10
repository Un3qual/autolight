use super::acceptance::event_key;
use super::*;
use autolight_analysis::beat_grid::BeatGrid;

#[test]
fn snapping_duplicate_never_moves_it_before_original_end_unless_track_is_full() {
    let mut editor = CueEditor::new(1000, 100);
    editor.add(1.1);
    let end = editor.selected().unwrap().end_frame;
    editor.duplicate(Some(BeatGrid::default())).unwrap();
    let copy = editor.selected().unwrap();
    assert!(copy.start_frame >= end);
    assert_eq!((copy.start_frame, copy.end_frame), (350, 550));
}

#[test]
fn names_and_colors_preserve_timing_and_noops_keep_revision() {
    let mut editor = CueEditor::new(1000, 100);
    let id = editor.add(1.25).unwrap();

    assert!(editor.rename(id, "  Chorus  ").unwrap());
    assert!(editor.set_color(CueColor::Amber));
    let cue = editor.selected().unwrap();
    assert_eq!(cue.name, "Chorus");
    assert_eq!(cue.color, CueColor::Amber);
    assert_eq!((cue.start_frame, cue.end_frame), (125, 325));
    let revision = editor.document_revision();
    assert!(!editor.set_color(CueColor::Amber));
    assert!(!editor.rename(id, "Chorus").unwrap());
    assert!(editor.rename(id, " ").is_err());
    assert_eq!(editor.document_revision(), revision);
}

#[test]
fn duplicate_preserves_metadata_and_has_an_independent_id() {
    let mut editor = CueEditor::new(1000, 100);
    let original = editor.add(1.0).unwrap();
    editor.rename(original, "Drop").unwrap();
    editor.set_color(CueColor::Coral);
    let duplicate = editor.duplicate(None).unwrap();
    let copy = editor.selected().unwrap().clone();
    assert_ne!(original, duplicate);
    assert_eq!((copy.start_frame, copy.end_frame), (300, 500));
    assert_eq!(copy.name, "Drop");
    assert_eq!(copy.color, CueColor::Coral);
    assert_eq!(editor.items().len(), 2);
    assert_eq!(editor.items()[0].id, original);
    assert_eq!(editor.items()[0].name, copy.name);
    assert_eq!(editor.items()[0].color, copy.color);
}

#[test]
fn pasted_cues_convert_rate_snap_start_and_clamp_duration_at_source_edges() {
    let mut source = CueEditor::new(441000, 44100);
    source.add(1.0);
    let copy = source.copy_selected().unwrap();
    let mut target = CueEditor::new(144000, 48000);
    let grid = BeatGrid::new(120.0, 0.0, 3.0).unwrap();
    target.paste_at(&copy, 0.2, Some(grid)).unwrap();
    assert_eq!(
        (
            target.selected().unwrap().start_frame,
            target.selected().unwrap().end_frame
        ),
        (0, 96000)
    );
    target.paste_at(&copy, 3.0, None).unwrap();
    assert_eq!(
        (
            target.selected().unwrap().start_frame,
            target.selected().unwrap().end_frame
        ),
        (48000, 144000)
    );
    let mut short = CueEditor::new(1, 1);
    short.paste_at(&copy, 100.0, None).unwrap();
    assert_eq!(
        (
            short.selected().unwrap().start_frame,
            short.selected().unwrap().end_frame
        ),
        (0, 1)
    );
    let mut empty = CueEditor::default();
    assert!(empty.paste_at(&copy, 0.0, None).is_none());
    assert!(target.paste_at(&copy, f64::NAN, None).is_none());
}

#[test]
fn invalid_clipboard_values_do_not_change_selection_or_document() {
    let mut editor = CueEditor::new(1000, 100);
    editor.add(1.0);
    let before = editor.selected().unwrap().clone();
    let revision = editor.document_revision();
    let mut copy = editor.copy_selected().unwrap();
    copy.rate = 0;
    assert!(editor.paste_at(&copy, 2.0, None).is_none());
    copy.rate = 100;
    copy.duration_frames = 0;
    assert!(editor.paste_at(&copy, 2.0, None).is_none());
    assert_eq!(editor.selected(), Some(&before));
    assert_eq!(editor.document_revision(), revision);
}

#[test]
fn snapping_creates_resizes_and_moves_from_the_actual_edge() {
    let grid = autolight_analysis::beat_grid::BeatGrid::new(120.0, 0.125, 10.0).unwrap();
    let mut editor = CueEditor::new(1000, 100);
    editor.begin_with_snap(None, 1.3, Some(grid));
    editor.drag_to_with_snap(2.4, Some(grid));
    editor.commit();
    let cue = editor.selected().unwrap().clone();
    assert_eq!((cue.start_frame, cue.end_frame), (113, 263));
    editor.begin(Some((cue.id, CuePart::Start)), 1.15);
    editor.drag_to_with_snap(1.65, Some(grid));
    editor.commit();
    assert_eq!(editor.selected().unwrap().start_frame, 163);
    editor.begin(Some((cue.id, CuePart::Move)), 2.0);
    editor.drag_to_with_snap(3.03, Some(grid));
    editor.commit();
    assert_eq!(
        (
            editor.selected().unwrap().start_frame,
            editor.selected().unwrap().end_frame
        ),
        (263, 363)
    );
}
#[test]
fn snapping_preserves_existing_clicks_and_exact_drag_bypass() {
    let grid = autolight_analysis::beat_grid::BeatGrid::new(120.0, 0.0, 10.0).unwrap();
    let mut editor = CueEditor::new(1000, 100);
    let id = editor.add(1.13).unwrap();
    let cue = editor.selected().unwrap().clone();
    let revision = editor.document_revision();
    for part in [CuePart::Move, CuePart::Start, CuePart::End] {
        editor.begin(Some((id, part)), 1.2);
        editor.drag_to_with_snap(1.2, Some(grid));
        editor.commit();
        assert_eq!(editor.selected().unwrap(), &cue);
        assert_eq!(editor.document_revision(), revision);
    }
    editor.begin(Some((id, CuePart::Move)), 1.2);
    editor.drag_to_with_snap(1.33, None);
    editor.commit();
    assert_eq!(editor.selected().unwrap().start_frame, 126);
    assert_eq!(editor.document_revision(), revision + 1);
}
#[test]
fn short_snapped_creations_and_add_at_eof_keep_a_valid_range() {
    let grid = autolight_analysis::beat_grid::BeatGrid::new(120.0, 0.0, 3.0).unwrap();
    let mut editor = CueEditor::new(300, 100);
    editor.begin_with_snap(None, 1.1, Some(grid));
    editor.drag_to_with_snap(1.13, Some(grid));
    editor.commit();
    assert_eq!(
        (
            editor.selected().unwrap().start_frame,
            editor.selected().unwrap().end_frame
        ),
        (100, 150)
    );
    editor.add_with_snap(3.0, Some(grid));
    assert_eq!(
        (
            editor.selected().unwrap().start_frame,
            editor.selected().unwrap().end_frame
        ),
        (100, 300)
    );
    editor.begin_with_snap(None, 2.99, Some(grid));
    editor.drag_to_with_snap(3.0, Some(grid));
    editor.commit();
    assert_eq!(
        (
            editor.selected().unwrap().start_frame,
            editor.selected().unwrap().end_frame
        ),
        (250, 300)
    );
}
#[test]
fn collapsed_backwards_snapped_creation_uses_previous_beat() {
    let grid = BeatGrid::new(120.0, 0.0, 10.0).unwrap();
    let mut editor = CueEditor::new(1000, 100);
    editor.begin_with_snap(None, 1.13, Some(grid));
    editor.drag_to_with_snap(1.1, Some(grid));
    editor.commit();
    let cue = editor.selected().unwrap();
    assert_eq!((cue.start_frame, cue.end_frame), (50, 100));
}
#[test]
fn backwards_snapping_at_half_frame_beats_retains_a_whole_beat() {
    let grid = BeatGrid::new(120.0, 0.125, 10.0).unwrap();
    let mut editor = CueEditor::new(441000, 44100);
    editor.begin_with_snap(None, 1.13, Some(grid));
    editor.drag_to_with_snap(1.10, Some(grid));
    editor.commit();
    let cue = editor.selected().unwrap();
    // .625 s and 1.125 s both end at half a 44.1 kHz frame; round upwards.
    assert_eq!((cue.start_frame, cue.end_frame), (27563, 49613));
}
#[test]
fn backwards_creation_is_frame_aligned_and_commits_once() {
    let mut editor = CueEditor::new(1000, 100);
    editor.begin(None, 4.0);
    for time in [3.9, 3.1, 2.555] {
        editor.drag_to(time);
        assert_eq!(editor.document_revision(), 0);
    }
    editor.commit();
    assert_eq!(
        (
            editor.selected().unwrap().start_frame,
            editor.selected().unwrap().end_frame
        ),
        (256, 400)
    );
    assert_eq!(editor.document_revision(), 1);
}

#[test]
fn move_clamps_whole_range_without_changing_length() {
    let mut editor = CueEditor::new(1000, 100);
    let id = editor.add(3.0).unwrap();
    editor.begin(Some((id, CuePart::Move)), 3.5);
    editor.drag_to(10.0);
    assert_eq!(
        (
            editor.selected().unwrap().start_frame,
            editor.selected().unwrap().end_frame
        ),
        (800, 1000)
    );
    editor.drag_to(-100.0);
    editor.commit();
    assert_eq!(
        (
            editor.selected().unwrap().start_frame,
            editor.selected().unwrap().end_frame
        ),
        (0, 200)
    );
}

#[test]
fn resize_never_inverts_or_leaves_source_bounds() {
    let mut editor = CueEditor::new(1000, 100);
    let id = editor.add(3.0).unwrap();
    editor.begin(Some((id, CuePart::Start)), 3.0);
    editor.drag_to(9.0);
    editor.commit();
    assert_eq!(editor.selected().unwrap().start_frame, 499);
    editor.begin(Some((id, CuePart::End)), 5.0);
    editor.drag_to(-1.0);
    editor.commit();
    assert_eq!(editor.selected().unwrap().end_frame, 500);
    editor.begin(Some((id, CuePart::End)), 5.0);
    editor.drag_to(20.0);
    editor.commit();
    assert_eq!(editor.selected().unwrap().end_frame, 1000);
}

#[test]
fn cancel_restores_range_and_selection_without_document_changes() {
    let mut editor = CueEditor::new(1000, 100);
    let id = editor.add(2.0).unwrap();
    let selected = editor.add(6.0).unwrap();
    let before = editor.items().to_vec();
    let revision = editor.document_revision();
    editor.begin(Some((id, CuePart::Move)), 2.0);
    editor.drag_to(4.0);
    editor.cancel();
    assert_eq!(editor.items(), before);
    assert_eq!(editor.selected().unwrap().id, selected);
    editor.begin(None, 8.0);
    editor.drag_to(9.0);
    editor.cancel();
    assert_eq!(editor.items(), before);
    assert_eq!(editor.selected().unwrap().id, selected);
    assert_eq!(editor.document_revision(), revision);
}

#[test]
fn deletion_preserves_other_cues_and_never_reuses_ids() {
    let mut editor = CueEditor::new(1000, 100);
    let first = editor.add(0.0).unwrap();
    let before = editor.items()[0].clone();
    let second = editor.add(0.0).unwrap(); // Overlap is allowed.
    editor.delete_selected();
    assert_eq!(editor.items(), [before]);
    assert!(editor.selected().is_none());
    let next = editor.add(1.0).unwrap();
    assert!(next > second && second > first);
}

#[test]
fn empty_audio_invalid_times_and_tail_creation_are_safe() {
    assert!(CueEditor::new(0, 100).add(0.0).is_none());
    assert!(CueEditor::new(100, 0).add(0.0).is_none());
    let mut editor = CueEditor::new(1000, 100);
    assert!(editor.add(f64::NAN).is_none());
    editor.add(10.0);
    assert_eq!(
        (
            editor.selected().unwrap().start_frame,
            editor.selected().unwrap().end_frame
        ),
        (800, 1000)
    );
    editor.begin(None, 10.0);
    editor.commit();
    assert_eq!(
        (
            editor.selected().unwrap().start_frame,
            editor.selected().unwrap().end_frame
        ),
        (999, 1000)
    );
    editor.drag_to(f64::INFINITY);
    for (name, start, end) in [
        ("", 0.0, 1.0),
        ("Cue", f64::NAN, 1.0),
        ("Cue", 2.0, 1.0),
        ("Cue", 0.0, 11.0),
        ("Cue", 1.0, 1.001),
    ] {
        assert!(editor.edit_selected(name, start, end).is_err());
    }
    assert_eq!(editor.selected().unwrap().start_frame, 999);
}

#[test]
fn resize_preserves_the_edge_grab_offset_and_noop_revision() {
    let mut editor = CueEditor::new(1000, 100);
    let id = editor.add(3.0).unwrap();
    let revision = editor.document_revision();
    editor.begin(Some((id, CuePart::Start)), 3.04);
    editor.drag_to(3.04);
    editor.commit();
    assert_eq!(editor.selected().unwrap().start_frame, 300);
    assert_eq!(editor.document_revision(), revision);
    editor.begin(Some((id, CuePart::End)), 4.96);
    editor.drag_to(5.96);
    editor.commit();
    assert_eq!(editor.selected().unwrap().end_frame, 600);
    assert_eq!(editor.document_revision(), revision + 1);
}

#[test]
fn inspector_decimal_rounding_keeps_a_final_audio_frame_valid() {
    let mut editor = CueEditor::new(1, 44100);
    editor.add(0.0);
    assert!(editor.edit_selected("One sample", 0.0, 0.000022676).is_ok());
    assert_eq!(editor.selected().unwrap().end_frame, 1);
    assert!(editor.edit_selected("Too long", 0.0, 0.00005).is_err());
}

#[test]
fn no_op_selection_preserves_the_document_revision() {
    let mut editor = CueEditor::new(1000, 100);
    let first = editor.add(1.0).unwrap();
    editor.add(5.0);
    let before = editor.items().to_vec();
    let revision = editor.document_revision();
    editor.begin(Some((first, CuePart::Move)), 1.5);
    editor.commit();
    assert_eq!(editor.items(), before);
    assert_eq!(editor.document_revision(), revision);
    assert_eq!(editor.selected().unwrap().id, first);
}

#[test]
fn accepted_points_keep_provenance_through_move_metadata_and_transfer() {
    let mut editor = CueEditor::new(480000, 48000);
    let origin = CueProvenance {
        curve_event: None,
        event_filter: None,
        audio_input: None,
        layer: None,
        processor: "Beat This! full".into(),
        source: "song.wav".into(),
        event: "Downbeat".into(),
        detected_seconds: 1.25,
        analysis_run: 1,
        detected_end_seconds: None,
        settings: None,
    };
    let id = editor
        .accept_point(1.25, "Downbeat", origin.clone())
        .unwrap();
    assert!(editor.selected().unwrap().is_point());
    assert_eq!(editor.selected().unwrap().start_frame, 60000);
    assert!(
        editor
            .accept_point(1.25, "Downbeat", origin.clone())
            .is_none()
    );
    editor.begin_with_snap(Some((id, CuePart::End)), 1.25, None);
    editor.drag_to_with_snap(2.0, None);
    editor.commit();
    let point = editor.selected().unwrap();
    assert_eq!(point.start_frame, point.end_frame);
    assert_eq!(point.start_frame, 96000);
    assert_eq!(point.provenance.as_ref(), Some(&origin));
    editor.rename(id, "Phrase start").unwrap();
    editor.set_color(CueColor::Amber);
    let copy = editor.copy_selected().unwrap();
    let mut other = CueEditor::new(441000, 44100);
    other.paste_at(&copy, 3.0, None).unwrap();
    assert_eq!(other.selected().unwrap().start_frame, 132300);
    assert!(other.selected().unwrap().is_point());
    assert_eq!(other.selected().unwrap().provenance.as_ref(), Some(&origin));
    assert_eq!(editor.selected().unwrap().name, "Phrase start");
    assert_eq!(editor.selected().unwrap().color, CueColor::Amber);
    assert_eq!(
        editor.selected().unwrap().provenance.as_ref(),
        Some(&origin)
    );
}

#[test]
fn point_inspector_edits_time_without_turning_it_into_a_range() {
    let mut editor = CueEditor::new(480000, 48000);
    editor.add_point(2.0, None).unwrap();
    editor.edit_selected("Accent", 4.0, 4.0).unwrap();
    assert!(editor.selected().unwrap().is_point());
    assert_eq!(editor.selected().unwrap().start_frame, 192000);
    assert!(editor.edit_selected("Accent", -1.0, -1.0).is_err());
    assert!(editor.edit_selected("Accent", 11.0, 11.0).is_err());
}

#[test]
fn playback_start_index_tracks_out_of_order_edits_and_drag_cancel() {
    let mut editor = CueEditor::new(480_000, 48_000);
    let late = editor.add_point(6.0, None).unwrap();
    let early = editor.add_point(2.0, None).unwrap();
    assert_eq!(editor.latest_start(5.0), Some(2.0));
    editor.select(late);
    editor.edit_selected("Moved", 3.0, 3.0).unwrap();
    assert_eq!(editor.latest_start(5.0), Some(3.0));

    editor.begin_with_snap(Some((early, CuePart::Move)), 2.0, None);
    editor.drag_to_with_snap(4.0, None);
    assert_eq!(editor.latest_start(5.0), Some(4.0));
    editor.cancel();
    assert_eq!(editor.latest_start(5.0), Some(3.0));
    editor.select(late);
    editor.delete_selected();
    assert_eq!(editor.latest_start(5.0), Some(2.0));
}

#[test]
fn document_restore_preserves_cues_caches_selection_policy_and_id_watermark() {
    let mut editor = CueEditor::new(1000, 100);
    let origin = event_origin(1.25);
    let point = editor.accept_point(1.25, "Accent", origin.clone()).unwrap();
    let range = editor.add(4.0).unwrap();
    let saved = editor.snapshot();
    let original = editor.items().to_vec();
    assert_eq!(editor.latest_start(5.0), Some(4.0));
    assert!(editor.contains_event(event_key(&origin)));
    editor.rename(point, "Reviewed").unwrap();
    editor.edit_selected("Moved", 6.0, 7.0).unwrap();
    assert_eq!(editor.latest_start(5.0), Some(1.25));
    let last_id = editor.add_point(8.0, None).unwrap();
    editor.select(range);
    let mut restored = saved.clone();
    restored.restore_navigation(Some(&editor));
    assert_eq!(restored.items(), original);
    assert_eq!(restored.selected().unwrap().id, range);
    assert_eq!(restored.latest_start(5.0), Some(4.0));
    assert!(restored.contains_event(event_key(&origin)));
    assert_eq!(
        restored.accept_points(&[(1.25, origin)], "Ignored", CueColor::Mint),
        Ok(0)
    );
    editor.deselect();
    let mut unselected = saved.clone();
    unselected.restore_navigation(Some(&editor));
    assert!(unselected.selected().is_none());
    assert!(unselected.add_point(9.0, None).unwrap() > last_id);
    restored.select(point);
    restored.delete_selected();
    assert_eq!(restored.latest_start(3.0), None);
}

fn event_origin(time: f64) -> CueProvenance {
    CueProvenance {
        curve_event: None,
        event_filter: None,
        audio_input: None,
        layer: None,
        processor: "SuperFlux".into(),
        source: "song.mp3".into(),
        event: "Onset".into(),
        detected_seconds: time,
        analysis_run: 3,
        detected_end_seconds: None,
        settings: Some("Sensitivity 60".into()),
    }
}

#[test]
fn accepted_ranges_keep_both_edges_and_commit_one_revision() {
    let mut editor = CueEditor::new(10_000, 1000);
    let ranges = [
        (1.125, 3.25, event_origin(1.125)),
        (3.25, 9.5, event_origin(3.25)),
    ];
    assert_eq!(
        editor.accept_ranges(&ranges, "Verse", CueColor::Mint),
        Ok(2)
    );
    assert_eq!(
        editor
            .items()
            .iter()
            .map(|c| (c.start_frame, c.end_frame))
            .collect::<Vec<_>>(),
        [(1125, 3250), (3250, 9500)]
    );
    assert!(
        editor
            .items()
            .iter()
            .all(|c| c.name == "Verse" && c.color == CueColor::Mint && c.provenance.is_some())
    );
    assert_eq!(
        editor.accept_ranges(&ranges, "Ignored", CueColor::Coral),
        Ok(0)
    );
    assert_eq!(editor.document_revision(), 1);
}

#[test]
fn invalid_range_batch_cannot_partially_add_annotations() {
    for end in [0.5, 1.0, 1.0001, 11.0, f64::NAN] {
        let mut editor = CueEditor::new(10_000, 1000);
        assert!(
            editor
                .accept_ranges(
                    &[(2.0, 3.0, event_origin(2.0)), (1.0, end, event_origin(1.0))],
                    "Section",
                    CueColor::Mint
                )
                .is_err()
        );
        assert!(editor.items().is_empty());
    }
}

#[test]
fn bulk_acceptance_preserves_each_origin_and_authored_metadata() {
    let mut editor = CueEditor::new(480000, 48000);
    editor.add(4.0).unwrap();
    let before = editor.selected().unwrap().clone();
    assert_eq!(editor.latest_start(3.0), None);
    let points: Vec<_> = [1.125, 2.25, 3.375].map(|t| (t, event_origin(t))).into();
    assert_eq!(
        editor.accept_points(&points, "  Accents  ", CueColor::Coral),
        Ok(3)
    );
    let accepted = editor.items()[1..].to_vec();
    for (cue, (time, origin)) in accepted.iter().zip(&points) {
        assert!(cue.is_point());
        assert_eq!(cue.start_frame, (time * 48000.0).round() as u64);
        assert_eq!(cue.name, "Accents");
        assert_eq!(cue.color, CueColor::Coral);
        assert_eq!(cue.provenance.as_ref(), Some(origin));
    }
    assert_eq!(editor.latest_start(3.5), Some(3.375));
    editor.rename(accepted[2].id, "Last accent").unwrap();
    assert_eq!(editor.items()[0], before);
    assert_eq!(editor.items()[1..3], accepted[..2]);
    assert_eq!(editor.selected().unwrap().name, "Last accent");
    assert_eq!(editor.latest_start(3.5), Some(3.375));
}

#[test]
fn bulk_duplicates_ignore_run_settings_and_authored_edits_without_document_changes() {
    let mut editor = CueEditor::new(1000, 100);
    let points: Vec<_> = [1.25, 2.25].map(|t| (t, event_origin(t))).into();
    editor
        .accept_points(&points[..1], "Accent", CueColor::Slate)
        .unwrap();

    editor.edit_selected("Edited", 4.0, 4.0).unwrap();
    let mut rerun = points[0].clone();
    rerun.1.analysis_run += 1;
    rerun.1.settings = Some("Other settings".into());
    assert_eq!(
        editor.accept_points(
            &[rerun.clone(), points[1].clone(), points[1].clone()],
            "New",
            CueColor::Mint
        ),
        Ok(1)
    );
    assert_eq!(editor.items().len(), 2);
    assert_eq!(editor.items()[0].name, "Edited");
    assert_eq!(editor.items()[0].start_frame, 400);
    let before = editor.items().to_vec();
    let selected = editor.selected().cloned();
    let revision = editor.document_revision();
    assert_eq!(
        editor.accept_points(&[rerun], "Ignored", CueColor::Violet),
        Ok(0)
    );
    assert_eq!(editor.items(), before);
    assert_eq!(editor.selected(), selected.as_ref());
    assert_eq!(editor.document_revision(), revision);
}

#[test]
fn duplicate_batches_reuse_the_acceptance_index() {
    let mut editor = CueEditor::new(1000, 100);
    let points = [(1.25, event_origin(1.25)), (2.25, event_origin(2.25))];
    assert_eq!(editor.accept_points(&points, "", CueColor::Slate), Ok(2));
    assert!(editor.contains_event(event_key(&points[0].1)));
    let scans = editor.acceptance_scans.get();
    for _ in 0..3 {
        assert_eq!(editor.accept_points(&points, "", CueColor::Mint), Ok(0));
        assert_eq!(editor.acceptance_scans.get(), scans);
    }
}

#[test]
fn point_acceptance_canonicalizes_zero_for_batch_duplicates_and_cached_lookup() {
    let mut editor = CueEditor::new(1000, 100);
    let points = [(0.0, event_origin(-0.0)), (0.0, event_origin(0.0))];
    assert_eq!(editor.accept_points(&points, "", CueColor::Slate), Ok(1));
    for (_, origin) in &points {
        assert!(editor.contains_event(event_key(origin)));
    }
    assert_eq!(editor.acceptance_scans.get(), 1);
    assert_eq!(editor.accept_points(&points, "", CueColor::Mint), Ok(0));
}

#[test]
fn acceptance_distinguishes_each_provenance_identity_field() {
    use crate::document::provenance::audio::AudioInput;
    use crate::document::provenance::audio::AudioInputProvenance;
    use crate::document::provenance::audio::SourceKey;
    let input = AudioInputProvenance {
        key: SourceKey {
            track: 1,
            provider: AudioInput::Original,
            generation: 0,
        },
        name: "Original audio".into(),
        separation: None,
        filter: None,
        stem: None,
        binding: None,
        lineage: Vec::new().into(),
    };
    let origin = CueProvenance {
        layer: Some("regions-1".into()),
        audio_input: Some(input.clone().into()),
        detected_end_seconds: Some(3.0),
        ..event_origin(1.0)
    };
    let variants = [
        CueProvenance {
            layer: Some("regions-2".into()),
            ..origin.clone()
        },
        CueProvenance {
            processor: "Energy".into(),
            ..origin.clone()
        },
        CueProvenance {
            source: "other.mp3".into(),
            ..origin.clone()
        },
        CueProvenance {
            event: "Region".into(),
            ..origin.clone()
        },
        CueProvenance {
            detected_seconds: 1.25,
            ..origin.clone()
        },
        CueProvenance {
            detected_end_seconds: Some(4.0),
            ..origin.clone()
        },
        CueProvenance {
            audio_input: Some(
                AudioInputProvenance {
                    key: SourceKey {
                        generation: 1,
                        ..input.key
                    },
                    ..input
                }
                .into(),
            ),
            ..origin.clone()
        },
    ];
    let mut editor = CueEditor::new(1000, 100);
    assert_eq!(
        editor.accept_ranges(&[(1.0, 3.0, origin.clone())], "", CueColor::Slate),
        Ok(1)
    );
    for variant in variants {
        assert!(!editor.contains_event(event_key(&variant)));
        assert_eq!(
            editor.accept_ranges(
                &[(
                    variant.detected_seconds,
                    variant.detected_end_seconds.unwrap(),
                    variant
                )],
                "",
                CueColor::Slate
            ),
            Ok(1)
        );
    }
}

#[test]
fn bulk_invalid_input_is_atomic_and_preserves_selection_and_revision() {
    let mut editor = CueEditor::new(1000, 100);
    editor.add(4.0);
    let before = editor.items().to_vec();
    let revision = editor.document_revision();
    for points in [
        vec![(1.0, event_origin(1.0)), (11.0, event_origin(11.0))],
        vec![(f64::NAN, event_origin(1.0))],
        vec![(1.0, event_origin(f64::INFINITY))],
    ] {
        assert!(
            editor
                .accept_points(&points, "Accent", CueColor::Mint)
                .is_err()
        );
    }
    assert!(
        editor
            .accept_points(&[(1.0, event_origin(1.0))], &"a".repeat(81), CueColor::Mint)
            .is_err()
    );
    assert_eq!(editor.items(), before);
    assert_eq!(editor.selected(), before.last());
    assert_eq!(editor.document_revision(), revision);
}

#[test]
fn blank_bulk_name_preserves_each_event_kind_and_commits_one_revision() {
    let mut editor = CueEditor::new(1000, 100);
    let points = [(1.0, "Energy rise"), (3.0, "Quiet passage start")].map(|(time, event)| {
        (
            time,
            CueProvenance {
                curve_event: None,
                event_filter: None,
                audio_input: None,
                layer: None,
                processor: "Energy".into(),
                source: "song.wav".into(),
                event: event.into(),
                detected_seconds: time,
                analysis_run: 1,
                detected_end_seconds: None,
                settings: None,
            },
        )
    });
    assert_eq!(editor.accept_points(&points, "  ", CueColor::Amber), Ok(2));
    assert_eq!(
        editor
            .items()
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        ["Energy rise", "Quiet passage start"]
    );
    assert_eq!(editor.document_revision(), 1);
}

#[test]
fn invalid_default_event_name_rejects_the_whole_bulk_action() {
    let mut editor = CueEditor::new(1000, 100);
    let points = [(1.0, "Energy rise"), (2.0, "")].map(|(time, name)| {
        (
            time,
            CueProvenance {
                curve_event: None,
                event_filter: None,
                audio_input: None,
                layer: None,
                processor: "Energy".into(),
                source: "song.wav".into(),
                event: name.into(),
                detected_seconds: time,
                analysis_run: 1,
                detected_end_seconds: None,
                settings: None,
            },
        )
    });
    assert!(editor.accept_points(&points, "", CueColor::Amber).is_err());
    assert!(editor.items().is_empty());
    assert_eq!(editor.document_revision(), 0);
}

#[test]
fn changed_range_end_is_a_new_suggestion_but_authored_edits_do_not_reset_acceptance() {
    let mut editor = CueEditor::new(10000, 1000);
    let old = [(1.0, 3.0, event_origin(1.0))];
    assert_eq!(editor.accept_ranges(&old, "", CueColor::Slate), Ok(1));
    let id = editor.items()[0].id;
    editor.selection = Some(id);
    editor.begin_with_snap(Some((id, CuePart::End)), 3.0, None);
    editor.drag_to_with_snap(4.0, None);
    editor.commit();
    assert_eq!(editor.accept_ranges(&old, "", CueColor::Slate), Ok(0));
    assert_eq!(
        editor.accept_ranges(&[(1.0, 5.0, event_origin(1.0))], "", CueColor::Slate),
        Ok(1)
    );
    assert_eq!(
        editor.items()[0]
            .provenance
            .as_ref()
            .unwrap()
            .detected_end_seconds,
        Some(3.0)
    );
    assert_eq!(
        editor.items()[1]
            .provenance
            .as_ref()
            .unwrap()
            .detected_end_seconds,
        Some(5.0)
    );
}

#[test]
fn batch6_history_cue_snapshots_share_unchanged_documents() {
    let mut editor = CueEditor::new(10000, 100);
    for i in 0..100 {
        editor.add(i as f64 * 0.5).unwrap();
    }
    let snapshot = editor.snapshot();
    assert_eq!(editor.items().as_ptr(), snapshot.items().as_ptr());
    let selected = editor.selected().unwrap().id;
    editor.rename(selected, "Changed").unwrap();
    assert_ne!(editor.items().as_ptr(), snapshot.items().as_ptr());
    assert_ne!(
        editor.selected().unwrap().name,
        snapshot.selected().unwrap().name
    );
    assert_eq!(snapshot.items().len(), 100);
}

#[test]
fn shared_provenance_preserves_clipboard_json_and_paste() {
    let expected = serde_json::json!({
        "name": "Accent", "color": "mint", "duration_frames": 0,
        "rate": 100, "point": true,
        "provenance": { "processor": "SuperFlux", "source": "song.mp3",
            "event": "Onset", "detected_seconds": 1.25, "analysis_run": 3,
            "settings": "Sensitivity 60" }
    });
    let copy = CueCopy {
        name: "Accent".into(),
        color: CueColor::Mint,
        duration_frames: 0,
        rate: 100,
        point: true,
        provenance: Some(event_origin(1.25)),
    };
    assert_eq!(serde_json::to_value(&copy).unwrap(), expected);
    let restored: CueCopy = serde_json::from_value(expected.clone()).unwrap();
    let mut editor = CueEditor::new(1000, 100);
    editor.paste_at(&restored, 2.0, None).unwrap();
    assert_eq!(editor.selected().unwrap().start_frame, 200);
    assert_eq!(
        serde_json::to_value(editor.copy_selected().unwrap()).unwrap(),
        expected
    );
}
