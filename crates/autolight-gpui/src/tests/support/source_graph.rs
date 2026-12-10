use crate::{
    layers::LayerId,
    processing::inputs::audio::{InputSnapshot, SeparationMetadata, SourceSnapshot},
};
use std::sync::Arc;
pub(crate) fn catalog_test(
    cx: &mut gpui_kit::TestAppContext,
    run: impl FnOnce(&mut crate::app::workspace::Workspace),
) {
    let (view, cx, _) = crate::tests::support::setup(cx);
    view.update(cx, |v, _| run(v));
}
pub(crate) fn publish(
    catalog: &mut crate::app::workspace::Workspace,
    id: LayerId,
    input: &InputSnapshot,
    source: Arc<autolight_audio::source::WaveformSource>,
    metadata: SeparationMetadata,
) -> Result<Arc<SourceSnapshot>, String> {
    if catalog.layers.record(id).is_none() {
        catalog
            .layers
            .test_records_mut()
            .push(crate::document::layers::Record::new(crate::layers::Layer {
                id,
                parent: input.binding.parent.or(Some(LayerId::Audio)),
                input_revision: 0,
                visible: true,
                collapsed: false,
                height: None,
                color: id.color(),
            }));
        catalog.install_layer(id, None);
    }
    let output = catalog.publish_audio(id, input, source, metadata)?;
    catalog
        .layers
        .hpss_result_mut(&id)
        .unwrap()
        .completed
        .output = Some(output.clone());
    Ok(output)
}
