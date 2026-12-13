use crate::{
    app::{presentation::secondary_text, workspace::Workspace},
    layers::{LayerId, LayerKind},
};
use gpui_kit::{
    AnyElement, Context, IntoElement, TestSupportExt, Window,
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
    if ((energy || sections) && (editor.is_none() || label_editor.is_none()))
        || (descriptor && editor.is_none())
    {
        return div().into_any_element();
    }
    let (count, selected_count) = if selectable {
        let count = view
            .layers
            .event_data(id)
            .map_or(0, |(events, _)| events.len());
        (count, view.event_selection().map_or(0, |s| s.count()))
    } else {
        (0, 0)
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
    let blocked =
        source.is_none() || view.import.loading || (sections && view.event_drag.is_some());
    let disabled = blocked || running;
    let controls_disabled = blocked || view.full_scan_running(id);
    let input_error = view.input_queries().input_ready(id).err();
    let input_ready = input_error.is_none();
    let ready = if sections {
        count > 0
    } else if original {
        view.grid_analysis().is_some_and(|s| s.output.is_some())
    } else {
        view.layers
            .record(id)
            .is_some_and(|r| r.computation.data.has_output())
    };
    let job_message = view.job(progress_id).and_then(|job| job.message.as_deref());
    let retry = event_processor
        && !running
        && input_ready
        && (editor.is_some_and(|e| e.error.is_some()) || job_message.is_some());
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
                .child(layer_title(view, id, count, selected_count)),
        )
        .when(descriptor, |el| {
            let scale = match view.layers.descriptor(id).unwrap() {
                crate::processing::signal_descriptors::Settings::Density(c) => {
                    format!("0–{} events/s", c.ceiling)
                }
                _ => "0–100% band power".into(),
            };
            el.child(secondary_text().text_size(px(11.0)).child(scale))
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
            el.child(accept_button(view, id, selected_count, disabled, cx))
        });
    let frame = crate::app::presentation::inspector_frame("layer-inspector")
        .h_auto()
        .min_h(px(68.0))
        .py(px(7.0))
        .justify_center()
        .gap(px(5.0))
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
    frame
        .children(status_row(
            view,
            id,
            processing,
            running,
            job_message,
            input_error,
        ))
        .into_any_element()
}

fn layer_title(view: &Workspace, id: LayerId, count: usize, selected_count: usize) -> String {
    let sections = id.kind() == LayerKind::Sections;
    match id.kind() {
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
        LayerKind::OnsetStrength => "Onset strength · Relative attack energy".into(),
        LayerKind::Audio
        | LayerKind::Harmonic
        | LayerKind::Percussive
        | LayerKind::Stem
        | LayerKind::Density
        | LayerKind::FrequencyBalance => view.layers.name(id),
        _ => format!(
            "{} · {count} {}{}",
            view.layers.name(id),
            if count == 1 {
                "suggestion"
            } else {
                "suggestions"
            },
            if selected_count > 1 || (sections && selected_count == 1) {
                format!(" · {selected_count} selected")
            } else if sections {
                String::new()
            } else {
                view.selected_event().map_or(String::new(), |(_, t)| {
                    format!(" · {}", crate::timeline::time_label(t, true))
                })
            }
        ),
    }
}

fn accept_button(
    view: &Workspace,
    id: LayerId,
    selected: usize,
    disabled: bool,
    cx: &mut Context<Workspace>,
) -> Button {
    let sections = id.kind() == LayerKind::Sections;
    let pending = if selected == 0 {
        0
    } else {
        view.pending_selected_count()
    };
    let label = if selected > 0 && pending == 0 {
        "Accepted".into()
    } else if sections && pending > 1 {
        format!("Accept sections ({pending})")
    } else if sections {
        "Accept section".into()
    } else if selected > 1 {
        format!("Accept selected ({pending})")
    } else {
        "Accept cue".into()
    };
    Button::new("accept-event")
        .secondary()
        .small()
        .label(label)
        .when(!sections, |b| {
            b.accessibility_label("Accept selected events as cues")
        })
        .disabled(pending == 0 || disabled || view.input_stale(id) || view.event_drag.is_some())
        .on_click(cx.listener(|v, _, w, cx| v.accept_event(w, cx)))
}

fn status_row(
    view: &Workspace,
    id: LayerId,
    processing: bool,
    running: bool,
    job_message: Option<&str>,
    input_error: Option<String>,
) -> Option<AnyElement> {
    let kind = id.kind();
    let message = job_message
        .filter(|_| !running && !processing)
        .map(str::to_owned);
    if kind == LayerKind::Stem {
        return message
            .or(input_error)
            .filter(|text| !running && !text.is_empty())
            .map(|text| secondary_text().child(text).into_any_element());
    }
    if kind.component().is_some() {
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
        let status = match (message, feedback) {
            (Some(m), Some(f)) => Some(format!("{m} · {f}")),
            (m, f) => m.or(f),
        };
        return Some(status_line(kind, status, false));
    }
    let numeric = view.numeric_controls_for(id).and_then(|e| e.error.as_ref());
    let label = view.label_editor(id).and_then(|e| e.error.as_ref());
    let error = match kind {
        LayerKind::Energy | LayerKind::Sections => numeric.or(label),
        _ if kind.is_descriptor() || kind.is_event_processor() => numeric,
        _ => None,
    };
    let input = view.input_feedback(id, processing, input_error);
    let highlight = error.is_some() || (kind == LayerKind::Energy && input.is_some());
    let feedback = combine_feedback(error.cloned().or(message), input);
    if kind.is_descriptor() {
        return feedback.map(|text| {
            div()
                .id("descriptor-warning")
                .test_support()
                .text_size(px(11.0))
                .text_color(rgb(0xffc4c4))
                .child(text)
                .into_any_element()
        });
    }
    let status = match kind {
        LayerKind::Energy | LayerKind::Sections => feedback,
        _ => label.cloned().or(feedback),
    };
    Some(status_line(kind, status, highlight))
}

fn status_line(kind: LayerKind, text: Option<String>, highlight: bool) -> AnyElement {
    let separation = kind.component().is_some();
    let energy = kind == LayerKind::Energy;
    let warning = energy && highlight;
    let hidden = text.is_none();
    let text = text.unwrap_or_default();
    let status = secondary_text()
        .id(if separation {
            "hpss-status"
        } else {
            "layer-status"
        })
        .test_support()
        .when(separation, |el| el.role(gpui_kit::accesskit::Role::Label))
        .aria_label(text.clone())
        .when(kind == LayerKind::Sections && highlight, |el| {
            el.text_color(rgb(0xffb3ad))
        })
        .when(energy, |el| el.flex_1().min_w_0())
        .when(warning, |el| {
            el.text_color(rgb(0xffc4c4))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
        })
        .when(!warning && !separation, |el| el.truncate())
        .when(hidden, |el| el.h_0())
        .child(text);
    if !energy {
        return status.into_any_element();
    }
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
}

pub(crate) fn cancel_button(id: &'static str, label: &'static str) -> Button {
    Button::new(id)
        .icon(IconName::X)
        .tooltip(label)
        .ghost()
        .small()
}
