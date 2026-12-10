use super::*;

#[test]
fn asymmetric_filter_preserves_orientation_and_output_bounds() {
    let input = [1.0, 2.0, 4.0, 8.0];
    let filter = [2.0, -1.0, 3.0];
    let mut output = [-99.0; 4];
    correlate(&input, &filter, &mut output[1..3]);
    assert_eq!(output, [-99.0, 12.0, 24.0, -99.0]);
    let mut portable = [-99.0; 4];
    correlate_portable(&input, &filter, &mut portable[1..3]);
    assert_eq!(portable, output);
}

#[test]
fn smoothing_keeps_replicated_edges_and_partial_chunks() {
    let weights = [0.25, 0.5, 0.25];
    let cancel = AtomicBool::new(false);
    for n in [0, 1, 2, 3, 127, 128, 129, 255, 256, 257] {
        let values: Vec<_> = (0..n).map(|i| i as f64).collect();
        let result = smooth_values(&values, &weights, &cancel).unwrap();
        let features: Vec<_> = (0..n)
            .map(|i| {
                let mut frame = [0.0; FEATURE_COUNT];
                frame[0] = i as f32;
                frame[1] = 2.0;
                frame
            })
            .collect();
        let smoothed = smooth_features(&features, &weights, &cancel).unwrap();
        assert_eq!(result.len(), n);
        assert_eq!(smoothed.len(), n);
        for (i, (value, frame)) in result.iter().zip(&smoothed).enumerate() {
            // A three-tap average preserves the ramp except for its clamped ends.
            let expected = if n == 1 {
                0.0
            } else if i == 0 {
                0.25
            } else if i == n - 1 {
                i as f64 - 0.25
            } else {
                i as f64
            };
            assert_eq!(*value, expected, "scalar, length {n}, index {i}");
            assert_eq!(
                f64::from(frame[0]),
                expected,
                "feature, length {n}, index {i}"
            );
            assert_eq!(frame[1], 2.0);
            assert_eq!(&frame[2..], &[0.0; FEATURE_COUNT - 2]);
        }
    }
}

#[test]
fn checkerboard_keeps_incomplete_edges_zero_and_finishes_partial_chunks() {
    let cancel = AtomicBool::new(false);
    let kernel = [-0.5, 0.0, 0.5];
    for n in [0, 1, 2, 3, 31, 32, 33, 34, 65] {
        let features: Vec<_> = (0..n)
            .map(|i| {
                let mut frame = [0.0; FEATURE_COUNT];
                frame[0] = i as f32;
                frame[1] = 2.0 * i as f32;
                frame
            })
            .collect();
        let result = checkerboard(&features, &kernel, &cancel).unwrap();
        assert_eq!(result.len(), n);
        for (i, value) in result.iter().enumerate() {
            // The two feature contrasts are 1 and 2, hence squared norm 5.
            let expected = if i == 0 || i == n - 1 { 0.0 } else { 5.0 };
            assert_eq!(*value, expected, "length {n}, index {i}");
        }
    }
}

#[test]
fn cancellation_includes_short_checkerboards() {
    let cancel = AtomicBool::new(true);
    assert!(smooth_values(&[1.0; 129], &[0.25, 0.5, 0.25], &cancel).is_err());
    assert!(smooth_features(&[[1.0; FEATURE_COUNT]; 129], &[0.25, 0.5, 0.25], &cancel).is_err());
    for n in [0, 1, 2, 3, 65] {
        assert!(checkerboard(&vec![[1.0; FEATURE_COUNT]; n], &[-0.5, 0.0, 0.5], &cancel).is_err());
    }
}

#[test]
fn empty_correlation_accepts_no_input_samples() {
    correlate(&[], &[1.0], &mut []);
}

#[test]
#[should_panic]
fn mismatched_buffers_are_rejected_before_native_access() {
    correlate(&[1.0], &[1.0], &mut [0.0; 2]);
}
