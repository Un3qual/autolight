//! Bounded section correlations with a native macOS kernel.
use super::{FEATURE_COUNT, check_cancel};
use std::sync::atomic::AtomicBool;

pub(super) fn smooth_values(
    values: &[f64],
    weights: &[f64],
    cancel: &AtomicBool,
) -> Result<Vec<f64>, String> {
    let radius = weights.len() / 2;
    let mut result = vec![0.0; values.len()];
    for (chunk, output) in result.chunks_mut(128).enumerate() {
        check_cancel(cancel)?;
        let start = chunk * 128;
        let end = start + output.len();
        let first = start.max(radius).min(end);
        let last = end.min(values.len().saturating_sub(radius)).max(first);
        // Only the replicated edges need scalar clamping; interior chunks borrow
        // existing input and output storage without a padded working buffer.
        for i in (start..first).chain(last..end) {
            output[i - start] = weights
                .iter()
                .enumerate()
                .map(|(j, weight)| {
                    values[(i + j).saturating_sub(radius).min(values.len() - 1)] * weight
                })
                .sum();
        }
        if first < last {
            correlate(
                &values[first - radius..last + radius],
                weights,
                &mut output[first - start..last - start],
            );
        }
    }
    Ok(result)
}

pub(super) fn smooth_features(
    features: &[[f32; FEATURE_COUNT]],
    weights: &[f64],
    cancel: &AtomicBool,
) -> Result<Vec<[f32; FEATURE_COUNT]>, String> {
    let mut result = vec![[0.0; FEATURE_COUNT]; features.len()];
    if features.is_empty() {
        return Ok(result);
    }
    let radius = weights.len() / 2;
    let mut column = vec![0.0; 128 + 2 * radius];
    let mut output = [0.0; 128];
    for (chunk, frames) in result.chunks_mut(128).enumerate() {
        check_cancel(cancel)?;
        let start = chunk * 128;
        let n = frames.len();
        for feature in 0..FEATURE_COUNT {
            for (j, value) in column[..n + 2 * radius].iter_mut().enumerate() {
                *value = f64::from(
                    features[(start + j).saturating_sub(radius).min(features.len() - 1)][feature],
                );
            }
            correlate(&column[..n + 2 * radius], weights, &mut output[..n]);
            for (frame, value) in frames.iter_mut().zip(&output) {
                frame[feature] = *value as f32;
            }
        }
    }
    Ok(result)
}

pub(super) fn checkerboard(
    features: &[[f32; FEATURE_COUNT]],
    kernel: &[f64],
    cancel: &AtomicBool,
) -> Result<Vec<f64>, String> {
    check_cancel(cancel)?;
    let radius = kernel.len() / 2;
    let mut values = vec![0.0; features.len()];
    if features.len() <= 2 * radius {
        return Ok(values);
    }
    let mut column = vec![0.0; 32 + 2 * radius];
    let mut output = [0.0; 32];
    for (chunk, frames) in values[radius..features.len() - radius]
        .chunks_mut(32)
        .enumerate()
    {
        check_cancel(cancel)?;
        let start = chunk * 32;
        let n = frames.len();
        #[expect(
            clippy::needless_range_loop,
            reason = "Correlate columns of row-major features."
        )]
        for feature in 0..FEATURE_COUNT {
            for (j, value) in column[..n + 2 * radius].iter_mut().enumerate() {
                *value = f64::from(features[start + j][feature]);
            }
            correlate(&column[..n + 2 * radius], kernel, &mut output[..n]);
            for (value, contrast) in frames.iter_mut().zip(&output) {
                // Sum of squared feature contrasts equals kᵀ S k for the dot-product SSM.
                *value += contrast * contrast;
            }
        }
    }
    check_cancel(cancel)?;
    Ok(values)
}

#[cfg(target_os = "macos")]
#[link(name = "Accelerate", kind = "framework")]
unsafe extern "C" {
    fn vDSP_convD(
        input: *const f64,
        input_stride: isize,
        filter: *const f64,
        filter_stride: isize,
        output: *mut f64,
        output_stride: isize,
        count: usize,
        filter_count: usize,
    );
}

fn correlate(input: &[f64], filter: &[f64], output: &mut [f64]) {
    assert!(!filter.is_empty());
    assert_eq!(input.len(), output.len() + filter.len() - 1);
    if output.is_empty() {
        return;
    }
    #[cfg(target_os = "macos")]
    // SAFETY: checked lengths cover every unit-stride read/write. The exclusive
    // output borrow prevents aliasing with either input. Positive filter stride
    // computes correlation, matching our existing filter orientation.
    unsafe {
        vDSP_convD(
            input.as_ptr(),
            1,
            filter.as_ptr(),
            1,
            output.as_mut_ptr(),
            1,
            output.len(),
            filter.len(),
        );
    }
    #[cfg(not(target_os = "macos"))]
    correlate_portable(input, filter, output);
}

#[cfg(any(test, not(target_os = "macos")))]
fn correlate_portable(input: &[f64], filter: &[f64], output: &mut [f64]) {
    for (window, value) in input.windows(filter.len()).zip(output) {
        *value = window.iter().zip(filter).map(|(v, w)| v * w).sum();
    }
}

#[cfg(test)]
#[path = "../../tests/section_detection/correlation.rs"]
mod tests;
