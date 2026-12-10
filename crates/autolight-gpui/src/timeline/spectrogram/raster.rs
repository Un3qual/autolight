use super::{DisplaySettings, FLOOR, FrequencyScale, Settings, SpectralKey, SpectralTile, palette};
use gpui_kit::RenderImage;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RasterKey {
    pub spectral: SpectralKey,
    pub display: DisplaySettings,
    pub height: u32,
    pub scale_bits: u32,
}
pub struct RasterTile {
    pub key: RasterKey,
    pub image: Arc<RenderImage>,
    pub bytes: usize,
}

pub fn frequency_at(d: DisplaySettings, fraction_from_bottom: f64) -> f64 {
    let min = d.min_millihz as f64 / 1000.0;
    let max = d.max_millihz as f64 / 1000.0;
    let x = fraction_from_bottom.clamp(0.0, 1.0);
    match d.scale {
        FrequencyScale::Linear => min + (max - min) * x,
        FrequencyScale::Logarithmic => min * (max / min).powf(x),
    }
}
pub fn render(
    tile: &SpectralTile,
    key: RasterKey,
    sample_rate: u32,
    cancel: &AtomicBool,
) -> Result<RasterTile, String> {
    let data = &tile.data;
    if key.spectral != tile.key
        || key.spectral.tile_key() != data.key
        || key.height == 0
        || key.height > 4096
        || data.columns == 0
        || data.columns > 256
        || data.bins != usize::from(key.spectral.compute.fft_size) / 2 + 1
        || data.powers.len() != data.columns * data.bins
        || sample_rate == 0
    {
        return Err("Invalid spectrogram raster dimensions".into());
    }
    let d = Settings {
        compute: key.spectral.compute,
        display: key.display,
    }
    .resolved(sample_rate, 1)
    .display;
    let spacing = f64::from(sample_rate) / f64::from(key.spectral.compute.fft_size);
    let bytes = data.columns * key.height as usize * 4;
    let mut pixels = vec![0_u8; bytes];
    for y in 0..key.height as usize {
        if cancel.load(Ordering::Relaxed) {
            return Err("Spectrogram canceled".into());
        }
        let hi = frequency_at(d, 1.0 - y as f64 / f64::from(key.height)) / spacing;
        let lo = frequency_at(d, 1.0 - (y + 1) as f64 / f64::from(key.height)) / spacing;
        let first = (lo.ceil() as usize).min(data.bins - 1);
        let last = (hi.floor() as usize).min(data.bins - 1);
        let position = lo.midpoint(hi).clamp(0.0, (data.bins - 1) as f64);
        for x in 0..data.columns {
            let power = if hi - lo >= 1.0 && first <= last {
                (first..=last).fold(FLOOR, |p, bin| p.max(data.power(x, bin)))
            } else {
                let lower = position.floor() as usize;
                let upper = (lower + 1).min(data.bins - 1);
                let t = position - lower as f64;
                (f64::from(data.power(x, lower)) * (1.0 - t) + f64::from(data.power(x, upper)) * t)
                    as f32
            };
            let db = 10.0 * power.max(FLOOR).log10() + f32::from(d.gain_db);
            let intensity = ((db + f32::from(d.range_db)) / f32::from(d.range_db)).clamp(0.0, 1.0);
            let offset = (y * data.columns + x) * 4;
            pixels[offset..offset + 4].copy_from_slice(&palette::color(d.palette, intensity));
        }
    }
    let image = image::RgbaImage::from_raw(data.columns as u32, key.height, pixels)
        .ok_or("Invalid spectrogram image")?;
    Ok(RasterTile {
        key,
        bytes,
        image: Arc::new(RenderImage::new(vec![image::Frame::new(image)])),
    })
}
pub fn frequency_labels(d: DisplaySettings, height: f32) -> Vec<(f32, String)> {
    if !height.is_finite() || height < 28.0 {
        return Vec::new();
    }
    let min = d.min_millihz as f64 / 1000.0;
    let max = d.max_millihz as f64 / 1000.0;
    let mut candidates = Vec::new();
    if d.scale == FrequencyScale::Logarithmic {
        for exponent in -3..=10 {
            for factor in [1.0, 2.0, 5.0] {
                let f = factor * 10.0_f64.powi(exponent);
                if f > min && f < max {
                    candidates.push(f);
                }
            }
        }
    } else {
        let target = (max - min) / (f64::from(height) / 32.0).max(1.0);
        let magnitude = 10.0_f64.powf(target.max(1e-6).log10().floor());
        let step = [1.0, 2.0, 5.0, 10.0]
            .into_iter()
            .find(|s| s * magnitude >= target)
            .unwrap_or(10.0)
            * magnitude;
        let first = (min / step).ceil() * step;
        for i in 0..32 {
            let f = first + i as f64 * step;
            if f >= min && f <= max {
                candidates.push(f);
            }
        }
    }
    let mut labels: Vec<(f32, String)> = candidates
        .into_iter()
        .filter_map(|f| {
            let ratio = match d.scale {
                FrequencyScale::Linear => (f - min) / (max - min),
                FrequencyScale::Logarithmic => (f / min).ln() / (max / min).ln(),
            };
            let y = (f64::from(height) * (1.0 - ratio)) as f32 - 5.0;
            if y < 4.0 || y > height - 12.0 {
                return None;
            }
            let label = if f >= 1000.0 {
                format!("{}k", f / 1000.0)
            } else {
                format!("{f:.1}")
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_owned()
            };
            Some((y, label))
        })
        .collect();
    labels.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut previous = -14.0;
    labels.retain(|(y, _)| {
        if *y - previous >= 14.0 {
            previous = *y;
            true
        } else {
            false
        }
    });
    labels
}

#[cfg(test)]
#[path = "../../tests/timeline/spectrogram_raster.rs"]
mod tests;
