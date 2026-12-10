use autolight_audio::pcm::{PcmReader, read_samples};
use std::io::{Read, Seek};

/// Keeps only one chunk plus its overlap; predictions and emitted PCM are interleaved stereo.
pub(super) fn process_chunks<R: Read + Seek>(
    reader: &mut PcmReader<R>,
    frames: u64,
    chunk: usize,
    overlap: usize,
    checkpoint: impl Fn() -> Result<(), String>,
    mut infer: impl FnMut(&[f32], usize, &mut Vec<Vec<f32>>) -> Result<(), String>,
    mut emit: impl FnMut(&[Vec<f32>]) -> Result<(), String>,
) -> Result<(), String> {
    if frames == 0 || overlap == 0 || overlap * 2 > chunk || reader.spec().channels != 2 {
        return Err("Invalid separation chunk domain".into());
    }
    let step = chunk - overlap;
    let mut input = vec![0.0; chunk * 2];
    let mut sums: Vec<Vec<f32>> = Vec::new();
    let mut prediction = Vec::new();
    let mut weights = vec![0.0; chunk];
    let mut start = 0;
    loop {
        checkpoint()?;
        if start == 0 {
            reader
                .seek(0)
                .map_err(|e| format!("Cannot seek stem input: {e}"))?;
        }
        let valid = (frames - start).min(chunk as u64) as usize;
        // Only a full nonfinal chunk advances, leaving a complete validated overlap.
        let retained = if start == 0 { 0 } else { overlap };
        input[retained * 2..].fill(0.0);
        let mut index = retained * 2;
        read_samples(reader, (valid - retained) as u64 * 2, |v| {
            input[index] = v;
            index += 1;
        })?;
        infer(&input, valid, &mut prediction)?;
        if prediction.is_empty()
            || prediction
                .iter()
                .any(|s| s.len() != chunk * 2 || s.iter().any(|v| !v.is_finite()))
        {
            return Err("Stem model returned invalid audio".into());
        }
        if sums.is_empty() {
            sums = vec![vec![0.0; chunk * 2]; prediction.len()];
        }
        if prediction.len() != sums.len() {
            return Err("Stem model output count changed".into());
        }
        checkpoint()?;
        let last = start + chunk as u64 >= frames;
        for (frame, weight) in weights.iter_mut().enumerate().take(valid) {
            let fade_in = if start != 0 {
                ((frame + 1) as f32 / (overlap + 1) as f32).min(1.0)
            } else {
                1.0
            };
            let fade_out = if !last {
                ((chunk - frame) as f32 / (overlap + 1) as f32).min(1.0)
            } else {
                1.0
            };
            let w = fade_in.min(fade_out);
            *weight += w;
            for (sum, stem) in sums.iter_mut().zip(&prediction) {
                for channel in 0..2 {
                    sum[frame * 2 + channel] += stem[frame * 2 + channel] * w;
                }
            }
        }
        let written = if last { valid } else { step };
        // Inference replaces every sample, so its output can also hold emitted PCM.
        for (sum, block) in sums.iter().zip(&mut prediction) {
            for (i, sample) in block.iter_mut().enumerate().take(written * 2) {
                *sample = sum[i] / weights[i / 2];
            }
            block.truncate(written * 2);
        }
        emit(&prediction)?;
        if last {
            break;
        }
        for stem in &mut prediction {
            stem.resize(chunk * 2, 0.0);
        }
        for sum in &mut sums {
            sum.copy_within(step * 2.., 0);
            sum[overlap * 2..].fill(0.0);
        }
        weights.copy_within(step.., 0);
        weights[overlap..].fill(0.0);
        input.copy_within(step * 2.., 0);
        start += step as u64;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/stem_separation/stream.rs"]
mod tests;
