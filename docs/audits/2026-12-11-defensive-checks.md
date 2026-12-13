# Defensive checks and test coverage · 11 December 2026

**Implemented through `570571fe`.** All 14 findings and seven smaller cleanups were applied. The review below describes the original code at `ed580d5f`. Its line numbers and test filters refer to that revision. To inspect a former test, use `git show ed580d5f:<path>`.

| Findings | Commit | Result |
| --- | --- | --- |
| 1–2 | `1aa55c67` | Replaced test-only freshness predicates with real capture, retained-handle, scheduling and completion checks. Replacing either Region Filter input at the same binding rejects the late child. |
| 5 | `2ce9d5a6` | Exercised refused detector choices, inactive settings, failed imports and live invalidation with zero band weights. Removed the 101 percent draft and the no-op NaN injections. |
| 6, 12 | `d1299f9d` | Read fixture durations from the input source, moved beat value tests to analysis and app, and reused admitted beat timestamps during grid fitting. |
| 3–4, 8, 14 | `8f6216e5` | Gave invalid rows, samples and group counts to their constructors or settings validators. Shared ordered event copying. Simplified preparation reuse, inclusive ranges and progress arithmetic. |
| 9, 13 | `5bd8da30` | Kept checks at PCM boundaries and simplified import, Energy extraction, spectrogram resolution and SCNet statistics. |
| 10–11 | `1e359a52` | Reused borrowed records in graph and placement queries. Removed the unreachable insertion error. |
| Waveform spans | `aabc8992` | Verified bounds on built-in themes and scaled spans directly in the renderer. |
| 7, PCM buffer | `570571fe` | Kept ordering at the sole sender, made receiver revision tracking test-only and removed the redundant frame cap floor. |

**Scope and limits.** Public numerical inputs remain checked. The app's `test-support` feature no longer exposes `Queries::cached_input_matches`. Consumers can use the specific input, display and scheduling queries described in finding 2. If a decoder changes to an unsupported format midstream, the import loop now reports the format change. The old injected NaN stall was outside the editor path and its cause remains unknown. No timing or audio quality improvement was measured.

The Rust diff against `52c98947` removes 271 lines net across 75 files, including 211 fewer lines in test paths. The four groups under “Checks I would keep” remain in place.

**Verification.** All [workspace gates](../PROCESS.md#verification) passed. The locked release run passed 1,205 tests with 44 ignored. Separately, the silent native playback check passed with device access at 96 kHz stereo and a 512-frame buffer. It reported zero stream errors, zero EQ capture drops and 20 dropped visualizer blocks with no reader.

## Original review

**Report only, reviewed at `ed580d5f`.** I searched the 493 tracked Rust files across all six crates and traced selected checks through constructors, callers, and tests. Findings 1–6 cover tests that bypass production behavior or repeat checks from another suite. Findings 7–14 identify production checks whose inputs are already constrained. The final table covers small local cleanups.

The highest priority is to make stale-result and invalid-input tests fail when the relevant production policy breaks. A malformed float can be legitimate input to a parser, a public Rust function, or a PCM reader. Once that boundary rejects it, a downstream test needs a different way to exercise its own behavior.

## Tests that can pass for the wrong reason

### 1. The freshness tests implement their own decision

The [curve test](../../crates/autolight-gpui/src/tests/processing/inputs/curves.rs#L240) edits five fields on copied metadata, then manually increments a run. Its [test-only helper](../../crates/autolight-gpui/src/tests/processing/inputs/curves.rs#L284) rebuilds the input and compares values and curve identity. The [region filter test](../../crates/autolight-gpui/src/tests/processing/event_detection/region_filter/state.rs#L886) makes seven metadata edits and two allocation substitutions. Its [two helpers](../../crates/autolight-gpui/src/tests/processing/event_detection/region_filter/state.rs#L996) also return false if capture fails. That test has no unchanged positive control. A broken lookup can satisfy every negative assertion.

There are two distinct policies here.

- [Pending and active request reuse](../../crates/autolight-app/src/processing/jobs/state/queue.rs#L63) uses [request equality](../../crates/autolight-app/src/processing/queue/data.rs#L106) and [source equivalence](../../crates/autolight-app/src/document/results/events.rs#L26). A different parent allocation with identical contents matters here. [An existing test](../../crates/autolight-gpui/src/tests/processing/signal_descriptors.rs#L82) covers identical, edited, and replaced event snapshots.
- [Completion](../../crates/autolight-app/src/processing/jobs/publication.rs#L47) checks ownership and the [captured graph](../../crates/autolight-app/src/processing/graph/mod.rs#L164), including bindings, source, grid, secondary input, and exact dependency nodes. Changing a name on an isolated clone never exercises that decision.

**Recommendation.** Retire the three helpers. Keep a small direct equivalence test for each distinct identity rule. Exercise the real graph by accepting a captured origin, publishing a new parent at the same binding, then checking that the old origin and late child result are rejected. Extend [existing parent invalidation](../../crates/autolight-gpui/src/tests/processing/event_detection/events/state.rs#L360) and [secondary input coverage](../../crates/autolight-gpui/src/tests/processing/event_detection/region_filter/state.rs#L167) where possible. Preserve [capture and provenance](../../crates/autolight-gpui/src/tests/processing/inputs/curves.rs#L22) and [no-rebuild checks](../../crates/autolight-gpui/src/tests/processing/event_detection/region_filter/state.rs#L824). These protect separate behavior.

### 2. Some cache assertions only confirm the way the fixture fetched its output

[`cached_input_matches`](../../crates/autolight-app/src/processing/inputs/resolve.rs#L123) and its [GPUI forwarding method](../../crates/autolight-gpui/src/processing/inputs/resolve.rs#L103) exist solely for eight assertions in [nested analysis](../../crates/autolight-gpui/src/tests/processing/nested_analysis.rs#L320) and [parenting](../../crates/autolight-gpui/src/tests/layers/layer_parenting.rs#L148). They combine two checks into a separate definition of a cache hit. A regression in whether the real queue starts work can leave that predicate green.

Use [`input_stale`](../../crates/autolight-app/src/processing/inputs/resolve.rs#L107) for the displayed status, [`live_demand`](../../crates/autolight-app/src/processing/queue/demand.rs#L169) or an actual submission for scheduling, and `input_is_current` for a retained old input. Keep these distinctions, since retained output may still be visible while reuse is forbidden.

Similarly, [descriptor](../../crates/autolight-gpui/src/tests/processing/signal_descriptors.rs#L377) and [event](../../crates/autolight-gpui/src/tests/processing/event_detection/region_filter/state.rs#L857) assertions fetch the currently installed output and immediately ask if it is that exact object. Use `computation_current` when testing the graph. Cover [descriptor](../../crates/autolight-app/src/processing/inputs/resolve.rs#L132) and [event](../../crates/autolight-app/src/processing/inputs/events.rs#L71) identity directly by retaining an `Arc` across replacement and checking old and new handles. These are public queries. Lack of production calls in this workspace alone is insufficient reason to delete them.

The [grid](../../crates/autolight-gpui/src/tests/processing/inputs/curves.rs#L101) and [pending parent](../../crates/autolight-gpui/src/tests/processing/inputs/curves.rs#L143) tests each assert `is_err()` and then immediately assert `!is_ok_and(...)` on the same lookup without a state change. Keep the first assertion. Where a fresh snapshot is expected, unwrap it once and compare its fields directly. Otherwise any lookup failure passes.

### 3. Nine of eleven malformed Beat Filter cases never invoke the filter

The [malformed events test](../../crates/autolight-analysis/src/tests/beat_filter_dsp.rs#L185) chains `from_columns(...).and_then(filter)` and accepts any error. I replayed its exact eleven mutations against the locked release libraries, observing each result separately.

| Case IDs | Input | Rejection observed |
| --- | --- | --- |
| 0, 1, 2, 3 | Mismatched lengths or both optional columns | Constructor, invalid columns |
| 5, 6, 8, 9, 10 | Negative, NaN or unsorted time, infinite or excessive score | Constructor, invalid row |
| 4, 7 | Energy Rise or a time equal to duration | Beat Filter, invalid scored point |

[Column tests](../../crates/autolight-analysis/src/tests/event_output.rs#L20) cover all nine constructor failure types. Construct the two admissible inputs with `unwrap()` **before** calling [Beat Filter](../../crates/autolight-analysis/src/event_detection/beat_filter.rs#L25). Assert rejection at that call. Keep capability, grid, threshold, tie, and cancellation cases. The public constructor intentionally accepts an event without knowing the consumer or track duration.

### 4. Three detector suites repeat sixteen curve constructor cases

[Curve Events](../../crates/autolight-analysis/src/tests/curve_events_dsp.rs#L242) checks seven malformed curves, [Regions](../../crates/autolight-analysis/src/tests/regions_dsp.rs#L167) five, and [Energy Changes](../../crates/autolight-analysis/src/tests/energy_changes_dsp.rs#L179) four. These assertions call only [`SignalCurve::new`](../../crates/autolight-analysis/src/signal_curve.rs#L24). The [curve suite](../../crates/autolight-analysis/src/tests/signal_curve.rs#L17) already covers the failure categories except a negative sample.

Add one below-zero sample there and drop the three duplicate blocks. Keep checks for detector settings and behavior on valid empty, short, clipped, or partial-bin inputs. A zero step can never arrive via a successfully constructed curve.

### 5. Several GPUI tests bypass or neutralize the edit they claim to test

[Manual entry](../../crates/autolight-gpui/src/controls/numeric_parameter/mod.rs#L56) rejects nonfinite and out-of-range values. The [form setter](../../crates/autolight-gpui/src/layers/inspector/form.rs#L109) ignores nonfinite values and clamps finite values. [`set_numeric_value`](../../crates/autolight-gpui/src/tests/support/settings.rs#L20) calls that setter directly and reconfigures controls. It sends no input event and requests no live work on its own.

- [Onsets](../../crates/autolight-gpui/src/tests/processing/onset_ui.rs#L180), [Sections](../../crates/autolight-gpui/src/tests/processing/section_ui.rs#L779), and [Changes](../../crates/autolight-gpui/src/tests/processing/event_detection/changes/ui.rs#L371) feed NaN through that helper. Unchanged output after a no-op says little about rejection by a job. Preserve the import, cue, and successful edit portions. Keep [actual typing, Enter, Escape, and blur](../../crates/autolight-gpui/src/tests/controls/numeric_parameter.rs#L108).
- The [section selector test](../../crates/autolight-gpui/src/tests/processing/section_ui.rs#L211) proves that one group clamps to two. Its dormant NaN sensitivity is never stored. Switch algorithms with a distinct valid value and verify it survives. [Headless projection](../../crates/autolight-app/src/tests/document/contracts.rs#L45) already covers genuinely invalid dormant settings.
- The [explicit rerun test](../../crates/autolight-gpui/src/tests/processing/live_analysis/events.rs#L22) writes 101 directly to a [0–100 field](../../crates/autolight-gpui/src/processing/event_detection/ui.rs#L170). Replacing NaN with 101 avoided the observed stall but still bypasses the editor. Keep the unchanged explicit rerun and inactive prominence assertions. Exercise the unavailable-parent error through the real queue. It occurs later than [invalid settings rejection](../../crates/autolight-gpui/src/processing/queue/workspace.rs#L53), so keep one direct admission test for unchanged generation on invalid programmatic submission. Cover [live intent invalidation](../../crates/autolight-gpui/src/processing/queue/workspace.rs#L165) with [three zero weights](../../crates/autolight-gpui/src/tests/app/document_ownership.rs#L110). Each [slider](../../crates/autolight-gpui/src/processing/energy_detection/ui.rs#L48) allows zero and [weighted Energy validation](../../crates/autolight-analysis/src/energy_detection/methods/settings.rs#L151) requires one positive value. Verify an earlier pending edit cannot publish.
- [`set_and_submit_events`](../../crates/autolight-gpui/src/tests/support/events_ui.rs#L13) replaces the entire configuration, allowing a NaN window or a [Changes](../../crates/autolight-gpui/src/tests/processing/event_detection/changes/state.rs#L106) or [Regions](../../crates/autolight-gpui/src/tests/processing/event_detection/regions/state.rs#L97) layer with a foreign detector. The [menu test](../../crates/autolight-gpui/src/tests/processing/event_detection/events/ui.rs#L115) already shows the real setter refusing the selection, then forces it anyway. Test the [compatibility matrix](../../crates/autolight-app/src/processing/inputs/events.rs#L111) headlessly and retain one submission check for an incompatible draft. In GPUI, assert that the refused selection keeps the published output and generation.

**Keep production admission checks.** [Document edits](../../crates/autolight-app/src/document/layers/edits.rs#L11) accept arbitrary Rust closures, and [constraints](../../crates/autolight-app/src/document/settings/mod.rs#L78) only adjust linked fields. Invalid programmatic drafts can exist. The cause of the earlier NaN stall remains unknown. I found no path from ordinary sensitivity edits to that injected state.

### 6. Beat fixtures introduce an infinite duration and put value tests in GPUI

Of 28 calls to [`publish_test_beats`](../../crates/autolight-gpui/src/tests/support/workspace.rs#L83), 21 supply `f64::INFINITY`. [Real publication](../../crates/autolight-gpui/src/processing/beat_detection/mod.rs#L131) reads the source duration. A [zero offset](../../crates/autolight-app/src/document/results/beats.rs#L96) ignores the bound, so this often has no effect. With a nonzero offset it can hide clipping at the right edge. Use the fixture source's duration by default and a matching finite track for offset tests. Retain the [fractional and one-frame UI cases](../../crates/autolight-gpui/src/tests/app/workspace_ui/imports.rs#L137).

The [invalid offset test](../../crates/autolight-gpui/src/tests/processing/beat_detection/state.rs#L350) builds a window, source, and job solely to call [`AnalysisState::set_offset_seconds`](../../crates/autolight-app/src/document/results/beats.rs#L55). Assert failure leaves the offset, run, and output identity unchanged beside [existing headless beat setup](../../crates/autolight-app/src/tests/document/review.rs#L37). The [malformed timestamp test](../../crates/autolight-gpui/src/tests/processing/beat_detection/state.rs#L153) calls a [test-only forwarding constructor](../../crates/autolight-app/src/document/results/beats.rs#L21). Move the assertion to analysis and include malformed downbeats. Both public input checks are useful.

## Production checks with an earlier guarantee

### 7. The live EQ receiver repeats the sender's ordering policy

[Channel construction](../../crates/autolight-playback/src/live.rs#L69) pairs a single producer and consumer for the same session with revision zero. [`offer_control`](../../crates/autolight-playback/src/live.rs#L133) accepts only that session and a strictly higher revision, updating the high-water mark before enqueueing. A full queue leaves one pending target. A later offer can only supersede it with a newer revision. [`flush`](../../crates/autolight-playback/src/live.rs#L141) is the only push site. FIFO order therefore makes the [receiver's rejection branch](../../crates/autolight-playback/src/live.rs#L191) unreachable, even under backpressure.

Remove that branch and the receiver's session field. Keep its installed revision for test observation only if needed. Preserve the sender check, the retirement capacity reservation, retirement of superseded and installed targets off the callback, and the shared receipt counter across seeks. [Backpressure](../../crates/autolight-playback/src/tests/playback.rs#L7), [receipt counting](../../crates/autolight-playback/src/tests/playback.rs#L137), and [callback allocation tests](../../crates/autolight-playback/src/tests/live.rs#L23) protect real hazards. This is a simplification, with no measured latency claim.

### 8. Checked event rows are validated again while being read and copied

[`DetectedEvents`](../../crates/autolight-analysis/src/event_detection/mod.rs#L64) has private columns. Construction and public appends enforce aligned rows, ordered finite starts, valid region ends, and mutually exclusive strengths and ends.

- [`range`](../../crates/autolight-analysis/src/event_detection/mod.rs#L205) needs an end column and a valid index. Once one column yields a row, the repeated numeric checks and a second fallible lookup add no protection. In [scored and region appends](../../crates/autolight-analysis/src/event_detection/mod.rs#L175), requiring the appropriate column already excludes the opposite one.
- [Region Filter](../../crates/autolight-analysis/src/event_detection/region_filter.rs#L22) copies an ordered subset into four vectors and then rechecks every retained row via `from_columns`. [Beat Filter](../../crates/autolight-analysis/src/event_detection/beat_filter.rs#L48) silently skips a winner if a checked push fails. The earlier full scan verifies kinds and duration even for losers. Winners are emitted in original order, scores are already valid, and the stored `f32` time round-trips through `f64` exactly.

Use one private operation to append a selected scored row and its parent index together. Reuse `append_time` to maintain equal-time metadata. Keep public checks for fresh floating-point candidates, including [rounding onto the excluded edge](../../crates/autolight-analysis/src/tests/event_output.rs#L61). Verify duplicate times, empty scored output, ties, parent indices, nested regions, cancellation, and [inside/outside membership](../../crates/autolight-analysis/src/tests/region_filter_dsp.rs#L26). Avoid introducing a second public constructor or unchecked indexing.

### 9. The private Energy stream rechecks every decoded sample

[Energy analysis](../../crates/autolight-analysis/src/energy_detection/methods/extract.rs#L16) creates its private stream from [`PcmReader`](../../crates/autolight-audio/src/pcm.rs#L17). The reader validates rate and channels, and [sample reads](../../crates/autolight-audio/src/pcm.rs#L87) fail on nonfinite or truncated data. [`read_chunks`](../../crates/autolight-analysis/src/pcm.rs#L6) invokes the consumer only after reading exactly `frames × channels` samples. Full bins also consume whole frames.

That leaves no production path to the stream's [second format validation](../../crates/autolight-analysis/src/energy_detection/methods/extract.rs#L51), [per-sample rejection](../../crates/autolight-analysis/src/energy_detection/methods/extract.rs#L89), or [incomplete final frame](../../crates/autolight-analysis/src/energy_detection/methods/extract.rs#L195). Drop the duplicate release checks. A debug assertion at finish can document alignment. Individual pushes may split frames in [chunking tests](../../crates/autolight-analysis/src/tests/energy_detection/methods.rs#L80).

The [private three-channel test](../../crates/autolight-analysis/src/tests/energy_detection/methods.rs#L66) duplicates [reader rejection](../../crates/autolight-audio/src/tests/pcm.rs#L98). Retain reader errors, fallible meter and FFT operations, final source validation, cancellation, and checks in public streams that accept raw slices. A corrupted file remains a real input.

### 10. A layer move scans for an insertion target that cannot pass earlier checks

[`move_indices`](../../crates/autolight-app/src/document/layers/tree.rs#L209) rejects any new parent in the moving subtree. [`placement_index`](../../crates/autolight-app/src/document/layers/tree.rs#L142) requires the insertion target's actual parent to equal that new parent. Every strict descendant has a parent inside the subtree. The root is explicitly exempt. No valid tree reaches “The insertion target is inside the moved branch.”

Remove that second subtree scan. The [higher-level move check](../../crates/autolight-app/src/processing/branches/placement.rs#L13) also repeats existence and parent-kind checks via `can_add_child`. Share only the remaining event-parent capability rule. Preserve the standalone add check, self-drop behavior, sibling enforcement, secondary dependency cycles, Adaptive Peaks restrictions, and audio lineage.

### 11. Immutable layer queries repeatedly handle the same record disappearing

[Record](../../crates/autolight-app/src/document/layers/record.rs#L64) and [binding](../../crates/autolight-app/src/document/layers/tree.rs#L197) lookups independently search the same vector. [Event parent capture](../../crates/autolight-app/src/processing/inputs/events.rs#L50) gets an event result and then handles the same parent disappearing. [Region capture](../../crates/autolight-app/src/processing/inputs/regions.rs#L38) and [curve capture](../../crates/autolight-app/src/processing/inputs/curves.rs#L36) do the reverse. [Graph traversal](../../crates/autolight-app/src/processing/graph/mod.rs#L184) looks up a dependency record and immediately searches again for its binding. [Applied settings comparison](../../crates/autolight-app/src/processing/inputs/queries.rs#L65) repeats [recipe lookup](../../crates/autolight-app/src/processing/graph/mod.rs#L32).

These are synchronous shared borrows. Derive a binding from the borrowed header and inspect the result on that record. Factor recipe creation around the same record only if it shortens the callers. Keep first-lookup failure, wrong payload type, empty output, and stale dependency identity separate. This argument stops at mutation or an asynchronous boundary.

### 12. Beat detection rescans admitted timestamps before fitting

[`Detection::from_events`](../../crates/autolight-analysis/src/beat_detection/mod.rs#L17) checks the same duration for both arrays, then checks timestamp bounds and strict ordering. [`fit_grid`](../../crates/autolight-analysis/src/beat_detection/grid_fit.rs#L12) immediately repeats duration and both beat-array checks.

Validate duration once in the constructor and share the slice predicate. Let that constructor call the private fitting body. Preserve the standalone public fitter's existing validation and downbeat behavior. Test the difference between malformed model output, which fails detection, and valid events with too little steady music, which should still be reviewable.

### 13. The import loop checks for a missing writer immediately after creating it

[Inside the loop](../../crates/autolight-audio/src/audio_import.rs#L40), an absent writer is initialized with `?`. Either construction fails and returns, or the writer exists. The following `ok_or("Audio contains no samples")` can never fail. Match on the option and borrow the existing writer or insert the newly constructed one. Keep the [post-loop check](../../crates/autolight-audio/src/audio_import.rs#L69) for a decoder that returned no chunks, plus format changes, truncation, decoder verification, and file identity checks.

[Waveform writer construction](../../crates/autolight-audio/src/source/writer.rs#L14) also validates rate and channels through [waveform features](../../crates/autolight-audio/src/frequency.rs#L57) and once more in [`in_cache`](../../crates/autolight-audio/src/source/writer.rs#L47). Only `raw` skips the builder. Moving the second pair to `raw` is reasonable if constructor ownership stays clear. Keep validation for callers supplying raw buffers.

### 14. Spectral novelty has a second group range and tests for unrepresentable counts

[Settings](../../crates/autolight-analysis/src/section_detection/dsp/settings.rs#L34) hold a `u8` group count. Both [score construction](../../crates/autolight-analysis/src/section_detection/dsp/profile.rs#L52) and [direct derivation](../../crates/autolight-analysis/src/section_detection/dsp/profile.rs#L94) resolve the active controls before building the [spectral key](../../crates/autolight-analysis/src/section_detection/dsp/profile.rs#L127). The [only production call](../../crates/autolight-analysis/src/section_detection/dsp/profile.rs#L200) widens an already validated 2–12 count. The private [`novelty` check](../../crates/autolight-analysis/src/section_detection/dsp/spectral.rs#L24) duplicates that range and its [test](../../crates/autolight-analysis/src/tests/section_detection/spectral.rs#L66) includes `usize::MAX`.

Keep the range in settings, add the lower failure alongside [the upper failure at 13](../../crates/autolight-analysis/src/tests/section_detection/settings.rs#L76), and drop the private error path. Use a valid count in the short-input cancellation test. Preserve cancellation before invalid settings at the public boundary and keep nonfinite checks after numerical transformations.

## Small local cleanups

These are worth folding into nearby work. None warrants new types, a new validation framework, or a separate optimization project.

| Site | Earlier guarantee and proposed cut |
| --- | --- |
| [Event preparation](../../crates/autolight-analysis/src/event_detection/prepared.rs#L63) | `new` validates settings, then `previous.matches` validates them again on the same curve. Use pointer identity and the existing private `settings_match` for that path. Keep validation in public `matches` and `detect`. Preserve [partial statistics reuse](../../crates/autolight-analysis/src/tests/event_preparation.rs#L160). |
| [Event](../../crates/autolight-analysis/src/event_detection/settings.rs#L256), [Energy](../../crates/autolight-analysis/src/energy_detection/methods/settings.rs#L141), [Section](../../crates/autolight-analysis/src/section_detection/dsp/settings.rs#L83), [BPM](../../crates/autolight-analysis/src/beat_grid.rs#L27), [curve samples](../../crates/autolight-analysis/src/signal_curve.rs#L33), and [strengths](../../crates/autolight-analysis/src/event_detection/mod.rs#L100) | An inclusive range with finite endpoints already rejects NaN and both infinities. Use `range.contains(&v)` alone. Keep finite checks for open-ended comparisons, arithmetic results, and timing without finite upper bounds. |
| [Regions](../../crates/autolight-analysis/src/event_detection/regions.rs#L60), [Beat Filter](../../crates/autolight-analysis/src/event_detection/beat_filter.rs#L22), [Region Filter](../../crates/autolight-analysis/src/event_detection/region_filter.rs#L22) | An allocated `Vec<f32>` has at most `isize::MAX / 4` elements. At most one raw span starts per sample. Progress expressions up to `4 * n`, or the sum of two such array lengths, fit `usize`. Use ordinary arithmetic. [Checkpoint](../../crates/autolight-analysis/src/event_detection/dsp.rs#L27) already handles a zero total. In the [test generator](../../crates/autolight-analysis/src/tests/region_filter_dsp.rs#L11), `0..n` never divides by `n` when it is zero. |
| [Spectrogram](../../crates/autolight-audio/src/spectrogram/dsp.rs#L120) | After the supported FFT lookup, the [smallest hop](../../crates/autolight-audio/src/spectrogram/mod.rs#L52) is 256 / 8 = 32. A successfully checked power-of-two multiple stays positive. Drop the positive filter at this call only. Keep overflow and unsupported-size errors. |
| [Playback buffer](../../crates/autolight-playback/src/playback/buffer.rs#L49) | The 8 MiB cap gives at least 1,048,576 frames for one or two channels. `.max(1)` on the quotient can never change it or prevent division by zero. |
| [SCNet statistics](../../crates/autolight-models/src/stem_separation/spectral.rs#L268) | [Encoding](../../crates/autolight-models/src/stem_separation/spectral.rs#L123) checks the fixed spectrum length before the sole production call. It always exceeds one. Replace denominator floors with `len` and `len - 1` if the [ignored reference test](../../crates/autolight-models/src/tests/stem_separation/native.rs#L115) also asserts its input has at least two frames. Preserve the silence stabilizer. |
| [Waveform spans](../../crates/autolight-gpui/src/timeline/waveform/theme.rs#L95) | Blue and RGB emit 0–1. [Three-band](../../crates/autolight-gpui/src/timeline/waveform/theme.rs#L138) emits increasing normalized pairs or a silence span. With only built-in mappings feeding [paint](../../crates/autolight-gpui/src/timeline/waveform/paint.rs#L67), check the [catalog](../../crates/autolight-gpui/src/tests/timeline/waveform/theme.rs#L34) for finite ordered bounds and retire the [fabricated NaN span](../../crates/autolight-gpui/src/tests/timeline/waveform/theme.rs#L101). Keep runtime sanitation if arbitrary mappings are part of the intended interface. |

## Checks I would keep

- [Section score reuse](../../crates/autolight-app/src/document/results/sections.rs#L32) resolves settings repeatedly, but each [public score operation](../../crates/autolight-analysis/src/section_detection/dsp/profile.rs#L75) can be invoked independently with a changed configuration. An unchecked parallel API costs more than these small checks. Revisit only if a single operation simplifies the whole caller.
- [Layer revision exhaustion](../../crates/autolight-app/src/document/layers/tree.rs#L230) is practically unreachable through ordinary moves. Removing it without an overflow policy risks reusing an old identity. No special UI fixture is warranted.
- [EQ ramp length](../../crates/autolight-audio/src/eq/dsp/processor.rs#L76) looks constant for imported files. Public [EQ compilation](../../crates/autolight-audio/src/eq/settings.rs#L223) allows [rates below 50 Hz](../../crates/autolight-audio/src/eq/mod.rs#L85), where the floor of one matters.
- [Inference outputs](../../crates/autolight-models/src/stem_separation/stream.rs#L40) come from a separate computation. A [public stem set](../../crates/autolight-models/src/stem_separation/mod.rs#L42) can contain [incompatible sources](../../crates/autolight-models/src/stem_separation/pcm.rs#L85). Retain shape, domain, and finiteness checks. Likewise keep file revalidation, real cancellation races, and wrong-token tests.

## Suggested order and verification

1. Replace the misleading tests first, especially the freshness helpers and invalid GUI edits. Confirm the positive case before exercising a rejection. Preserve a focused test for each actual failure mode.
2. Make the local production cuts with their owning tests. Check filtered rows and indices exactly, and compare Energy output across channel counts and chunk splits.
3. Isolate the live EQ change so ordering, worker retirement, and callback allocation checks are easy to review. Run the [workspace gates](../PROCESS.md#verification) after implementation.

**Audit baseline.** The final focused locked release run passed 131 tests across six crates. The separate Beat Filter probe used the same release libraries and the original mutation loop, with separate matches for construction and filtering. No application or test code changed. These checks establish current behavior. The proposed removals have yet to be tested. The full workspace gate and ignored native tests were outside this report-only pass.

<details>
<summary>Reproduce the focused test selection</summary>

```sh
cargo test --workspace --release --locked --quiet -- --test-threads=4 \
  beat_filter_dsp checked_columns curve_rejects_invalid_timing signal_freshness \
  explicit_analysis_reruns invalid_settings_do_not_replace_output invalid_authored_settings \
  numeric_parameter_manual_entry energy_changes_ui_invalid energy_rejects_more_than_stereo \
  layer_drag eq_live audit_live_eq invalid_group_counts region_filter_membership \
  spectrogram_dsp_rejects_changed_audio curve_events_dsp_invalid grid_fit region_filter_dsp \
  energy_changes_dsp regions_dsp live_eq job_transitions graph_invalidation input_facts \
  section_projection direct_section_results event_snapshot_reuse curve_input_ \
  section_selector stale_section_jobs typed_reader_ eq_control_latency audit_pcm_buffer \
  rms_uses_channel_power invalid_events_are_rejected nested_analysis \
  history_reuses_late_filter resolution_uses_only_active selection_edits_reuse \
  window_and_region_threshold transform_silence rectangular_and_hann themes_cover_the_same \
  invalid_offset_leaves timing_offset_reapplies replacement_import_offset_extrema \
  region_filter_state_source_switch curve_events_state_queued_parent \
  energy_changes_state_invalid region_filter_state_first_publication \
  curve_events_ui_mode_history
```

</details>
