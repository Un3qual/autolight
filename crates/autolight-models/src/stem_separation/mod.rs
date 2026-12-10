//! Curated music separators returning named PCM aligned with their immediate input.
mod adapter;
mod catalog;
mod native;
mod pcm;
mod resources;
pub use resources::artifact_digest;
mod operations;
pub use operations::{CompletedOperation, OperationRequest, Operations, Work};
mod spectral;
mod stream;
mod telemetry;
use autolight_audio::{job_progress::JobProgress, source::WaveformSource};
pub use catalog::{ADAPTER_VERSION, Model, Settings, Stem};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};
pub use telemetry::{RequestKind, TimingSnapshot, Trace};

#[derive(Debug)]
pub struct StemAudio {
    pub id: &'static str,
    pub source: Arc<WaveformSource>,
}
#[derive(Debug)]
pub struct StemSet {
    pub model: Model,
    pub runtime: &'static str,
    pub stems: Vec<StemAudio>,
    instrumental: OnceLock<Arc<WaveformSource>>,
    mix_lock: Mutex<()>,
}
impl StemSet {
    /// Borrowed cache contents, including an already prepared instrumental mix; performs no I/O.
    pub fn retained_sources(&self) -> impl Iterator<Item = &Arc<WaveformSource>> {
        self.stems
            .iter()
            .map(|s| &s.source)
            .chain(self.instrumental.get())
    }
    pub fn new(model: Model, runtime: &'static str, stems: Vec<StemAudio>) -> Self {
        Self {
            model,
            runtime,
            stems,
            instrumental: OnceLock::new(),
            mix_lock: Mutex::new(()),
        }
    }
    /// Returns prepared audio without doing I/O or starting inference.
    pub fn source(&self, id: &str) -> Option<Arc<WaveformSource>> {
        if id == "instrumental" {
            self.instrumental.get().cloned()
        } else {
            self.stems
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.source.clone())
        }
    }
    /// Lazily prepares the non-vocal mix. Call on a worker, never the UI thread.
    pub fn prepare_source(
        &self,
        id: &str,
        cancel: &AtomicBool,
        progress: &JobProgress,
    ) -> Result<Arc<WaveformSource>, String> {
        let checkpoint = || {
            if cancel.load(Ordering::Relaxed) {
                Err("Stem mix cancelled".to_owned())
            } else {
                Ok(())
            }
        };
        checkpoint()?;
        if id != "instrumental" {
            return self
                .source(id)
                .ok_or_else(|| "Selected stem unavailable in model output".into());
        }
        progress.report(0, 1);
        // A shared stem set owns one derived mix; concurrent layers reuse it.
        let _guard = loop {
            match self.mix_lock.try_lock() {
                Ok(lock) => break lock,
                Err(std::sync::TryLockError::Poisoned(_)) => {
                    return Err("Stem mix cache unavailable".into());
                }
                Err(std::sync::TryLockError::WouldBlock) => {
                    checkpoint()?;
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        };
        checkpoint()?;
        if let Some(source) = self.instrumental.get() {
            progress.report(1, 1);
            return Ok(source.clone());
        }
        let inputs = self
            .stems
            .iter()
            .filter(|s| s.id != "vocals")
            .map(|s| s.source.as_ref())
            .collect::<Vec<_>>();
        let output = pcm::mix(&inputs, checkpoint, progress)?;
        Ok(self.instrumental.get_or_init(|| output).clone())
    }
}
static INFERENCE: Mutex<()> = Mutex::new(());

/// Runs a separator on the calling worker and returns aligned, named PCM.
/// Uses the configured resource lookup and checks the pinned artifact hashes.
pub fn separate(
    source: &WaveformSource,
    model: Model,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<Arc<StemSet>, String> {
    separate_with(
        source,
        model,
        || {
            if cancel.load(Ordering::Relaxed) {
                Err("Stem separation cancelled".into())
            } else {
                Ok(())
            }
        },
        progress,
        None,
    )
}
/// Physical separation with a caller-owned cancellation checkpoint and optional diagnostics.
/// Shared admissions pass their worker ticket's checkpoint/progress here; this
/// call does not spawn a worker or change the lifetime of the admission registry.
pub fn separate_with(
    source: &WaveformSource,
    model: Model,
    checkpoint: impl Fn() -> Result<(), String>,
    progress: &JobProgress,
    trace: Option<&Trace>,
) -> Result<Arc<StemSet>, String> {
    autolight_audio::validate_channels(usize::from(source.channels))?;
    if !autolight_audio::source::float32_wav_size_supported(
        source.frames,
        usize::from(source.channels),
    ) {
        return Err("Audio is too large for a float32 WAV, or has no complete frames".into());
    }
    checkpoint()?;
    progress.indeterminate();
    let _permit = Trace::measure(trace, telemetry::QUEUE, || -> Result<_, String> {
        loop {
            match INFERENCE.try_lock() {
                Ok(lock) => break Ok(lock),
                Err(std::sync::TryLockError::Poisoned(error)) => break Ok(error.into_inner()),
                Err(std::sync::TryLockError::WouldBlock) => {
                    checkpoint()?;
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        }
    })?;
    checkpoint()?;
    let root = adapter::resource_root();
    let mut adapter = adapter::Adapter::load(model, &root, &checkpoint, trace)?;
    if let Some(trace) = trace {
        trace.runtime(adapter.runtime());
    }
    let mut prepared = Trace::measure(trace, "Preparation", || {
        pcm::prepare_input(source, model, &checkpoint)
    })?;
    let model_frames = prepared.frames;
    let (mean, std) = (prepared.mean, prepared.std);
    let direct = source.sample_rate == 44100 && source.channels == 2;
    let mut writers = model
        .stems()
        .iter()
        .map(|_| {
            if direct {
                pcm::PcmWriter::new(44100, 2)
            } else {
                pcm::PcmWriter::raw(44100, 2)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let total_chunks = 1 + model_frames
        .saturating_sub(model.chunk() as u64)
        .div_ceil((model.chunk() - model.chunk() / 4) as u64);
    let mut chunks = 0;
    progress.report(0, total_chunks);
    if let Some(trace) = trace {
        trace.chunks(0, total_chunks);
    }
    Trace::measure(trace, "Chunks", || {
        stream::process_chunks(
            &mut prepared.reader,
            model_frames,
            model.chunk(),
            model.chunk() / 4,
            &checkpoint,
            |chunk, valid, stems| adapter.infer(chunk, valid, mean, std, stems),
            |stems| {
                for (writer, stem) in writers.iter_mut().zip(stems) {
                    writer.write(stem)?;
                }
                chunks += 1;
                if let Some(trace) = trace {
                    trace.chunks(chunks, total_chunks);
                }
                progress.report(chunks, total_chunks);
                Ok(())
            },
        )
    })?;
    prepared.validate(source)?;
    let runtime = adapter.runtime();
    drop(adapter);
    drop(_permit);
    progress.indeterminate();
    let result = Trace::measure(trace, "Finalization", || {
        let mut stems = Vec::new();
        for (definition, writer) in model.stems().iter().zip(writers) {
            checkpoint()?;
            let audio = if direct {
                writer.finish(source, model_frames)?
            } else {
                let separated = writer.finish_pcm(model_frames)?;
                let mut reader = separated.open_pcm(44100, 2, model_frames)?;
                let mut final_audio = pcm::PcmWriter::new(source.sample_rate, source.channels)?;
                pcm::resample(
                    &mut reader,
                    model_frames,
                    source.sample_rate,
                    source.channels,
                    source.frames,
                    &checkpoint,
                    |block| final_audio.write(block),
                )?;
                separated.validate(reader.into_inner().get_ref())?;
                final_audio.finish(source, source.frames)?
            };
            stems.push(StemAudio {
                id: definition.id,
                source: audio,
            });
        }
        checkpoint()?;
        source.open_audio()?;
        Ok(Arc::new(StemSet::new(model, runtime, stems)))
    });
    if result.is_ok() {
        progress.report(1, 1);
        if let Some(trace) = trace {
            trace.finish();
        }
    }
    result
}
#[cfg(test)]
#[path = "../tests/stem_separation/instrumental.rs"]
mod instrumental_tests;
#[cfg(test)]
#[path = "../tests/stem_separation/native.rs"]
mod native_tests;
#[cfg(test)]
#[path = "../tests/stem_separation/pcm.rs"]
mod pcm_tests;
