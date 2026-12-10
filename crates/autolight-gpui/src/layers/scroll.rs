use gpui_kit::{Bounds, Pixels, Point, Size, base::ScrollbarHandle};
use std::{cell::Cell, rc::Rc};

/// Bridges the shared rail/timeline offset to GPUI Kit's native scrollbar.
#[derive(Clone, Default)]
pub(crate) struct LayerScrollHandle(Rc<Cell<State>>);

#[derive(Clone, Copy, Default)]
struct State {
    viewport: Bounds<Pixels>,
    content: Size<Pixels>,
    offset: Point<Pixels>,
    requested: Option<Point<Pixels>>,
    enabled: bool,
}

impl LayerScrollHandle {
    pub fn take_request(&self) -> Option<f32> {
        let mut state = self.0.get();
        let request = state.requested.take();
        self.0.set(state);
        request.map(|offset| -f32::from(offset.y))
    }

    pub fn sync(
        &self,
        viewport: Bounds<Pixels>,
        content: Size<Pixels>,
        offset: Point<Pixels>,
        enabled: bool,
    ) {
        self.0.set(State {
            viewport,
            content,
            offset,
            requested: None,
            enabled,
        });
    }
}

impl ScrollbarHandle for LayerScrollHandle {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.get().viewport
    }

    fn offset(&self) -> Point<Pixels> {
        self.0.get().offset
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let mut state = self.0.get();
        if state.enabled {
            state.offset = offset;
            state.requested = Some(offset);
            self.0.set(state);
        }
    }

    fn content_size(&self) -> Size<Pixels> {
        self.0.get().content
    }
}
