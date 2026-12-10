use super::*;

fn repeated_sections(length: usize, changed_feature: usize) -> Vec<[f32; 25]> {
    (0..length)
        .map(|index| {
            let mut frame = [0.0; 25];
            let section = (index / (length / 4)) % 2;
            frame[0] = std::f32::consts::FRAC_1_SQRT_2;
            frame[13] = std::f32::consts::FRAC_1_SQRT_2;
            if section == 1 {
                frame[changed_feature] = 0.0;
                frame[changed_feature + 1] = std::f32::consts::FRAC_1_SQRT_2;
            }
            frame
        })
        .collect()
}

fn changes(values: &[f64]) -> Vec<usize> {
    values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| (*value > 0.0).then_some(index))
        .collect()
}

#[test]
fn repeated_timbre_sections_produce_only_the_three_real_changes() {
    let values = novelty(&repeated_sections(160, 0), 2, &AtomicBool::new(false)).unwrap();
    assert_eq!(changes(&values), vec![40, 80, 120]);
}

#[test]
fn repeated_harmony_sections_produce_only_the_three_real_changes() {
    let values = novelty(&repeated_sections(160, 13), 2, &AtomicBool::new(false)).unwrap();
    assert_eq!(changes(&values), vec![40, 80, 120]);
}

#[test]
fn constant_descriptors_have_no_boundaries_for_any_cluster_count() {
    for groups in [2, 3, 6, 12] {
        let values = novelty(&vec![[0.125; 25]; 120], groups, &AtomicBool::new(false)).unwrap();
        assert!(values.iter().all(|value| *value == 0.0), "groups {groups}");
    }
}

#[test]
fn tiny_inputs_preserve_score_length_and_have_no_false_changes() {
    for length in 0..=4 {
        let values = novelty(&vec![[0.0; 25]; length], 6, &AtomicBool::new(false)).unwrap();
        assert_eq!(values, vec![0.0; length]);
    }
}

#[test]
fn more_requested_groups_than_distinct_short_input_bins_is_supported() {
    let mut features = [[0.0; 25]; 3];
    for (index, frame) in features.iter_mut().enumerate() {
        frame[index] = 0.5;
    }
    let values = novelty(&features, 12, &AtomicBool::new(false)).unwrap();
    assert_eq!(values, vec![0.0; 3]);
}

#[test]
fn invalid_group_counts_are_rejected_even_for_empty_input() {
    for groups in [0, 1, 13, usize::MAX] {
        assert!(novelty(&[], groups, &AtomicBool::new(false)).is_err());
    }
}

#[test]
fn nonfinite_features_are_rejected_before_the_graph_is_built() {
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut features = vec![[0.0; 25]; 10];
        features[8][24] = value;
        assert!(novelty(&features, 2, &AtomicBool::new(false)).is_err());
    }
}

#[test]
fn cancellation_precedes_validation_and_short_input_returns() {
    assert!(
        novelty(&[], 0, &AtomicBool::new(true))
            .unwrap_err()
            .contains("cancelled")
    );
}

#[test]
fn spectral_scores_are_deterministic() {
    let features = repeated_sections(160, 0);
    let cancel = AtomicBool::new(false);
    assert_eq!(
        novelty(&features, 2, &cancel).unwrap(),
        novelty(&features, 2, &cancel).unwrap()
    );
}

#[test]
fn maximum_recording_maps_coarsened_changes_to_original_bins() {
    let values = novelty(&repeated_sections(7200, 13), 2, &AtomicBool::new(false)).unwrap();
    assert_eq!(values.len(), 7200);
    assert_eq!(changes(&values), vec![1800, 3600, 5400]);
}

#[test]
fn changes_straddling_a_coarsened_bucket_stay_within_one_bucket() {
    let features = repeated_sections(721, 0);
    let values = novelty(&features, 2, &AtomicBool::new(false)).unwrap();
    let boundaries = changes(&values);
    assert_eq!(boundaries.len(), 3, "{boundaries:?}");
    for (actual, expected) in boundaries.into_iter().zip([180_usize, 360, 540]) {
        assert!(actual.abs_diff(expected) <= 3, "{actual} near {expected}");
    }
}

#[test]
fn fine_variation_averaged_out_of_the_graph_does_not_invent_sections() {
    let features: Vec<_> = (0..7200)
        .map(|index| {
            let mut frame = [0.0; 25];
            frame[index % 2] = std::f32::consts::FRAC_1_SQRT_2;
            frame[13] = std::f32::consts::FRAC_1_SQRT_2;
            frame
        })
        .collect();
    let values = novelty(&features, 2, &AtomicBool::new(false)).unwrap();
    assert!(changes(&values).is_empty());
}
