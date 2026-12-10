use super::super::{graph::Curves, settings::BandId};
use gpui_kit::{
    Anchor, AnyElement, App, Bounds, Display, Element, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, Point, Position, Size, Style, Window, point, px, size,
};
use std::{cell::Cell, rc::Rc, sync::Arc};

const CURVE_GAP: f32 = 14.0;

#[derive(Clone, Copy)]
pub(crate) struct Attachment {
    band: BandId,
    anchor: Anchor,
    offset: Point<Pixels>,
}

pub(super) struct Popup {
    pub content: AnyElement,
    pub band: BandId,
    pub anchor: (f32, f32),
    pub drag_offset: (f32, f32),
    pub fixed: bool,
    pub position: Rc<Cell<Option<(BandId, f32, f32)>>>,
    pub attachment: Rc<Cell<Option<Attachment>>>,
    pub size: Rc<Cell<Option<Size<Pixels>>>>,
    pub plot: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub curves: Option<Arc<Curves>>,
    pub handles: Vec<(f32, f32)>,
}
impl IntoElement for Popup {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl Element for Popup {
    type RequestLayoutState = LayoutId;
    type PrepaintState = bool;
    fn id(&self) -> Option<gpui_kit::ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayoutId) {
        let child = self.content.request_layout(w, cx);
        let layout = w.request_layout(
            Style {
                position: Position::Absolute,
                display: Display::Flex,
                ..Style::default()
            },
            [child],
            cx,
        );
        (layout, child)
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        child: &mut LayoutId,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        let popup_size = w.layout_bounds(*child).size;
        self.size.set(Some(popup_size));
        let Some(plot) = self.plot.get() else {
            return false;
        };
        let viewport = w.viewport_size();
        let available = Bounds::new(
            point(px(8.0) - plot.left(), px(8.0) - plot.top()),
            size(
                (viewport.width - px(16.0)).max(popup_size.width),
                (viewport.height - px(16.0)).max(popup_size.height),
            ),
        );
        let clamp = |left: f32, top: f32| {
            (
                left.clamp(
                    f32::from(available.left()),
                    f32::from(available.right() - popup_size.width),
                ),
                top.clamp(
                    f32::from(available.top()),
                    f32::from(available.bottom() - popup_size.height),
                ),
            )
        };
        let (width, height) = (f32::from(plot.size.width), f32::from(plot.size.height));
        let handle = point(px(self.anchor.0 * width), px(self.anchor.1 * height));
        let attachment = self
            .attachment
            .get()
            .filter(|a| a.band == self.band)
            .unwrap_or_else(|| {
                let (left, top, anchor) = position(
                    self.anchor,
                    (width, height),
                    popup_size,
                    self.curves.as_deref(),
                    &self.handles,
                    available,
                );
                let origin =
                    Bounds::from_anchor_and_size(anchor, Point::default(), popup_size).origin;
                let attachment = Attachment {
                    band: self.band,
                    anchor,
                    offset: point(px(left), px(top)) - origin - handle,
                };
                self.attachment.set(Some(attachment));
                attachment
            });
        let (left, top) = self
            .position
            .get()
            .filter(|(id, _, _)| *id == self.band && self.fixed)
            .map_or_else(
                || {
                    let origin = Bounds::from_anchor_and_size(
                        attachment.anchor,
                        handle + attachment.offset,
                        popup_size,
                    )
                    .origin;
                    clamp(f32::from(origin.x), f32::from(origin.y))
                },
                |(_, left, top)| clamp(left, top),
            );
        let (left, top) = clamp(
            left + self.drag_offset.0 * width,
            top + self.drag_offset.1 * height,
        );
        // Preserve the chosen side, but keep the popup beyond the response's
        // shoulders as a handle moves. Numeric drags retain their coordinates.
        let (left, top) = if self.fixed {
            (left, top)
        } else {
            let (left, top) = clear_curve(
                (left, top),
                attachment.anchor,
                (width, height),
                popup_size,
                self.curves.as_deref(),
            );
            clamp(left, top)
        };
        self.position.set(Some((self.band, left, top)));
        let target = plot.origin + point(px(left), px(top));
        let offset = target - bounds.origin;
        w.with_element_offset(point(offset.x.round(), offset.y.round()), |w| {
            self.content.prepaint(w, cx)
        });
        true
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LayoutId,
        painted: &mut bool,
        w: &mut Window,
        cx: &mut App,
    ) {
        if *painted {
            self.content.paint(w, cx);
        }
    }
}

fn curve_points(curves: Option<&Curves>) -> impl Iterator<Item = &(f32, f32)> {
    curves.into_iter().flat_map(|curves| {
        curves
            .combined
            .iter()
            .chain(curves.bands.iter().flat_map(|(_, points)| points))
    })
}

fn clear_curve(
    (mut left, mut top): (f32, f32),
    anchor: Anchor,
    (width, height): (f32, f32),
    popup_size: Size<Pixels>,
    curves: Option<&Curves>,
) -> (f32, f32) {
    let (w, h) = (f32::from(popup_size.width), f32::from(popup_size.height));
    for &(x, y) in curve_points(curves) {
        let (x, y) = (x * width, y * height);
        match anchor {
            Anchor::BottomCenter if x >= left - CURVE_GAP && x <= left + w + CURVE_GAP => {
                top = top.min(y - h - CURVE_GAP);
            }
            Anchor::TopCenter if x >= left - CURVE_GAP && x <= left + w + CURVE_GAP => {
                top = top.max(y + CURVE_GAP);
            }
            Anchor::RightCenter if y >= top - CURVE_GAP && y <= top + h + CURVE_GAP => {
                left = left.min(x - w - CURVE_GAP);
            }
            Anchor::LeftCenter if y >= top - CURVE_GAP && y <= top + h + CURVE_GAP => {
                left = left.max(x + CURVE_GAP);
            }
            _ => {}
        }
    }
    (left, top)
}

pub(in crate::processing::eq) fn hover_corridor(
    pointer: (f32, f32),
    handle: (f32, f32),
    popup: (f32, f32),
    popup_size: Size<Pixels>,
) -> bool {
    let (x, y) = pointer;
    let (hx, hy) = handle;
    let (left, top) = popup;
    let (width, height) = (f32::from(popup_size.width), f32::from(popup_size.height));
    let (cx, cy) = (left + width / 2.0, top + height / 2.0);
    let (along, start, edge, across, low, high, center) = if (cx - hx).abs() > (cy - hy).abs() {
        (
            x,
            hx,
            if cx > hx { left } else { left + width },
            y,
            top - 6.0,
            top + height + 6.0,
            hy,
        )
    } else {
        (
            y,
            hy,
            if cy > hy { top } else { top + height },
            x,
            left - 6.0,
            left + width + 6.0,
            hx,
        )
    };
    if (edge - start).abs() < f32::EPSILON {
        return false;
    }
    let t = (along - start) / (edge - start);
    (0.0..=1.0).contains(&t)
        && across >= (center - 12.0) * (1.0 - t) + low * t
        && across <= (center + 12.0) * (1.0 - t) + high * t
}

pub(crate) fn position(
    handle: (f32, f32),
    plot: (f32, f32),
    popup_size: Size<Pixels>,
    curves: Option<&Curves>,
    handles: &[(f32, f32)],
    available: Bounds<gpui_kit::Pixels>,
) -> (f32, f32, Anchor) {
    let (x, y) = handle;
    let (width, height) = plot;
    let (w, h, gap) = (
        f32::from(popup_size.width),
        f32::from(popup_size.height),
        CURVE_GAP,
    );
    let (hx, hy) = (x * width, y * height);
    let candidates = [
        (Anchor::TopCenter, (hx - w / 2.0, hy + gap)),
        (Anchor::BottomCenter, (hx - w / 2.0, hy - h - gap)),
        (Anchor::LeftCenter, (hx + gap, hy - h / 2.0)),
        (Anchor::RightCenter, (hx - w - gap, hy - h / 2.0)),
    ];
    // Short plots cannot fit controls above/below a handle; use free space farther to either side.
    let edges = [
        (Anchor::LeftCenter, (width - w - 2.0, hy - h / 2.0)),
        (Anchor::RightCenter, (2.0, hy - h / 2.0)),
    ];
    candidates
        .into_iter()
        .chain(edges.into_iter().filter(|_| height < 2.0 * h + gap))
        .enumerate()
        .map(|(side, (anchor, (left, top)))| {
            let left = left.clamp(
                f32::from(available.left()),
                (f32::from(available.right()) - w).max(f32::from(available.left())),
            );
            let top = top.clamp(
                f32::from(available.top()),
                (f32::from(available.bottom()) - h).max(f32::from(available.top())),
            );
            let (left, top) = clear_curve((left, top), anchor, plot, popup_size, curves);
            let left = left.clamp(
                f32::from(available.left()),
                (f32::from(available.right()) - w).max(f32::from(available.left())),
            );
            let top = top.clamp(
                f32::from(available.top()),
                (f32::from(available.bottom()) - h).max(f32::from(available.top())),
            );
            let covers_handle =
                hx >= left - 8.0 && hx <= left + w + 8.0 && hy >= top - 8.0 && hy <= top + h + 8.0;
            let obscured_handles = handles
                .iter()
                .filter(|&&(x, y)| {
                    x * width >= left - 8.0
                        && x * width <= left + w + 8.0
                        && y * height >= top - 8.0
                        && y * height <= top + h + 8.0
                })
                .count();
            let intersections = curve_points(curves)
                .filter(|&&(x, y)| {
                    x * width >= left
                        && x * width <= left + w
                        && y * height >= top
                        && y * height <= top + h
                })
                .count();
            // Lexicographic priority: selected handle, other handles, curve intersections,
            // then quantized distance. Candidate side order breaks remaining ties.
            let cost = (
                covers_handle,
                obscured_handles,
                intersections,
                ((left + w / 2.0 - hx).hypot(top + h / 2.0 - hy) / 2.0) as usize,
            );
            (cost, side, left, top, anchor)
        })
        .min_by_key(|(cost, side, ..)| (*cost, *side))
        .map(|(_, _, left, top, anchor)| (left, top, anchor))
        .unwrap_or((2.0, 2.0, Anchor::TopCenter))
}
