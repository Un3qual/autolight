use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
};
use gpui_kit::{
    Context, IntoElement, TestSupportExt, Window,
    assets::IconName,
    component::{
        Disableable, Sizable,
        button::{Button, ButtonVariants},
    },
    div,
    prelude::*,
    px, rgb, rgba,
};

type Invoke = fn(&mut Workspace, LayerId, &mut Window, &mut Context<Workspace>);

struct Action {
    label: &'static str,
    start_id: &'static str,
    cancel_id: &'static str,
    start: Invoke,
    cancel: Invoke,
}

impl Action {
    fn for_kind(kind: LayerKind) -> Self {
        use LayerKind::*;
        let analysis = |label, start, cancel| Self {
            label,
            start_id: "layer-analyze",
            cancel_id: "layer-cancel",
            start,
            cancel,
        };
        match kind {
            Audio | Beats | Downbeats => analysis(
                "Analyze beats",
                |v, _, w, cx| v.analyze_beats(w, cx),
                |v, _, w, cx| v.cancel_beat_analysis(w, cx),
            ),
            Energy => analysis(
                "Analyze energy",
                |v, _, w, cx| v.analyze_energy(w, cx),
                |v, id, _, cx| v.cancel_energy(id, cx),
            ),
            Sections => analysis(
                "Analyze sections",
                |v, _, w, cx| v.analyze_sections(w, cx),
                |v, id, _, cx| v.cancel_sections(id, cx),
            ),
            OnsetStrength => analysis(
                "Analyze onset strength",
                |v, _, w, cx| v.analyze_onsets(w, cx),
                |v, _, w, cx| v.cancel_onsets(w, cx),
            ),
            Events | Changes | Regions | BeatFilter | RegionFilter => analysis(
                match kind {
                    Events => "Find events",
                    Changes => "Find changes",
                    Regions => "Find regions",
                    _ => "Filter events",
                },
                |v, _, _, cx| v.analyze_selected_events(cx),
                |v, _, _, cx| v.cancel_curve_events(v.layers.selected, cx),
            ),
            Harmonic | Percussive => Self {
                label: "Separate",
                start_id: "hpss-separate",
                cancel_id: "hpss-cancel",
                start: |v, _, w, cx| v.separate_audio(w, cx),
                cancel: Self::cancel_separation,
            },
            Stem => Self {
                label: "Separate",
                start_id: "stem-separate",
                cancel_id: "stem-cancel",
                start: |v, id, _, cx| v.request_stem_separation(id, cx),
                cancel: Self::cancel_separation,
            },
            Density | FrequencyBalance => Self {
                label: "Analyze balance",
                start_id: "descriptor-analyze",
                cancel_id: "descriptor-cancel",
                start: |v, id, _, cx| v.analyze_descriptor(id, cx),
                cancel: |v, id, _, cx| v.cancel_descriptor(id, cx),
            },
            Annotations | FrequencyFilter => unreachable!("specialized inspector"),
        }
    }

    fn cancel_separation(
        v: &mut Workspace,
        id: LayerId,
        _: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if let Some(job) = v.job_mut(id) {
            job.cancel();
        }
        cx.notify();
    }
}

fn combine_feedback(detail: Option<String>, input: Option<String>) -> Option<String> {
    match (detail, input) {
        (Some(detail), Some(input)) if detail != input => Some(format!("{detail} · {input}")),
        (detail, input) => detail.or(input),
    }
}

pub fn inspector(
    view: &Workspace,
    window_height: f32,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let id = view.layers.selected;
    let kind = id.kind();
    if kind == LayerKind::Annotations {
        return crate::annotations::cues::inspector::inspector(view, cx).into_any_element();
    }
    if kind == LayerKind::FrequencyFilter {
        return crate::processing::eq::ui::inspector(view, window_height, cx).into_any_element();
    }
    let sections = kind == LayerKind::Sections;
    let energy = kind == LayerKind::Energy;
    let separation = kind.component().is_some();
    let stem = kind == LayerKind::Stem;
    let descriptor = kind.is_descriptor();
    let original = kind == LayerKind::Audio;
    let event_processor = kind.is_event_processor();
    let selectable =
        sections || event_processor || matches!(kind, LayerKind::Beats | LayerKind::Downbeats);
    let editor = view.numeric_controls_for(id);
    let label_editor = view.label_editor(id);
    let source = view.sources.original_source();
    let (count, selected_count, pending) = if selectable {
        let count = view
            .layers
            .event_data(id)
            .map_or(0, |(events, _)| events.len());
        let selected = view.event_selection().map_or(0, |s| s.count());
        let pending = if selected == 0 {
            0
        } else {
            view.pending_selected_count()
        };
        (count, selected, pending)
    } else {
        (0, 0, 0)
    };
    let processing = !separation && !stem && view.layer_processing(id);
    let running = if original {
        view.grid_analysis_layer
            .and_then(|id| view.job(id))
            .is_some_and(|s| s.token().is_some())
    } else if separation || stem {
        view.job(id).is_some_and(|s| s.token().is_some())
    } else {
        processing
    };
    let progress_id = if original {
        view.grid_analysis_layer.unwrap_or(LayerId::Beats)
    } else {
        id
    };
    let visible = running && view.processing_visible(progress_id);
    let disabled = source.is_none()
        || view.import.loading
        || running
        || (sections && view.event_drag.is_some());
    let controls_disabled = source.is_none()
        || view.import.loading
        || view.full_scan_running(id)
        || (sections && view.event_drag.is_some());
    let eligibility = view.input_queries().input_ready(id);
    let input_ready = eligibility.is_ok();
    let input_error = eligibility.err();
    let error = if energy || sections {
        editor
            .and_then(|e| e.error.clone())
            .or_else(|| label_editor.and_then(|e| e.error.clone()))
    } else if descriptor || event_processor {
        editor.and_then(|e| e.error.clone())
    } else {
        None
    };
    if ((energy || sections) && (editor.is_none() || label_editor.is_none()))
        || (descriptor && editor.is_none())
    {
        return div().into_any_element();
    }
    let ready = if sections {
        count > 0
    } else if original {
        view.grid_analysis().is_some_and(|s| s.output.is_some())
    } else {
        view.layers
            .record(id)
            .is_some_and(|r| r.computation.data.has_output())
    };
    let title = match kind {
        LayerKind::Energy => {
            let applied = view
                .layers
                .curve_result(&id)
                .and_then(|s| s.output.as_ref())
                .and_then(|o| o.energy())
                .map_or_else(|| *view.layers.energy(id).unwrap(), |e| e.config);
            format!(
                "{} · {} · {}",
                view.layers.name(id),
                applied.method.name(),
                applied.method.scale()
            )
        }
        LayerKind::Audio => source.map_or_else(
            || "Original audio · Empty".into(),
            |s| {
                format!(
                    "Original audio · {} Hz · {} channels",
                    s.sample_rate, s.channels
                )
            },
        ),
        LayerKind::OnsetStrength => "Onset strength · Relative attack energy".into(),
        LayerKind::Harmonic
        | LayerKind::Percussive
        | LayerKind::Stem
        | LayerKind::Density
        | LayerKind::FrequencyBalance => view.layers.name(id),
        _ => format!(
            "{} · {count} suggestions{}",
            view.layers.name(id),
            if selected_count > usize::from(!sections) {
                format!(" · {selected_count} selected")
            } else if sections {
                String::new()
            } else {
                view.selected_event().map_or(String::new(), |(_, t)| {
                    format!(" · {}", crate::timeline::time_label(t, true))
                })
            }
        ),
    };
    let job_message = view.job(progress_id).and_then(|job| job.message.as_deref());
    let retry = event_processor
        && !running
        && input_ready
        && (editor.is_some_and(|e| e.error.is_some()) || job_message.is_some());
    let message = job_message
        .filter(|_| {
            !running
                || energy
                || sections
                || descriptor
                || event_processor
                || kind == LayerKind::OnsetStrength
        })
        .map(str::to_owned);
    let mut warning = false;
    let status = if separation {
        let feedback = input_error.or_else(|| {
            view.layers
                .hpss_result(&id)?
                .completed
                .output
                .as_ref()
                .filter(|s| {
                    view.input_stale(id)
                        || !view
                            .resolve_source_ref(
                                crate::processing::inputs::audio::AudioInput::Layer(id),
                            )
                            .is_ok_and(|ready| ready.key == s.key)
                })
                .map(|_| "Input changed — separate again".into())
        });
        match (message, feedback) {
            (Some(m), Some(f)) => Some(format!("{m} · {f}")),
            (m, f) => m.or(f),
        }
    } else if stem {
        if running {
            None
        } else {
            message.or(input_error)
        }
    } else {
        let input = view.input_feedback(id, processing, input_error);
        warning = energy && (error.is_some() || input.is_some());
        let detail = error.clone().or(message.filter(|_| !processing));
        let feedback = combine_feedback(detail, input);
        if energy || sections || descriptor {
            feedback
        } else {
            label_editor.and_then(|e| e.error.clone()).or(feedback)
        }
    };
    let status_present = status.is_some();
    let status = status.unwrap_or_default();
    let action = Action::for_kind(kind);
    let start_disabled = if stem {
        view.import.loading || !input_ready || running
    } else if descriptor {
        controls_disabled || running || !input_ready
    } else {
        !running && (disabled || !input_ready)
    };
    let header = div()
        .flex()
        .items_center()
        .gap(px(if descriptor { 12.0 } else { 8.0 }))
        .child(
            div()
                .when(!descriptor, |el| el.flex_1().min_w_0().truncate())
                .when(!separation && !stem, |el| {
                    el.font_weight(gpui_kit::FontWeight::MEDIUM)
                })
                .child(title),
        )
        .when(descriptor, |el| {
            let scale = match view.layers.descriptor(id).unwrap() {
                crate::processing::signal_descriptors::Settings::Density(c) => {
                    format!("0–{} events/s", c.ceiling)
                }
                _ => "0–100% band power".into(),
            };
            el.child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(0x93939e))
                    .child(scale),
            )
        })
        .when_some(view.beat_offset_editor(id), |el, offset| {
            el.child(crate::controls::numeric_parameter::control(
                offset,
                "beat-offset",
                "Offset",
                " ms",
                disabled,
                cx,
            ))
        })
        .when(kind == LayerKind::Events, |el| {
            el.child(crate::processing::event_detection::ui::detector_selector(
                view,
                controls_disabled,
                cx,
            ))
        })
        .when(
            kind != LayerKind::Density && (!event_processor || visible || retry),
            |el| {
                el.child(
                    Button::new(action.start_id)
                        .when(!descriptor, |b| b.icon(IconName::AudioLines))
                        .secondary()
                        .small()
                        .loading(visible)
                        .label(if retry {
                            "Retry"
                        } else if ready && !kind.is_event_filter() {
                            if separation || stem {
                                "Separate again"
                            } else {
                                "Reanalyze"
                            }
                        } else {
                            action.label
                        })
                        .when(!separation && !stem, |b| {
                            b.accessibility_label(if retry {
                                "Retry analysis"
                            } else if descriptor {
                                "Analyze frequency balance"
                            } else {
                                action.label
                            })
                        })
                        .disabled(start_disabled)
                        .on_click(cx.listener(move |v, _, w, cx| (action.start)(v, id, w, cx)))
                        .map(|b| view.progress_button(progress_id, b)),
                )
            },
        )
        .when(visible, |el| {
            let label = if separation || stem {
                "Cancel separation"
            } else {
                "Cancel analysis"
            };
            el.child(
                cancel_button(action.cancel_id, label)
                    .when(!descriptor, |b| b.accessibility_label(label))
                    .on_click(cx.listener(move |v, _, w, cx| (action.cancel)(v, id, w, cx))),
            )
        })
        .when(selectable, |el| {
            el.child(
                Button::new("accept-event")
                    .secondary()
                    .small()
                    .label(if sections {
                        if pending > 1 {
                            format!("Accept sections ({pending})")
                        } else if selected_count > 0 && pending == 0 {
                            "Accepted".into()
                        } else {
                            "Accept section".into()
                        }
                    } else if selected_count > 0 && pending == 0 {
                        "Accepted".into()
                    } else if selected_count > 1 {
                        format!("Accept selected ({pending})")
                    } else {
                        "Accept cue".into()
                    })
                    .when(!sections, |b| {
                        b.accessibility_label("Accept selected events as cues")
                    })
                    .disabled(
                        pending == 0
                            || disabled
                            || view.input_stale(id)
                            || (!sections && view.event_drag.is_some()),
                    )
                    .on_click(cx.listener(|v, _, w, cx| v.accept_event(w, cx))),
            )
        });
    let frame = crate::app::presentation::inspector_frame("layer-inspector")
        .h_auto()
        .min_h(px(88.0))
        .py(px(10.0))
        .justify_center()
        .gap(px(if energy {
            5.0
        } else if sections {
            6.0
        } else if descriptor {
            8.0
        } else if separation || stem {
            7.0
        } else {
            5.0
        }))
        .child(header)
        .map(|el| {
            crate::layers::inspector::form::inspector_controls(
                view,
                el,
                if separation {
                    disabled || !input_ready
                } else {
                    controls_disabled
                },
                cx,
            )
        })
        .when(sections, |el| {
            el.child(crate::processing::section_detection::review::controls(
                view, disabled, cx,
            ))
        })
        .when(
            !sections && !event_processor && selectable && selected_count > 0,
            |el| {
                el.child(crate::annotations::events::review::controls(
                    view, disabled, cx,
                ))
            },
        );
    if descriptor {
        return frame
            .when(status_present, |el| {
                el.child(
                    div()
                        .id("descriptor-warning")
                        .test_support()
                        .text_size(px(11.0))
                        .text_color(rgb(0xffc4c4))
                        .child(status),
                )
            })
            .into_any_element();
    }
    if stem {
        return frame
            .when(!status.is_empty(), |el| {
                el.child(crate::app::presentation::secondary_text().child(status))
            })
            .into_any_element();
    }
    let status = div()
        .id(if separation {
            "hpss-status"
        } else {
            "layer-status"
        })
        .test_support()
        .when(separation, |el| el.role(gpui_kit::accesskit::Role::Label))
        .aria_label(status.clone())
        .text_size(px(if warning { 11.0 } else { 10.0 }))
        .text_color(rgb(if warning {
            0xffc4c4
        } else if sections && error.is_some() {
            0xffb3ad
        } else if separation {
            0xa5a5ae
        } else {
            0x93939e
        }))
        .when(energy, |el| el.flex_1().min_w_0())
        .when(warning, |el| el.font_weight(gpui_kit::FontWeight::MEDIUM))
        .when(!warning && !separation, |el| el.truncate())
        .child(status);
    frame
        .child(if energy {
            div()
                .id(if warning {
                    "energy-warning"
                } else {
                    "energy-feedback"
                })
                .test_support()
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(warning, |el| {
                    el.rounded(px(6.0)).p(px(8.0)).bg(rgba(0xff736b16))
                })
                .child(status)
                .into_any_element()
        } else {
            status.into_any_element()
        })
        .into_any_element()
}

pub(crate) fn cancel_button(id: &'static str, label: &'static str) -> Button {
    Button::new(id)
        .icon(IconName::X)
        .tooltip(label)
        .ghost()
        .small()
}
