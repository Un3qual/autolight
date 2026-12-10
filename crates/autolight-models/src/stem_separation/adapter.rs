use super::{Trace, catalog::Model, native::CoreMl, spectral::Transform};
use rten::{RunOptions, ThreadPool, ValueView};
use rten_tensor::Layout;
use std::{
    borrow::Cow,
    path::{Path, PathBuf},
    sync::Arc,
};

enum Runtime {
    CoreMl(CoreMl),
    Rten(Box<rten::Model>, Arc<ThreadPool>),
}
pub(super) struct Adapter {
    transform: Transform,
    runtime: Runtime,
    normalized: Vec<f32>,
    spectrum: Vec<f32>,
    predicted: Vec<f32>,
    time: Vec<f32>,
}
impl Adapter {
    pub fn load(
        model: Model,
        root: &Path,
        checkpoint: &dyn Fn() -> Result<(), String>,
        trace: Option<&Trace>,
    ) -> Result<Self, String> {
        checkpoint()?;
        let coreml = root.join(format!("{}.mlpackage", model.file()));
        let onnx = root.join(format!("{}.onnx", model.file()));
        let runtime = if cfg!(target_os = "macos") && coreml.exists() {
            Trace::measure(trace, "Resources", || {
                super::resources::validate(model, root, true, checkpoint)
            })?;
            Runtime::CoreMl(Trace::measure(trace, "Model setup", || {
                CoreMl::open(&coreml, &super::artifact_digest(model), checkpoint)
            })?)
        } else if matches!(model, Model::ScnetSmall | Model::ScnetLarge) && onnx.exists() {
            Trace::measure(trace, "Resources", || {
                super::resources::validate(model, root, false, checkpoint)
            })?;
            checkpoint()?;
            Runtime::Rten(
                Box::new(
                    Trace::measure(trace, "Model setup", || rten::Model::load_file(&onnx))
                        .map_err(|e| e.to_string())?,
                ),
                Arc::new(ThreadPool::with_num_threads(4)),
            )
        } else {
            return Err(format!(
                "{} model unavailable. Run scripts/setup-stem-models.py; model resources: {}",
                model.name(),
                root.display()
            ));
        };
        Trace::measure(trace, "Model setup", || {
            checkpoint()?;
            let transform = Transform::new(model);
            let spectrum = vec![0.0; transform.spectrum_len()];
            let predicted = if matches!(&runtime, Runtime::CoreMl(_)) {
                vec![0.0; transform.spectrum_len() * model.stems().len()]
            } else {
                Vec::new()
            };
            let time = if model == Model::HtDemucs {
                vec![0.0; model.stems().len() * model.chunk() * 2]
            } else {
                Vec::new()
            };
            checkpoint()?;
            Ok(Self {
                transform,
                runtime,
                normalized: vec![0.0; model.chunk() * 2],
                spectrum,
                predicted,
                time,
            })
        })
    }
    pub fn runtime(&self) -> &'static str {
        match self.runtime {
            Runtime::CoreMl(_) => "Core ML",
            Runtime::Rten(..) => "RTEN CPU",
        }
    }
    pub fn infer(
        &mut self,
        input: &[f32],
        valid: usize,
        mean: f32,
        std: f32,
        stems: &mut Vec<Vec<f32>>,
    ) -> Result<(), String> {
        let model = self.transform.model;
        let chunk = model.chunk();
        for channel in 0..2 {
            for frame in 0..chunk {
                self.normalized[channel * chunk + frame] = if frame >= valid {
                    0.0
                } else if model == Model::BsRoformer {
                    input[frame * 2 + channel]
                } else {
                    (input[frame * 2 + channel] - mean) / std
                };
            }
        }
        let (spectral_mean, spectral_std) = self
            .transform
            .encode_into(&self.normalized, &mut self.spectrum)?;
        let output: Cow<'_, [f32]> = match &self.runtime {
            Runtime::CoreMl(core) => {
                core.predict(
                    &self.spectrum,
                    if model == Model::HtDemucs {
                        &self.normalized
                    } else {
                        &[]
                    },
                    &mut self.predicted,
                    &mut self.time,
                )?;
                Cow::Borrowed(&self.predicted)
            }
            Runtime::Rten(core, pool) => {
                let input = core.find_node("mix_spec").ok_or("Missing model input")?;
                let view = ValueView::from_shape(&[1, 4, 2049, 338], &self.spectrum)
                    .map_err(|e| e.to_string())?;
                let result = core
                    .run(
                        vec![(input, view.into())],
                        core.output_ids(),
                        Some(RunOptions::default().with_thread_pool(Some(pool.clone()))),
                    )
                    .map_err(|e| e.to_string())?;
                let tensor = result
                    .into_iter()
                    .next()
                    .ok_or("Missing stem spectrum")?
                    .into_tensor::<f32>()
                    .ok_or("Invalid stem tensor type")?;
                if tensor.len() != self.transform.spectrum_len() * model.stems().len() {
                    return Err("Invalid stem tensor shape".into());
                }
                Cow::Owned(tensor.into_data())
            }
        };
        self.transform
            .decode_into(&output, spectral_mean, spectral_std, &self.time, stems)?;
        if model != Model::BsRoformer {
            for stem in stems {
                for sample in stem {
                    *sample = *sample * std + mean;
                }
            }
        }
        Ok(())
    }
}
pub(super) fn resource_root() -> PathBuf {
    if let Some(path) = std::env::var_os("AUTOLIGHT_STEM_MODELS") {
        return path.into();
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(parent) = executable.parent()
    {
        let bundled = parent.join("../Resources/stem-models");
        if bundled.is_dir() {
            return bundled;
        }
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/stem-models")
}
