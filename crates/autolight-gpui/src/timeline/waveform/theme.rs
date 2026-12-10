use autolight_audio::waveform::Peak;

pub struct WaveformFeatures {
    pub amplitude: Peak,
    pub rms: f32,
    pub band_energy: [f32; 3],
    pub band_peaks: [f32; 3],
}
#[derive(Clone, Copy, Debug)]
pub struct Span {
    pub from: f32,
    pub to: f32,
    pub color: u32,
}
pub struct LegendEntry {
    pub label: &'static str,
    pub color: u32,
}
pub struct WaveformTheme {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub legend: &'static [LegendEntry],
    pub map: fn(&WaveformFeatures, &mut Vec<Span>),
}
impl WaveformTheme {
    pub fn spans(&self, features: &WaveformFeatures, out: &mut Vec<Span>) {
        out.clear();
        (self.map)(features, out);
    }
}
pub static THEMES: &[WaveformTheme] = &[
    WaveformTheme {
        id: "blue",
        name: "Blue",
        description: "Intensity from deep blue to pale blue",
        legend: &[
            LegendEntry {
                label: "Quiet",
                color: 0x3979c9,
            },
            LegendEntry {
                label: "Strong",
                color: 0xc7eaff,
            },
        ],
        map: blue,
    },
    WaveformTheme {
        id: "rgb",
        name: "RGB",
        description: "Frequency colors blend together",
        legend: &[
            LegendEntry {
                label: "Low",
                color: 0xff0000,
            },
            LegendEntry {
                label: "Mid",
                color: 0x00ff00,
            },
            LegendEntry {
                label: "High",
                color: 0x0000ff,
            },
        ],
        map: rgb,
    },
    WaveformTheme {
        id: "3-band",
        name: "3 Band",
        description: "Separate low, mid and high contributions",
        legend: &[
            LegendEntry {
                label: "Low",
                color: 0x599dff,
            },
            LegendEntry {
                label: "Mid",
                color: 0xffbd55,
            },
            LegendEntry {
                label: "High",
                color: 0xeef1f6,
            },
        ],
        map: three_band,
    },
];
pub fn by_id(id: &str) -> Option<&'static WaveformTheme> {
    THEMES.iter().find(|theme| theme.id == id)
}

/// The renderer consumes this same geometry for every mapping, including future themes.
pub fn span_bounds(span: Span, top: f32, height: f32) -> Option<(f32, f32)> {
    if !span.from.is_finite() || !span.to.is_finite() {
        return None;
    }
    let from = span.from.clamp(0.0, 1.0);
    let to = span.to.clamp(0.0, 1.0);
    (to > from).then_some((top + height * from, height * (to - from)))
}
fn blue(f: &WaveformFeatures, out: &mut Vec<Span>) {
    let peak = f.amplitude.max.abs().max(f.amplitude.min.abs());
    let band_peak = f.band_peaks.into_iter().fold(0.0_f32, f32::max);
    let intensity = f
        .rms
        .max(peak * 0.25)
        .max(band_peak * 0.25)
        .clamp(0.0, 1.0)
        .sqrt();
    let channel = |a: f32, b: f32| (a + (b - a) * intensity).round() as u32;
    let color = (channel(57.0, 199.0) << 16) | (channel(121.0, 234.0) << 8) | channel(201.0, 255.0);
    out.push(Span {
        from: 0.0,
        to: 1.0,
        color,
    });
}
fn strengths(f: &WaveformFeatures) -> [f64; 3] {
    f.band_energy.map(|v| f64::from(v.max(0.0)).sqrt())
}
fn rgb(f: &WaveformFeatures, out: &mut Vec<Span>) {
    let values = strengths(f);
    let max = values.into_iter().fold(0.0_f64, f64::max);
    let color = if max > 0.0 {
        let [r, g, b] = values.map(|v| (255.0 * v / max).round() as u32);
        (r << 16) | (g << 8) | b
    } else {
        0x707078
    };
    out.push(Span {
        from: 0.0,
        to: 1.0,
        color,
    });
}
fn three_band(f: &WaveformFeatures, out: &mut Vec<Span>) {
    let values = strengths(f);
    let sum: f64 = values.iter().sum();
    if sum == 0.0 {
        out.push(Span {
            from: 0.0,
            to: 1.0,
            color: 0x707078,
        });
        return;
    }
    let low = (values[0] / sum) as f32;
    let high = (values[2] / sum) as f32;
    let edges = [
        0.0,
        high / 2.0,
        (1.0 - low) / 2.0,
        1.0_f32.midpoint(low),
        1.0 - high / 2.0,
        1.0,
    ];
    for (pair, color) in edges
        .windows(2)
        .zip([0xeef1f6, 0xffbd55, 0x599dff, 0xffbd55, 0xeef1f6])
    {
        if pair[1] > pair[0] {
            out.push(Span {
                from: pair[0],
                to: pair[1],
                color,
            });
        }
    }
}

#[cfg(test)]
#[path = "../../tests/timeline/waveform/theme.rs"]
mod tests;

/// Resolve an authored ID once per renderer/UI entry, never once per waveform sample.
pub fn resolve(id: &str) -> &'static WaveformTheme {
    by_id(id).unwrap_or(&THEMES[0])
}
