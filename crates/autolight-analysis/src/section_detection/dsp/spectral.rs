//! Recurrence graph and normalized-Laplacian clustering for section boundaries.
use super::{FEATURE_COUNT, check_cancel};
use nalgebra::{DMatrix, linalg::SymmetricEigen};
use std::sync::atomic::AtomicBool;

const MAX_GRAPH_NODES: usize = 300;

/// Returns scores at changes between median-filtered spectral cluster labels.
///
/// Inputs are the cached, smoothed and block-normalized timbre/chroma descriptors.
/// Above 300 bins, consecutive bins are averaged into 300 approximately equal
/// buckets. A change maps to the first original bin in the new bucket. At the
/// 7,200-bin recording limit each bucket spans 12 seconds, and the five-label
/// median filter therefore spans 60 seconds. This bounded approximation does
/// not reproduce the uncoarsened Python comparison's scores or boundaries.
///
/// The dense graph and uncancellable eigensolver never exceed 300 nodes; all
/// surrounding work checks cancellation, including immediately after the solve.
pub(super) fn novelty(
    features: &[[f32; FEATURE_COUNT]],
    groups: usize,
    cancel: &AtomicBool,
) -> Result<Vec<f64>, String> {
    check_cancel(cancel)?;
    let mut varying = false;
    for (index, frame) in features.iter().enumerate() {
        if index % 128 == 0 {
            check_cancel(cancel)?;
        }
        if frame.iter().any(|value| !value.is_finite()) {
            return Err("Section descriptors contain non-finite values.".into());
        }
        if index > 0 && *frame != features[0] {
            varying = true;
        }
    }
    let mut values = vec![0.0; features.len()];
    if !varying || features.len() < 3 {
        check_cancel(cancel)?;
        return Ok(values);
    }
    let nodes = coarsen(features, cancel)?;
    if nodes.iter().all(|node| *node == nodes[0]) {
        check_cancel(cancel)?;
        return Ok(values);
    }
    let node_count = nodes.len();
    let groups = groups.min(node_count);
    let embedding = spectral_embedding(&nodes, groups, cancel)?;
    let labels = median_labels(&cluster(&embedding, groups, cancel)?, cancel)?;
    for index in 1..node_count {
        check_cancel(cancel)?;
        if labels[index] != labels[index - 1] {
            let original = index * features.len() / node_count;
            values[original] = 1.0 - similarity(&nodes[index - 1], &nodes[index]) + 0.1;
        }
    }
    check_cancel(cancel)?;
    Ok(values)
}

fn spectral_embedding(
    nodes: &[[f64; FEATURE_COUNT]],
    groups: usize,
    cancel: &AtomicBool,
) -> Result<DMatrix<f64>, String> {
    let node_count = nodes.len();
    let laplacian = normalized_laplacian(nodes, cancel)?;
    check_cancel(cancel)?;
    let decomposition = SymmetricEigen::try_new(laplacian, 1e-12, node_count * 100);
    check_cancel(cancel)?;
    let decomposition =
        decomposition.ok_or_else(|| "Spectral section clustering did not converge.".to_string())?;
    if decomposition
        .eigenvalues
        .iter()
        .any(|value| !value.is_finite())
        || decomposition
            .eigenvectors
            .iter()
            .any(|value| !value.is_finite())
    {
        return Err("Spectral section clustering produced invalid values.".into());
    }
    let mut eigen_order: Vec<_> = (0..node_count).collect();
    eigen_order.sort_unstable_by(|a, b| {
        decomposition.eigenvalues[*a]
            .total_cmp(&decomposition.eigenvalues[*b])
            .then(a.cmp(b))
    });
    let mut embedding = DMatrix::zeros(node_count, groups);
    for row in 0..node_count {
        check_cancel(cancel)?;
        let norm = eigen_order[..groups]
            .iter()
            .map(|column| decomposition.eigenvectors[(row, *column)].powi(2))
            .sum::<f64>()
            .sqrt()
            .max(1e-9);
        for (column, source) in eigen_order[..groups].iter().enumerate() {
            embedding[(row, column)] = decomposition.eigenvectors[(row, *source)] / norm;
        }
    }
    Ok(embedding)
}

fn coarsen(
    features: &[[f32; FEATURE_COUNT]],
    cancel: &AtomicBool,
) -> Result<Vec<[f64; FEATURE_COUNT]>, String> {
    let count = features.len().min(MAX_GRAPH_NODES);
    let mut nodes = Vec::with_capacity(count);
    for node in 0..count {
        check_cancel(cancel)?;
        let start = node * features.len() / count;
        let end = (node + 1) * features.len() / count;
        let mut average = [0.0; FEATURE_COUNT];
        for frame in &features[start..end] {
            for (sum, value) in average.iter_mut().zip(frame) {
                *sum += f64::from(*value) / (end - start) as f64;
            }
        }
        nodes.push(average);
    }
    Ok(nodes)
}

fn similarity(left: &[f64; FEATURE_COUNT], right: &[f64; FEATURE_COUNT]) -> f64 {
    left.iter()
        .zip(right)
        .map(|(left, right)| left * right)
        .sum::<f64>()
        .max(0.0)
}

fn normalized_laplacian(
    nodes: &[[f64; FEATURE_COUNT]],
    cancel: &AtomicBool,
) -> Result<DMatrix<f64>, String> {
    let count = nodes.len();
    let mut matrix = DMatrix::zeros(count, count);
    for row in 0..count {
        check_cancel(cancel)?;
        for column in 0..row {
            let value = similarity(&nodes[row], &nodes[column]);
            matrix[(row, column)] = value;
            matrix[(column, row)] = value;
        }
    }
    let neighbors = count.isqrt().max(5).min(count);
    let mut thresholds = Vec::with_capacity(count);
    let mut scores = vec![0.0_f64; count];
    for row in 0..count {
        check_cancel(cancel)?;
        for (column, score) in scores.iter_mut().enumerate() {
            *score = matrix[(row, column)];
        }
        let (_, threshold, _) = scores.select_nth_unstable_by(count - neighbors, f64::total_cmp);
        thresholds.push(*threshold);
    }
    for row in 0..count {
        check_cancel(cancel)?;
        for column in 0..row {
            let value = matrix[(row, column)];
            let retained = if value >= thresholds[row] || value >= thresholds[column] {
                value
            } else {
                0.0
            };
            let affinity = if row == column + 1 {
                retained.max(0.5)
            } else {
                retained
            };
            matrix[(row, column)] = affinity;
            matrix[(column, row)] = affinity;
        }
    }
    let mut degrees = Vec::with_capacity(count);
    for row in 0..count {
        check_cancel(cancel)?;
        degrees.push(matrix.row(row).iter().sum::<f64>().max(1e-9));
    }
    for row in 0..count {
        check_cancel(cancel)?;
        for column in 0..count {
            matrix[(row, column)] = if row == column {
                1.0
            } else {
                -matrix[(row, column)] / (degrees[row] * degrees[column]).sqrt()
            };
        }
    }
    Ok(matrix)
}

fn cluster(
    embedding: &DMatrix<f64>,
    groups: usize,
    cancel: &AtomicBool,
) -> Result<Vec<usize>, String> {
    let count = embedding.nrows();
    let mut centers = DMatrix::zeros(groups, groups);
    for group in 0..groups {
        let source = group * (count - 1) / (groups - 1);
        centers.row_mut(group).copy_from(&embedding.row(source));
    }
    let mut labels = vec![0; count];
    for _ in 0..50 {
        check_cancel(cancel)?;
        let mut updated = DMatrix::zeros(groups, groups);
        let mut counts = vec![0; groups];
        for row in 0..count {
            check_cancel(cancel)?;
            let best = (0..groups)
                .map(|group| {
                    let distance = (0..groups)
                        .map(|column| (embedding[(row, column)] - centers[(group, column)]).powi(2))
                        .sum::<f64>();
                    (group, distance)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(0, |(group, _)| group);
            labels[row] = best;
            counts[best] += 1;
            for column in 0..groups {
                updated[(best, column)] += embedding[(row, column)];
            }
        }
        let mut converged = true;
        for group in 0..groups {
            for column in 0..groups {
                let value = if counts[group] > 0 {
                    updated[(group, column)] / counts[group] as f64
                } else {
                    centers[(group, column)]
                };
                if (value - centers[(group, column)]).abs()
                    > 1e-8 + 1e-5 * centers[(group, column)].abs()
                {
                    converged = false;
                }
                updated[(group, column)] = value;
            }
        }
        if converged {
            break;
        }
        centers = updated;
    }
    Ok(labels)
}

fn median_labels(labels: &[usize], cancel: &AtomicBool) -> Result<Vec<usize>, String> {
    let mut filtered = Vec::with_capacity(labels.len());
    for index in 0..labels.len() {
        check_cancel(cancel)?;
        let mut window = [0; 5];
        for (offset, value) in window.iter_mut().enumerate() {
            let source = index as isize + offset as isize - 2;
            let source = if source < 0 {
                (-source - 1) as usize
            } else if source >= labels.len() as isize {
                (2 * labels.len() as isize - source - 1) as usize
            } else {
                source as usize
            };
            *value = labels[source];
        }
        window.sort_unstable();
        filtered.push(window[2]);
    }
    Ok(filtered)
}

#[cfg(test)]
#[path = "../../tests/section_detection/spectral.rs"]
mod tests;
