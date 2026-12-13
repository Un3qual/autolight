# Rust complexity review · 11 December 2026

**Implemented through `f9e68f06`.** All 14 findings were applied. The original review and source line numbers below refer to `9582814e`. Use `git show 9582814e:<path>` for the historical source.

| Findings | Commit | Change |
| --- | --- | --- |
| 4, 13 | `10fb377e` | Share the EQ message and checked PCM domain comparison. |
| 11, 14 | `e3639611` | Check stored results directly and move fixture dependencies to development scope. |
| 1, 8, 12 | `a7ed74a3` | Require job kinds and active origins, publish concrete values and test real layer lifecycles. |
| 3 | `c76ec4cf` | Replace 57 manual synchronization gates with one-shot channels. |
| 2, 5, 9 | `654af0a1` | Read document settings directly, submit the existing draft and format a single settings projection. |
| 6, 10 | `7cbe60b9` | Keep continuation local to stems and pass typed menu choices. |
| 7 | `f9e68f06` | Store one source variant per curve and project the existing serialized provenance on capture. |

The Rust diff against `df6c0d6a` adds 1,311 lines and removes 1,488 across 101 files, including tests. This is a net reduction of 177 lines. No performance claim follows from the count.

**Rust API changes** — Workspace consumers now use `Jobs::begin` with an origin, checked publication with a concrete result, `curve_result` and `CurveSource`, typed Density and Balance requests, and `PcmReader::matches_domain`. The stem disposition is private to GPUI. Energy and onset result shortcuts are test-only. External Rust callers may need source changes. The serialized producer types remain unchanged.

**Verification** — All [workspace gates](../PROCESS.md#verification) passed at `f9e68f06` with 1,202 release tests passing and 44 ignored. The separately selected silent native playback check passed with zero stream errors and zero EQ capture drops. No listening test or timing comparison was performed.

## Original review

Reviewed `9582814e` after the [previous fixes](2026-12-11-rust-review.md). The first review prioritized observable failures. This pass asks which code can disappear while every current behavior stays the same. The strongest production change is to make a completed curve describe exactly one producer. The lowest-risk starting point is the EQ message.

## Ranked cuts

Ranked by estimated net deletion, including test migration. These are review estimates. The design changes below the table have no line-count target. No implementation or timing result is assumed.

| Rank | What to remove and what takes its place | Estimated net |
| --- | --- | ---: |
| 1 | **delete** the parallel test task (`crates/autolight-gpui/src/tests/support/task.rs:4`) and exercise actual job and layer transitions in the headless app. | 105 lines |
| 2 | **yagni** remove four [generated settings forwards](../../crates/autolight-gpui/src/layers/settings.rs#L25) and seven thin query wrappers. Use the existing document and query APIs. | 30 lines |
| 3 | **shrink** replace the [handwritten test future](../../crates/autolight-gpui/src/tests/support/gate.rs#L12) with the existing `futures::channel::oneshot`. | 25 lines |
| 4 | **shrink** send [the existing EQ control](../../crates/autolight-playback/src/playback/mod.rs#L25) intact through the bounded queue. Delete the parallel target and argument unpacking. | 25 lines |
| 5 | **yagni** remove the [event submission round trip](../../crates/autolight-gpui/src/processing/event_detection/workspace.rs#L11). Keep setting injection in fixtures. | 20 lines |
| 6 | **shrink** keep [the stem handoff](../../crates/autolight-gpui/src/processing/stem_separation/mod.rs#L279) local to stems. Drop a generic return type from both worker runners. | 10 lines |

**How the estimate was made.** The test-task group spans 205 lines with about 100 allowed for replacement coverage. The delegation group spans 45 lines with 15 allowed for longer call sites. The 36-line gate needs a short channel adapter. The EQ and event cuts allow for test constructors, input checks and test setup. The stem estimate retains an explicit stage distinction. Actual formatting and fixture changes could move these numbers substantially. Three dependency declarations can move to development scope. No package leaves the workspace.

## Why these cuts work

### 1. Tests have their own application model

Task (`crates/autolight-gpui/src/tests/support/task.rs:4`) combines a real `Job` and `Completed<T>`, implements `Deref`, and defines its own clear, finish and restore behavior. It skips the actual layer store, captured origin, checked publication and history reconciliation. The removal test (`crates/autolight-gpui/src/tests/processing/onset_detection/state.rs:67`) removes an entry from a local `HashMap`, then conditionally delivers the result only if the entry is still present. The next test mentions a selected duplicate without setting any document selection. A change to the real removal or selection implementation cannot affect either assertion.

Replace the five onset tests (`crates/autolight-gpui/src/tests/processing/onset_detection/state.rs:11`), [event case](../../crates/autolight-gpui/src/tests/processing/event_detection/events/state.rs#L14) and [section case](../../crates/autolight-gpui/src/tests/processing/section_detection/mod.rs#L155) by extending [job transitions](../../crates/autolight-app/src/tests/processing/job_transitions.rs#L160) and the [public application tests](../../crates/autolight-app/tests/application_boundary.rs#L28). Keep one real duplication/removal scenario that checks shared output identity, independent tokens, selected layer and late delivery. Preserve the event-specific feedback assertion and the section run counter. Use actual layer kinds for feedback. Keep GPUI tests that exercise the scheduler.

There is a second opportunity here. [The test named typed publication](../../crates/autolight-app/src/tests/processing/job_transitions.rs#L217) uses `publish_fixture`, which accepts a closure choosing the destination. Use `check_completion` and `publish` for tests of the publication contract. Keep direct fixture installation for arranging unrelated scenes. There are 41 GPUI test calls to `publish_result`, so converting them all would create needless churn.

### 2. GPUI mirrors operations it does not own

The [settings macro](../../crates/autolight-gpui/src/layers/settings.rs#L25) repeats the four names and return types already supplied by [the document](../../crates/autolight-app/src/document/layers/record.rs#L142). Replacing `v.detector_settings(id)` with `v.layers.detector_settings(id)` removes a macro and a second place to edit every signature. Keep `Workspace::edit_settings`, which actually coordinates history, scheduling and notifications.

I counted 24 same-name `self.input_queries()` forwarding methods across GPUI, including five test-only methods. Start with the seven that each have only one or two additional call expressions in non-test files. These are [computation_recipe and origin_inputs_current](../../crates/autolight-gpui/src/processing/graph.rs#L9), [direct_dependents and region_dependent_roots](../../crates/autolight-gpui/src/processing/graph/workspace.rs#L9), [audio_from_parent_ref and input_is_current](../../crates/autolight-gpui/src/processing/inputs/resolve.rs#L90), and live_demand (`crates/autolight-gpui/src/processing/queue/demand.rs:1`). The last removes an entire module. Keep the constructor for the borrowed queries, avoid holding it across edits, and leave frequently used conveniences such as `analysis_source` alone. No new trait or forwarding macro is needed.

### 3. One sender, one waiter

The test [Gate and Wait](../../crates/autolight-gpui/src/tests/support/gate.rs#L12) implement a one-use signal with an atomic flag, mutex, stored waker and manual `Future::poll`. Across 17 GPUI test files there are 57 constructions, 57 boxed waits and 57 releases. The [scheduler example](../../crates/autolight-gpui/src/tests/processing/live_analysis/scheduler.rs#L43) and [two independent EQ gates](../../crates/autolight-gpui/src/tests/processing/eq/state.rs#L797) need individual signals. The existing jobs already accept boxed futures.

Return a release handle and a boxed wait future from one test helper using the existing futures dependency. Move the future into the slot. Allow a release after a cancelled worker has dropped the receiver. Make a dropped sender distinguishable from a deliberate release so a missing release cannot make a test pass. Preserve release before first poll and the four permanently pending fixtures.

### 4. One EQ edit, two copies of its schema

[EqControl](../../crates/autolight-playback/src/playback/mod.rs#L25) and [Target](../../crates/autolight-playback/src/live.rs#L44) carry the same session identity, revision, plan, audition, request time and shared receipt counter. [Initial setup](../../crates/autolight-playback/src/playback/worker.rs#L47) and [subsequent updates](../../crates/autolight-playback/src/playback/worker.rs#L138) each unpack all six fields. [The sender](../../crates/autolight-playback/src/live.rs#L121) immediately repacks them. The only representation change is unwrapping `EqSessionId` into an integer.

Use one crate-private message and take it by value in `Sender::offer_control`. Compare typed session IDs, keep the public ID opaque and let tests build a message with a helper. Keep the worker's pending value, both retirement queues and the shared first-receipt counter. Verify [stale offers](../../crates/autolight-playback/src/tests/playback.rs#L7), [receipt across seeks](../../crates/autolight-playback/src/tests/playback.rs#L137) and [no callback reclamation](../../crates/autolight-playback/src/tests/playback.rs#L1007). The queue and retired objects serve independent purposes.

### 5. An Analyze action should submit the existing draft

[The sole production caller](../../crates/autolight-gpui/src/processing/event_detection/workspace.rs#L11) reads the current effective settings and immediately passes them to [request_event_filter](../../crates/autolight-gpui/src/processing/queue/workspace.rs#L53) or [request_curve_events](../../crates/autolight-gpui/src/processing/queue/workspace.rs#L204). Each reads the same draft, compares it with its argument and can reconstruct the entire draft from the argument. There is no intervening edit. All other direct calls are in tests, five and nineteen respectively. The [demand path](../../crates/autolight-app/src/processing/queue/demand.rs#L168) already resolves settings for the work.

For a valid, compatible Adaptive Peaks draft with no import in progress, the explicit action reaches **nine source-level validations** before worker dispatch. The action, the submission comparison, [intent capture](../../crates/autolight-gpui/src/processing/queue/workspace.rs#L113) and demand each resolve the draft. Each resolution validates in [AdaptivePeakSettings::new](../../crates/autolight-analysis/src/event_detection/settings.rs#L167) and again at the end of [Config::settings](../../crates/autolight-app/src/document/settings/events.rs#L112). The curve submission helper adds one more direct validation. This count describes the control flow. It makes no claim about optimized CPU cost.

Expose a narrow explicit submission function taking the ID and context. Keep early validation and detector compatibility before any history or invalidation effects. Let tests that need a different input set up the draft explicitly. Preserve the distinct Region Filter live-edit route, explicit re-analysis of unchanged settings, and existing error feedback. Check inactive values with the [draft test](../../crates/autolight-app/src/tests/document/settings.rs#L4). Avoid reconstructing the draft from an active variant just to run it.

Within `Config::settings`, build the adaptive value from its two public fields and use the common final validation once, as for the other variants. Keep the standalone validating constructor for other callers. Resolve intent and work from the same normalized settings where possible, preserving the invalid-intent state even when demand fails. Avoid caching a second copy in the workspace.

### 6. Stem continuation has leaked into the general executor

[Disposition](../../crates/autolight-app/src/processing/jobs/outcome.rs#L21) wraps `Outcome` or signals `Continuing`. Only the stem path constructs the latter. Both [generic worker functions](../../crates/autolight-gpui/src/processing/jobs/worker.rs#L30) accept `D: Into<Disposition>`. At the only generic consumption site, the code converts the result and immediately calls `.outcome()`. The [cached path](../../crates/autolight-gpui/src/processing/stem_separation/mod.rs#L132) also discards the distinction. Two stem tests explicitly inspect it.

Let general callbacks return `Outcome`. Translate a continuing inference into its successful **stage** outcome at the stem adapter, retaining a stem-local distinction where tests observe it. This removes generic plumbing without recording a completed audio publication early. Verify the same lease survives [instrumental handoff](../../crates/autolight-gpui/src/tests/processing/stem_separation.rs#L124), the inference span closes once and the subsequent mix publishes the final audio.

## Design decisions worth simplifying

These findings address how much a maintainer has to know to make a change. They may be worth doing even if the diff is line-neutral.

### 7. Give each completed curve one runtime representation

**Highest design payoff.** [CurveAnalysis](../../crates/autolight-app/src/document/results/curves.rs#L8) independently stores a serialized [producer](../../crates/autolight-app/src/document/provenance/curves.rs#L10) and a [numerical basis](../../crates/autolight-app/src/document/results/descriptors.rs#L63). My previous fix added a 29-line `matches_layer` table to recognize the four supported combinations. Four accessors still use `unreachable!` to recover facts that callers must establish elsewhere. The result-accessor macro also supplies three specialized names alongside the general curve accessor.

Keep the common curve and audio provenance. Use one runtime enum for the remaining data.

| Variant | Data owned by that variant |
| --- | --- |
| Strength | Processor and version |
| Energy | Shared features, effective config and optional grid |
| Density | Event snapshot, density config and shared event-series provenance |
| Balance | Shared features and balance config |

Replace the two runtime fields with the variant and use it to identify the producing layer kind. Keep the destination check on publication. Match on variants where typed data is needed instead of calling partial accessors. Project the existing serialized producer when [capturing downstream provenance](../../crates/autolight-app/src/processing/inputs/curves.rs#L80). Keep shared density metadata and the [cross-producer feature reuse](../../crates/autolight-gpui/src/processing/energy_detection/features.rs#L13). Do not serialize numerical profiles or make the ready check construct a new event series.

This changes public Rust fields and touches [queued capture](../../crates/autolight-app/src/processing/queue/demand.rs#L208), [applied recipes](../../crates/autolight-app/src/document/results/mod.rs#L116), [currentness](../../crates/autolight-app/src/processing/graph/mod.rs#L118) and [reuse after restoration](../../crates/autolight-app/src/processing/graph/restore.rs#L25). Check all four producers, cross-kind rejection, retained handles, clipboard JSON and undo. A change that adds a third discriminator while keeping both original fields would increase complexity.

### 8. Let a job have a kind and an active worker have an origin

[Job](../../crates/autolight-app/src/processing/jobs/state/mod.rs#L24) derives `Default` with an optional kind. [All three store entry paths](../../crates/autolight-app/src/processing/jobs/state/mod.rs#L243) create named jobs or preserve an existing named EQ job. The only origin-free `begin_with` call is [Job::begin](../../crates/autolight-app/src/processing/jobs/state/mod.rs#L89). Normal [scan](../../crates/autolight-app/src/processing/jobs/state/mod.rs#L258) and [queued](../../crates/autolight-app/src/processing/jobs/state/queue.rs#L142) starts both have an origin. The workspace calls the raw, no-argument job start from tests.

After migrating the fixtures, remove `Job::default()` from the normal API. Store a required `LayerKind` in `Job` and a required `Arc<Origin>` in `Active`. Keep `Option<Active>` for idle jobs, `Option<Arc<Request>>` for queued work, and an optional *document* origin for uncomputed results. Change the raw test starts to create actual origins. This is a source-breaking Rust API cleanup. Check external consumers before removing public entry points. Preserve feedback, EQ generation on duplication, and cancellation of an occupied EQ worker during restoration.

### 9. Use the settings enum the diagnostic code already has

[The snapshot builder](../../crates/autolight-gpui/src/diagnostics/snapshot.rs#L110) iterates records and asks seven accessors in succession which settings exist. The first four project the whole [effective settings enum](../../crates/autolight-app/src/document/settings/mod.rs#L24), turn a nonmatching variant into a missing-settings error, and discard it with `.ok()`. The record already identifies the variant.

Match once on `l.settings.effective()`. Preserve the three description formats, section debug output, EQ JSON, separation and stem debug output, and the empty fallback for invalid drafts, beats and unset settings. Keep the separate Region Filter source suffix. A new variant will then have one obvious formatting decision.

### 10. Pass typed values through the stem menu

[The selector](../../crates/autolight-gpui/src/processing/stem_separation/ui.rs#L11) accepts a boolean to choose between models and stems. It erases models into string IDs and then searches `Model::ALL` and unwraps the result to get the original model back. [The menu](../../crates/autolight-gpui/src/layers/menu.rs#L58) already accepts any cloneable value.

Build the two menus with separate typed option iterators. Pass `Model` directly in one and the [static output ID](../../crates/autolight-models/src/stem_separation/catalog.rs#L34) in the other. Use strings for element IDs and convert the stem ID to owned text when saving settings. Keep reading the current settings inside the activation callback so selecting one field preserves edits to the other. Keep keyboard activation and the lazy Instrumental option. There is no need for another selector trait.

### 11. Separate stored-output validation from checking a supplied handle

Both [descriptor_current](../../crates/autolight-app/src/processing/inputs/resolve.rs#L138) and [event_output_is_current](../../crates/autolight-app/src/processing/inputs/events.rs#L71) fetch a result, compare its address with a supplied reference and then ask `computation_current`. Every production caller just fetched that same result from the same immutably borrowed document. This includes [stale display](../../crates/autolight-app/src/processing/inputs/resolve.rs#L107), [the event parent](../../crates/autolight-app/src/processing/inputs/events.rs#L35) and [region selection](../../crates/autolight-app/src/processing/inputs/regions.rs#L46).

Use `computation_current(id)` for these local checks after establishing the required output exists. Preserve the different empty-state policies. A missing descriptor has no stale output, while missing events count as stale here. Keep identity checks for independently supplied or retained handles. The public helpers can stay if external consumers need that stronger check.

### 12. Remove test convenience from the production result protocol

[Completed::publish](../../crates/autolight-app/src/document/results/mod.rs#L40) accepts `Option<T>` and returns whether its argument was present. All four ordinary [installation branches](../../crates/autolight-app/src/processing/jobs/publication.rs#L79) that use it pass `Some(output)` after success has already been established. The optional argument chiefly accommodates Task::finish (`crates/autolight-gpui/src/tests/support/task.rs:26`) turning a result into an option.

After removing that fixture, let `Completed` install a value and advance the run. The installer should decide whether the destination was present and compatible. Preserve the existing shared audio handle. Do not replace the optional argument with a second fallible API. Audit direct public callers before narrowing this signature. The same review should remove the unused generated `stems_result_mut` if the public API can change. The [accessor macro](../../crates/autolight-app/src/document/results/mod.rs#L183) currently emits that method even though no tracked Rust file uses it.

### 13. Share the checked PCM domain comparison

[PcmReader::new](../../crates/autolight-audio/src/pcm.rs#L18) already establishes float32 format, valid sample rate and supported channels. [DecodedAudio::open_pcm](../../crates/autolight-audio/src/source/mod.rs#L199) checks expected rate, channels and sample count. [Playback](../../crates/autolight-playback/src/playback/stream.rs#L30) instead hands a spec and sample count to [WaveformSource::matches_pcm_domain](../../crates/autolight-audio/src/source/mod.rs#L245), which repeats the format test and spells the frame calculation differently.

Put the comparison against expected rate, channel count and frames on the checked reader, using checked multiplication. Both paths can call it while retaining their own error messages. Keep the header probe, reader injection, file-version validation and post-read validation. Preserve the full format check for any public helper that still accepts arbitrary raw specs. Test padded float, wrong rate, mismatched channel or sample counts and an exact endpoint seek.

### 14. Scope fixture dependencies to tests

[Analysis](../../crates/autolight-analysis/Cargo.toml#L14) only references `hound` and `serde_json` in five test files each. [App](../../crates/autolight-app/Cargo.toml#L21) references `serde_json` in four test files. Move those three declarations to the respective `[dev-dependencies]` sections. Keep production dependencies in the other crates. Check each affected library in isolation and then run workspace tests. The direct dependency lists get smaller even though the workspace still needs both packages.

## Boundaries and verification

Keep the borrowed demand and owned request types. A readiness query should not have to retain a full worker snapshot. Keep the [restore rejection loop](../../crates/autolight-app/src/processing/graph/restore.rs#L39), since a secondary dependency can be restored later in document order. Keep bounded callback retirement and independent stem subscriptions. Each of these mechanisms expresses a real lifetime or ordering constraint.

The inventory covered 496 tracked Rust files across six crates. I checked definition and call counts with source searches, read the paths above, inspected feature and test gates, and checked direct dependencies with `cargo metadata --locked --offline --format-version=1 --no-deps`. Textual counts describe this checkout only. Public APIs can have consumers outside the workspace. No changes to Rust code or manifests were made. No tests were run against the proposed replacements.

**Suggested first batch** — Unify the EQ control message and run the locked release playback suite. Keep the larger curve representation change separate. Run the [workspace gates](../PROCESS.md#verification) for changes crossing crate boundaries.

The six ranked cuts could remove about 215 lines net. No whole-workspace dependency removal is projected.
