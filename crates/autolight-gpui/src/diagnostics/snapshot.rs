use super::{capture::Snapshot, process};
use crate::app::workspace::Workspace;
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Default, Serialize)]
pub struct StemRetention {
    pub sets: usize,
    pub history_only_sets: usize,
    pub pcm_bytes: u64,
    pub history_only_pcm_bytes: u64,
    pub waveform_bytes: usize,
}

#[derive(Clone, Default, Serialize)]
pub struct LayerInfo {
    pub error: Option<String>,
    pub name: String,
    pub kind: String,
    pub input: String,
    pub settings: String,
    pub state: String,
    pub progress: Option<f32>,
}
#[derive(Clone, Default, Serialize)]
pub struct Resources {
    pub stems: StemRetention,
    pub process: process::Reading,
    pub waveform_bytes: usize,
    pub curve_sample_bytes: usize,
    pub waveform_detail_bytes: usize,
    pub spectral_bytes: usize,
    pub raster_bytes: usize,
    pub undo_steps: usize,
    pub redo_steps: usize,
}
#[derive(Serialize)]
pub struct Report {
    pub version: &'static str,
    pub os: &'static str,
    pub arch: &'static str,
    pub unix_ms: u128,
    pub capture: Snapshot,
    #[serde(flatten)]
    pub readings: Readings,
}
impl Report {
    pub fn new(readings: Readings, capture: Snapshot) -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION"),
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            unix_ms: unix_ms(),
            capture,
            readings,
        }
    }
}
#[derive(Clone, Default, Serialize)]
pub struct Readings {
    pub resources: Resources,
    pub audio: autolight_playback::Diagnostics,
    pub layers: Vec<LayerInfo>,
    pub listening: String,
    pub cache_counters: BTreeMap<String, usize>,
}
pub(super) fn collect(v: &Workspace, process: process::Reading, _cx: &gpui_kit::App) -> Readings {
    let mut waveforms = HashSet::new();
    let mut curves = HashSet::new();
    let mut waveform_bytes = 0;
    let mut curve_sample_bytes = 0;
    for layer in v.layers.records() {
        if let Some(s) = v.audio_source_ref(layer.id)
            && waveforms.insert(std::sync::Arc::as_ptr(&s.source) as usize)
        {
            waveform_bytes += waveform_bytes_for(&s.source);
        }
        let curve = v
            .layers
            .energy_result(&layer.id)
            .and_then(|s| s.output.as_ref().map(|o| &o.curve))
            .or_else(|| {
                v.layers
                    .onset_strength_result(&layer.id)
                    .and_then(|s| s.output.as_ref().map(|o| &o.curve))
            });
        if let Some(curve) = curve
            && curves.insert(std::sync::Arc::as_ptr(curve) as usize)
        {
            curve_sample_bytes += curve.values().len() * 4;
        }
    }
    let (spectral_bytes, raster_bytes) = v.spectrogram.borrow().retained_bytes();
    let (undo_steps, redo_steps) = v.history.step_counts();
    let stems = retained_stems(
        v.layers
            .stems_results()
            .map(|(_, s)| s)
            .filter_map(|s| s.set.as_deref()),
        v.history.stem_sets(),
        v.layers
            .records()
            .iter()
            .filter_map(|l| v.audio_source_ref(l.id).map(|s| &s.source)),
    );
    let layers = v
        .layers
        .records()
        .iter()
        .map(|l| {
            let id = l.id;
            let input = v.analysis_source_ref(id).map_or_else(
                |e| e,
                |(binding, source)| {
                    format!(
                        "{} · audio {} · revision {}",
                        binding
                            .parent
                            .map_or_else(|| "Original".into(), |p| v.layers.name(p)),
                        source.name,
                        binding.revision
                    )
                },
            );
            use crate::document::settings::Settings;
            let settings = match l.settings.effective() {
                Ok(Settings::Detector(s)) => s.description(),
                Ok(Settings::Descriptor(s)) => s.description(),
                Ok(Settings::Energy(s)) => s.description(),
                Ok(Settings::Sections(s)) => format!("{s:?}"),
                Ok(Settings::Eq(s)) => serde_json::to_string(&s).unwrap_or_default(),
                Ok(Settings::Separation(s)) => format!("{s:?}"),
                Ok(Settings::Stem(s)) => format!("{s:?}"),
                Ok(Settings::Beat { .. } | Settings::None) | Err(_) => String::new(),
            };
            let input = if id.kind() == crate::layers::LayerKind::RegionFilter {
                format!(
                    "{input} · Regions: {}",
                    v.layers
                        .detector(id)
                        .and_then(|e| e.region_source)
                        .map_or_else(|| "None".into(), |id| v.layers.name(id))
                )
            } else {
                input
            };
            let error = v
                .numeric_controls_for(id)
                .and_then(|controls| controls.error.clone())
                .or_else(|| v.job(id).and_then(|job| job.message.clone()))
                .or_else(|| v.spectrogram.borrow().error(id).map(str::to_owned));
            let ready = v.input_queries().display_ready(id);
            LayerInfo {
                error,
                name: v.layers.name(id),
                kind: id.kind().title().into(),
                input,
                settings,
                state: if v.layer_processing(id) {
                    "Processing"
                } else if v.input_stale(id) {
                    "Stale / unavailable"
                } else if !ready {
                    "Not analyzed"
                } else {
                    "Ready"
                }
                .into(),
                progress: v
                    .job(id)
                    .and_then(|j| j.progress())
                    .and_then(|p| p.percent()),
            }
        })
        .collect();
    let perf = v.perf.borrow();
    let (detail_hits, detail_misses, detail_evictions) = v.detail.borrow().counters.counts();
    let (raster_hits, raster_misses, raster_evictions) = v.spectrogram.borrow().counters.counts();
    Readings {
        resources: Resources {
            stems,
            process,
            waveform_bytes,
            curve_sample_bytes,
            waveform_detail_bytes: v.detail.borrow().retained_bytes(),
            spectral_bytes,
            raster_bytes,
            undo_steps,
            redo_steps,
        },
        audio: v.playback.diagnostics(),
        layers,
        listening: v
            .audition_layer
            .map_or_else(|| "Original".into(), |id| v.layers.name(id)),
        cache_counters: BTreeMap::from([
            ("Fine waveform hits".into(), detail_hits as usize),
            ("Fine waveform misses".into(), detail_misses as usize),
            ("Fine waveform evictions".into(), detail_evictions as usize),
            ("Desired spectrogram tile hits".into(), raster_hits as usize),
            (
                "Desired spectrogram tile misses".into(),
                raster_misses as usize,
            ),
            ("Spectrogram evictions".into(), raster_evictions as usize),
            ("Waveform peak builds".into(), perf.peak_builds),
            ("Spectral jobs".into(), perf.spectral_jobs),
            ("Pooled spectral requests".into(), perf.spectral_pool_jobs),
            ("Raster jobs".into(), perf.raster_jobs),
        ]),
    }
}

fn waveform_bytes_for(source: &autolight_audio::source::WaveformSource) -> usize {
    source
        .levels
        .iter()
        .map(|l| l.peaks.capacity() * std::mem::size_of::<autolight_audio::waveform::Peak>())
        .sum::<usize>()
        + source
            .features
            .iter()
            .map(|l| l.bins.capacity() * std::mem::size_of::<autolight_audio::frequency::BandBin>())
            .sum::<usize>()
}
fn retained_stems<'a>(
    live: impl Iterator<Item = &'a Arc<crate::processing::stem_separation::StemSet>>,
    history: impl Iterator<Item = &'a Arc<crate::processing::stem_separation::StemSet>>,
    live_sources: impl Iterator<Item = &'a Arc<autolight_audio::source::WaveformSource>>,
) -> StemRetention {
    let mut result = StemRetention::default();
    let mut live_pcm: HashSet<_> = live_sources.map(|s| Arc::as_ptr(s.pcm())).collect();
    let (mut sets, mut pcm, mut waveforms) = (HashSet::new(), HashSet::new(), HashSet::new());
    // Visit live ownership first, so history-only bytes exclude anything still used by a layer.
    for (set, history_only) in live.map(|s| (s, false)).chain(history.map(|s| (s, true))) {
        if !sets.insert(Arc::as_ptr(set)) {
            continue;
        }
        result.sets += 1;
        result.history_only_sets += usize::from(history_only);
        for source in set.retained_sources() {
            let key = Arc::as_ptr(source.pcm());
            if !history_only {
                live_pcm.insert(key);
            }
            if pcm.insert(key) {
                let bytes = source.frames * u64::from(source.channels) * 4;
                result.pcm_bytes += bytes;
                if history_only && !live_pcm.contains(&key) {
                    result.history_only_pcm_bytes += bytes;
                }
            }
            if waveforms.insert(Arc::as_ptr(source)) {
                result.waveform_bytes += waveform_bytes_for(source);
            }
        }
    }
    result
}

pub(super) fn unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

#[cfg(test)]
#[path = "../tests/diagnostics/diagnostics_retention.rs"]
mod retention_tests;
