//! Frozen release comparison of the complete manual section-edit boundary.
use super::*;
use crate::tests::support::measure::measure;

#[gpui_kit::test]
#[ignore = "alternating frozen release profiler"]
fn section_edit_comparison(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let original = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let token = v.begin_job(LayerId::Sections).unwrap();
            v.publish_result(LayerId::Sections, &token, Ok(output()), |v, id| {
                v.sections_result_mut(&id)
            });
            v.viewport = autolight_audio::viewport::Viewport::new(100.0, 1000.0);
            v.select_event_at(
                LayerId::Sections,
                30.0 * v.viewport.pixels_per_second,
                w,
                cx,
            );
            v.sync_section_boundary(w, cx);
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .clone()
                .unwrap()
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        for _ in 0..10 {
            w.render_frame(cx);
        }
        for key in [
            "lane-sections",
            "section-boundary-time",
            "move-section-boundary",
            "merge-section-previous",
            "event-name",
            "accept-event",
        ] {
            let e = w.find(key);
            eprintln!(
                "SECTION_EDIT_GEOMETRY {key} {:?} {:?} {:?}",
                e.bounds(),
                e.disabled(),
                e.label()
            );
        }
        measure("section-review-frame", 64, || w.render_frame(cx));
        let origin = view.update(cx, |v, cx| {
            let origin = point(
                v.timeline_bounds.left() + px((20.0 * v.viewport.pixels_per_second) as f32),
                v.timeline_bounds.center().y,
            );
            v.begin_section_boundary_drag(LayerId::Sections, 1, origin, w, cx);
            origin
        });
        let mut step = 0;
        let mut preview = |cx: &mut gpui_kit::App| {
            step += 1;
            view.update(cx, |v, cx| {
                v.preview_event_drag(
                    point(
                        origin.x + px(if step % 2 == 0 { 10.0 } else { 20.0 }),
                        origin.y,
                    ),
                    cx,
                )
            });
        };
        measure("section-boundary-preview", 256, || preview(cx));
        measure("section-boundary-drag-frame", 32, || {
            preview(cx);
            w.render_frame(cx);
        });
        view.update(cx, |v, _| {
            v.cancel_event_drag();
            let state = v.layers.sections_result(&LayerId::Sections).unwrap();
            assert!(Arc::ptr_eq(state.output.as_ref().unwrap(), &original));
            assert_eq!(state.run, 1);
            assert!(v.job(LayerId::Sections).unwrap().token().is_none());
        });
        measure("section-numeric-mount-roundtrip", 32, || {
            view.update(cx, |v, cx| {
                v.select_layer(LayerId::Energy, w, cx);
                v.select_layer(LayerId::Sections, w, cx);
            });
        });
    });
}
