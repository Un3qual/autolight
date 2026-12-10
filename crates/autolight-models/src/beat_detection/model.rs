use anyhow::{Result, anyhow};
use beat_this::{Model, Tensor};
use rten::{RunOptions, ThreadPool, ValueView};
use rten_tensor::Layout;
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

// Beat This's stock RTEN wrapper only loads files and uses the global pool.
// This small adapter embeds our pinned assets and reserves four inference threads.
pub struct EmbeddedModel<'a> {
    graph: rten::Model,
    pool: Arc<ThreadPool>,
    cancel: &'a AtomicBool,
}
impl<'a> EmbeddedModel<'a> {
    pub fn new(
        bytes: &'static [u8],
        pool: Arc<ThreadPool>,
        cancel: &'a AtomicBool,
    ) -> Result<Self> {
        Ok(Self {
            graph: rten::Model::load_static_slice(bytes)?,
            pool,
            cancel,
        })
    }
}
impl Model for EmbeddedModel<'_> {
    fn run(&mut self, inputs: &[(&str, &Tensor)]) -> Result<HashMap<String, Tensor>> {
        anyhow::ensure!(!self.cancel.load(Ordering::Relaxed), "Analysis cancelled");
        let inputs = inputs
            .iter()
            .map(|(name, tensor)| {
                let node = self
                    .graph
                    .find_node(name)
                    .ok_or_else(|| anyhow!("Missing model input {name}"))?;
                let view = ValueView::from_shape(tensor.shape.as_slice(), tensor.data.as_slice())?;
                Ok((node, view.into()))
            })
            .collect::<Result<Vec<_>>>()?;
        let ids = self.graph.output_ids();
        let outputs = self.graph.run(
            inputs,
            ids,
            Some(RunOptions::default().with_thread_pool(Some(self.pool.clone()))),
        )?;
        anyhow::ensure!(!self.cancel.load(Ordering::Relaxed), "Analysis cancelled");
        ids.iter()
            .zip(outputs)
            .map(|(id, output)| {
                let name = self
                    .graph
                    .node_info(*id)
                    .and_then(|info| info.name())
                    .ok_or_else(|| anyhow!("Unnamed model output"))?;
                let tensor = output
                    .into_tensor::<f32>()
                    .ok_or_else(|| anyhow!("Model output {name} is not f32"))?;
                let shape = tensor.shape().to_vec();
                Ok((
                    name.to_owned(),
                    Tensor {
                        shape,
                        data: tensor.into_data(),
                    },
                ))
            })
            .collect()
    }
}

pub fn tracker(cancel: &AtomicBool) -> Result<beat_this::BeatThis<EmbeddedModel<'_>>> {
    let pool = Arc::new(ThreadPool::with_num_threads(4));
    Ok(beat_this::BeatThis::from_models(
        EmbeddedModel::new(
            include_bytes!("../../assets/beat-this/mel_spectrogram.onnx"),
            pool.clone(),
            cancel,
        )?,
        EmbeddedModel::new(
            include_bytes!("../../assets/beat-this/beat_this.onnx"),
            pool,
            cancel,
        )?,
    ))
}

#[used]
static MODEL_LICENSE: &str = include_str!("../../assets/beat-this/LICENSE");
