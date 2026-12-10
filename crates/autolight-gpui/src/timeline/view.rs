use super::time_label;
use crate::{app::workspace::Workspace, layers::RULER_HEIGHT};
use gpui_kit::{
    Bounds, Context, IntoElement, MouseButton, TestSupportExt, canvas, div, fill, point,
    prelude::*, px, rgb, rgba, size,
};
use std::{sync::Arc, time::Instant};
pub fn element(
    view: &Workspace,
    rows: &[crate::layers::Row],
    scroll_max: f32,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    content(view, rows, true, scroll_max, cx)
}
pub(crate) fn content(
    view: &Workspace,
    rows: &[crate::layers::Row],
    interactive: bool,
    scroll_max: f32,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let ruler_height = if interactive { RULER_HEIGHT } else { 0.0 };
    let entity = cx.entity();
    let source = view.sources.original_source().cloned();
    let detail = view.detail.clone();
    let spectrogram = view.spectrogram.clone();
    let viewport = view.viewport;
    let preview = view.preview_seconds;
    let metrics = view.perf.clone();
    let width = view.width();
    let grid = view.grid_visible.then_some(view.grid);
    let ticks = Arc::new(grid.map_or_else(Vec::new, |grid| {
        grid.visible(
            viewport.start_seconds,
            viewport.pixels_per_second,
            width,
            viewport.duration_seconds,
        )
    }));
    let paint_ticks = ticks.clone();
    let editing = view.grid_edit_mode;
    let active = view.grid_drag.map(|drag| drag.selected_seconds);
    let anchor = view.grid_drag.and_then(|drag| drag.stretch_anchor());
    let audio_rows: Vec<_> = rows
        .iter()
        .filter(|r| r.layer.id.kind().is_audio() && !r.layer.collapsed)
        .map(|r| {
            (
                *r,
                view.audio_source(r.layer.id),
                view.layers
                    .appearance(r.layer.id)
                    .copied()
                    .expect("Audio layers own their appearance"),
            )
        })
        .collect();
    let paint_audio_rows = audio_rows.clone();
    let target = 100.0 / viewport.pixels_per_second;
    let magnitude = 10_f64.powf(target.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .find(|scale| scale * magnitude >= target)
        .unwrap()
        * magnitude;
    let first = (viewport.start_seconds / step).ceil() * step;
    let labels = (0..=((width / (step * viewport.pixels_per_second)).ceil() as usize).min(100))
        .filter_map(move |i| {
            let time = first + i as f64 * step;
            if time > viewport.duration_seconds {
                return None;
            }
            Some(
                div()
                    .absolute()
                    .left(px(
                        ((time - viewport.start_seconds) * viewport.pixels_per_second) as f32 + 7.0,
                    ))
                    .top(px(if grid.is_some() { 5.0 } else { 11.0 }))
                    .text_size(px(10.0))
                    .text_color(rgb(0xababaf))
                    .child(time_label(time, step < 1.0)),
            )
        });
    div()
        .id(if interactive {
            "timeline"
        } else {
            "ghost-timeline"
        })
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .bg(rgb(0x171719))
        .when(interactive, |el| {
            el.on_scroll_wheel(cx.listener(Workspace::scroll))
        })
        .when(interactive, |el| el.on_pinch(cx.listener(Workspace::pinch)))
        .when(interactive, |el| {
            el.on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &gpui_kit::MouseDownEvent, window, cx| {
                    view.timeline_mouse_down(event.position, event.modifiers, window, cx)
                }),
            )
        })
        .child(
            canvas(
                move |bounds, window, cx| {
                    if interactive {
                        entity.update(cx, |view, cx| {
                            let old_size = view.timeline_bounds.size;
                            let old_viewport = view.viewport;
                            let old_offset = view.layer_offset;
                            if view.advance_layer_animation(cx.background_executor().now()) {
                                window.request_animation_frame();
                            }
                            if view.timeline_bounds.size.height != bounds.size.height {
                                view.reveal_layer = Some(view.layers.selected);
                            }
                            if view.timeline_bounds.size.width != bounds.size.width {
                                let previous_fit = view.width() / view.viewport.duration_seconds;
                                let was_fit = view.viewport.start_seconds == 0.0
                                    && (view.viewport.pixels_per_second - previous_fit).abs()
                                        < 1e-9;
                                let width = f64::from(bounds.size.width).max(1.0);
                                if was_fit {
                                    view.viewport = autolight_audio::viewport::Viewport::new(
                                        view.viewport.duration_seconds,
                                        width,
                                    );
                                } else {
                                    view.viewport.resize(width);
                                }
                            }
                            if view.timeline_bounds.size != bounds.size {
                                // Bounds arrive during prepaint; notify during drawing cannot schedule the next layout.
                                window.request_animation_frame();
                            }
                            view.timeline_bounds = bounds;
                            if let Some(id) = view.reveal_layer.take() {
                                let previous = view.layer_offset;
                                view.show_added_layer(id);
                                if view.layer_offset != previous {
                                    window.request_animation_frame();
                                }
                            }
                            view.retire_spectrogram_images(window);
                            let scale = f64::from(window.scale_factor());
                            let rows = view.committed_layer_rows();
                            if old_size != bounds.size
                                || old_viewport.start_seconds != view.viewport.start_seconds
                                || old_viewport.pixels_per_second != view.viewport.pixels_per_second
                                || old_viewport.duration_seconds != view.viewport.duration_seconds
                                || old_offset != view.layer_offset
                                || view.spectrogram_scale != scale
                            {
                                view.prepare_spectrogram_rows(
                                    &rows,
                                    f64::from(bounds.size.width),
                                    scale,
                                    cx,
                                );
                            } else {
                                // Retiring images may unblock a raster without changing its request.
                                view.start_spectrogram_jobs(cx);
                            }
                            view.prepare_detail_rows(
                                &rows,
                                f64::from(bounds.size.width),
                                scale,
                                cx,
                            );
                        });
                    }
                },
                move |bounds, _, window, _| {
                    let started = Instant::now();
                    let width = f64::from(bounds.size.width);
                    super::ruler::paint_lines(bounds, viewport, first, step, window);
                    window.with_content_mask(
                        Some(gpui_kit::ContentMask {
                            bounds: Bounds::new(
                                point(bounds.origin.x, bounds.origin.y + px(ruler_height)),
                                size(
                                    bounds.size.width,
                                    (bounds.size.height - px(ruler_height)).max(px(0.0)),
                                ),
                            ),
                        }),
                        |window| {
                            let mask = window.content_mask().bounds;
                            let visible_audio_rows =
                                paint_audio_rows.iter().filter(|(row, _, _)| {
                                    let visible = Bounds::new(
                                        point(bounds.origin.x, bounds.origin.y + px(row.top)),
                                        size(bounds.size.width, px(row.height)),
                                    )
                                    .intersect(&mask);
                                    visible.size.width > px(0.0) && visible.size.height > px(0.0)
                                });
                            for (row, _, _) in visible_audio_rows.clone() {
                                let top = bounds.origin.y + px(row.top);
                                let track_height = px(row.height);
                                let center = top + track_height / 2.0;
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(bounds.origin.x, center),
                                        size(bounds.size.width, px(1.0)),
                                    ),
                                    rgba(0xffffff0c),
                                ));
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(bounds.origin.x, top + track_height),
                                        size(bounds.size.width, px(1.0)),
                                    ),
                                    rgba(0xffffff14),
                                ));
                            }
                            for audio_row in visible_audio_rows {
                                let (_, snapshot, appearance) = audio_row;
                                let Some(_) = snapshot else {
                                    continue;
                                };
                                if appearance.mode
                                    == crate::timeline::audio_appearance::AudioDisplay::Spectrogram
                                {
                                    super::spectrogram::paint::paint(
                                        audio_row,
                                        bounds,
                                        viewport,
                                        &spectrogram,
                                        window,
                                    );
                                    continue;
                                }
                                super::waveform::paint::paint(
                                    audio_row,
                                    bounds,
                                    viewport,
                                    &detail,
                                    window,
                                    #[cfg(test)]
                                    &metrics,
                                );
                            }
                        },
                    );
                    if grid.is_some() {
                        super::grid::paint::paint(
                            bounds,
                            viewport,
                            &paint_ticks,
                            editing,
                            active,
                            anchor,
                            window,
                        );
                    }
                    if interactive && source.is_some() {
                        let x = (preview - viewport.start_seconds) * viewport.pixels_per_second;
                        if x >= 0.0 && x <= width {
                            let x = bounds.origin.x + px(x as f32);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(x, bounds.origin.y),
                                    size(px(1.0), bounds.size.height),
                                ),
                                rgb(0xa5cdff),
                            ));
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(x - px(3.0), bounds.origin.y),
                                    size(px(7.0), px(7.0)),
                                ),
                                rgb(0xa5cdff),
                            ));
                        }
                    }
                    metrics.borrow_mut().paint(started.elapsed());
                },
            )
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .when(interactive, |el| {
                    el.child(
                        div()
                            .relative()
                            .h(px(RULER_HEIGHT))
                            .flex_shrink_0()
                            .border_b_1()
                            .border_color(rgba(0xffffff14))
                            .children(labels)
                            .when_some(grid, |ruler, grid| {
                                ruler.children(
                                    ticks
                                        .iter()
                                        .filter(|tick| {
                                            let stride = (50.0
                                                / (60.0 / grid.bpm * viewport.pixels_per_second))
                                                .max(1.0)
                                                .log2()
                                                .ceil()
                                                .exp2()
                                                as i64;
                                            tick.index.rem_euclid(stride.max(1)) == 0
                                                && !anchor.is_some_and(|anchor| {
                                                    (tick.seconds - anchor).abs() < 1e-9
                                                })
                                        })
                                        .map(|tick| {
                                            div()
                                                .absolute()
                                                .left(px(((tick.seconds - viewport.start_seconds)
                                                    * viewport.pixels_per_second)
                                                    as f32
                                                    + 4.0))
                                                .top(px(22.0))
                                                .text_size(px(9.0))
                                                .text_color(rgb(0x83838c))
                                                .child(format!("{}", tick.index + 1))
                                        }),
                                )
                            })
                            .when_some(anchor, |ruler, anchor| {
                                let x =
                                    (anchor - viewport.start_seconds) * viewport.pixels_per_second;
                                ruler.when(x >= 0.0 && x <= width, |ruler| {
                                    ruler.child(
                                        div()
                                            .id("grid-stretch-anchor")
                                            .absolute()
                                            .left(px(x as f32 + 4.0))
                                            .top(px(22.0))
                                            .text_size(px(9.0))
                                            .text_color(rgb(0xd9c9b8))
                                            .child("Anchor")
                                            .test_support(),
                                    )
                                })
                            }),
                    )
                })
                .child(
                    div()
                        .absolute()
                        .top(px(ruler_height))
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .overflow_hidden()
                        .children(rows.iter().copied().map(|mut row| {
                            row.top -= ruler_height;
                            super::lanes::lane_content(view, row, interactive, cx)
                        })),
                ),
        )
        .when(interactive && editing, |el| {
            el.when_some(grid, |el, _| {
                el.children(audio_rows.iter().flat_map(|(row, _, _)| {
                    let top = row.top.max(RULER_HEIGHT);
                    let height = ((row.top + row.height)
                        .min(f32::from(view.timeline_bounds.size.height))
                        - top)
                        .max(0.0);
                    ticks.iter().map(move |tick| {
                        div()
                            .absolute()
                            .left(px(((tick.seconds - viewport.start_seconds)
                                * viewport.pixels_per_second)
                                as f32
                                - 5.0))
                            .top(px(top))
                            .w(px(10.0))
                            .h(px(height))
                            .cursor(gpui_kit::CursorStyle::ResizeLeftRight)
                    })
                }))
            })
        })
        .when(view.sources.original_source().is_none(), |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .when(!view.import.loading, |el| {
                        el.child(div().text_size(px(20.0)).child("Import audio"))
                    }),
            )
        })
        .when(
            interactive && scroll_max > 0.0 && view.layer_viewport_height() > RULER_HEIGHT,
            |el| {
                use gpui_kit::base::{Scrollbar, ScrollbarMode};
                el.child(
                    div()
                        .id("layer-scrollbar")
                        .test_support()
                        .absolute()
                        .right_0()
                        .top(px(RULER_HEIGHT))
                        .w(px(16.0))
                        .h(px(view.layer_viewport_height() - RULER_HEIGHT))
                        // GPUI Kit does not filter its scrollbar mouse handlers by button.
                        .capture_any_mouse_down(|event, _, cx| {
                            if event.button != MouseButton::Left {
                                cx.stop_propagation();
                            }
                        })
                        .capture_any_mouse_up(|event, _, cx| {
                            if event.button != MouseButton::Left {
                                cx.stop_propagation();
                            }
                        })
                        .child(
                            Scrollbar::vertical(&view.layer_scrollbar)
                                .viewport_from_layout()
                                .mode(ScrollbarMode::Always)
                                .styles(|styles| {
                                    styles
                                        .thumb(|thumb| {
                                            thumb
                                                .width(px(3.0))
                                                .inset(px(1.0))
                                                .radius(px(2.0))
                                                .min_length(px(8.0))
                                                .bg(rgba(0xffffff40))
                                        })
                                        .thumb_hover(|thumb| {
                                            thumb
                                                .width(px(5.0))
                                                .inset(px(1.0))
                                                .radius(px(3.0))
                                                .min_length(px(8.0))
                                                .bg(rgba(0xffffff60))
                                        })
                                        .thumb_active(|thumb| {
                                            thumb
                                                .width(px(5.0))
                                                .inset(px(1.0))
                                                .radius(px(3.0))
                                                .min_length(px(8.0))
                                                .bg(rgba(0xffffff80))
                                        })
                                }),
                        ),
                )
            },
        )
}
