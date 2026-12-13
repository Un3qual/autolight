# Autolight Rust code review · 11 December 2026

**Follow-up completed at `b1b344a4`.** The review below records the original behavior, proposed repairs and line numbers at `473a3445`. The following commits cover the nine reproduced findings and seven simplification groups.

| Findings | Commit | Change |
| --- | --- | --- |
| 1, 2, 4, 10 | `05936d10` | Drain the last frame, preserve frame-aligned seeks, stop paused EQ polling and keep decoder errors on the worker. |
| 6, 8, 9 | `0113595c` | Reject undispatched stem work, resolve nested regions and cancel detector tests at known progress. |
| 3, 14 | `b256c2aa` | Count distinct suggestions by selected index and move prepared provenance into cues. |
| 5, 7, 16 | `b350095d` | Check completions in the headless app, align Density readiness with demand and initialize job kinds consistently. |
| 11, 12, 16 | `2582731a` | Project drag layouts, reuse destinations and borrowed records, retire jobs once and allocate IDs directly. |
| 13, 15 | `d1d7a0d0` | Defer Region Filter choices, share typed options and section edits, and remove four redundant clones. |
| 16 | `b1b344a4` | Hash the open import descriptor and build snapshots from a single stage definition. |

See the [publication API](../ARCHITECTURE.md#document-and-processing) and [follow-up evidence](../evidence/README.md#rust-review-follow-up). The serialized lineage layout and legacy description fallback remain compatible. Appending a stage still copies the previous stages. A different storage model would need evidence from deep processing chains. Style-only rewrites and a permanent layer index were left out.

## Original assessment

Reviewed [`473a3445`](https://github.com/Un3qual/autolight/commit/473a344590a72ef51f105c20fa3e055daa5d8717), the merge of #16. This review covers the six Rust crates. It inventories all 495 Rust files under `crates/`, runs workspace checks and traces selected paths from callers to storage, workers and consumers. It does not claim line-by-line coverage.

**Fix the callback's terminal read first.** In five forced mixer runs, the player emptied one frame early and the transport still reported playback. The smallest independent cleanup is removing the lock around the worker's own decoder error.

Three patterns account for most of the avoidable complexity.

- **Rules split across callers.** Cue acceptance and review disagree on identity. Headless callers must reconstruct the GUI's checks to publish a result safely. Put each rule beside the operation that needs it. See findings 3, 5, 7 and 8.
- **Ownership obscured by indirection.** A future can retain the only sender it awaits, a worker locks its own data and an owned batch borrows its values just to clone them. See findings 6, 10 and 14.
- **Repeated work inside UI updates.** Drag previews clone records, playback searches for records it already has and a closed menu builds its choices. Start with [the existing iteration and rendering boundaries](#11-stop-rebuilding-the-document-for-an-unchanged-drag-destination) in findings 11–13.

| Order | Finding | Evidence | Scope |
| --- | --- | --- | --- |
| P1 · [1](#1-final-audio-can-be-left-in-the-ring) | Final audio can be left in the ring | Forced interleaving | Playback |
| P2 · [2](#2-frame-aligned-seeks-can-land-one-frame-early) | Exact seeks can replay a sample frame | Three WAV fixtures | Playback and cue navigation |
| P2 · [3](#3-accepted-cues-and-pending-counts-disagree) | Accepted events still appear pending | Headless reproduction, inspector trace | Review UI |
| P2 · [4](#4-paused-eq-can-keep-the-worker-awake) | Paused EQ retries work that cannot advance | Instrumented mixer | Idle worker |
| P2 · [5](#5-publication-allows-incompatible-results) | Wrong producer accepted, later query panics | Public consumer | Headless app |
| P2 · [6](#6-a-stem-request-can-wait-for-itself) | A request can own the work it is waiting on | Future polling | Models API |
| P3 · [7](#7-density-has-two-readiness-rules) | Density readiness disagrees with demand | Public consumer | Headless app |
| P3 · [8](#8-nested-regions-have-two-membership-rules) | Nested region lookup disagrees with filtering | Public consumer | Analysis API |
| P3 · [9](#9-a-cancellation-test-races-its-worker) | Test depends on observing a transient value | Release suite failure | Analysis tests |

P1 warrants the next fix. P2 has a concrete failure or recurring cost with a narrower trigger. P3 concerns less common inputs, diagnostics or test reliability. [Items 10–16](#simplifications) are code review recommendations. Their order reflects confidence and likely payoff, with no assumed speedup.

## Reproduced findings

### 1. Final audio can be left in the ring

[playback/playback/buffer.rs:16–31](../../crates/autolight-playback/src/playback/buffer.rs#L16-L31) · [playback/playback/buffer.rs:99–120](../../crates/autolight-playback/src/playback/buffer.rs#L99-L120) · [playback/playback/worker.rs:155–166](../../crates/autolight-playback/src/playback/worker.rs#L155-L166) · [playback/playback/worker.rs:382–418](../../crates/autolight-playback/src/playback/worker.rs#L382-L418)

`BufferedStream::next` reads slot availability before reading the end flag. Starvation can expose the following sequence.

1. The consumer sees fewer samples than a frame.
2. The writer pushes the final frame, exhausts its iterator and stores EOF with release ordering.
3. The consumer acquires EOF and returns `None` based on the old count.

Acquire orders subsequent reads. It cannot refresh the count already read. Rodio advances past the ended source. The worker checks the seek offset plus **delivered** samples against the WAV length, so it can keep reporting playback short of the end. The seek-and-drain fix already in this revision relies on the callback delivering all queued samples.

**Probe.** In an isolated copy insert a one-shot call to the actual writer's `fill` immediately after the slot check on an empty 48 kHz stereo buffer. Feed `[0.75, -0.75]` and keep the producer alive. The first call returned `None` with two slots readable, zero consumed, EOF true and no abandonment. This demonstrates the interleaving. Its frequency on a device is unknown.

**Transport consequence.** A second probe used the actual worker, injected Rodio mixer and an 8,193-frame stereo WAV at 48 kHz. Hold the worker after its first snapshot until the callback sees the initial 8,192 frames run out. Let the worker refill and publish EOF before continuing the short-read branch. In five of five forced runs the player was empty at frame 8,192 and both desired and reported playback remained true through eight worker publications, without an error. In five paired trials with the recheck, both flags cleared at frame 8,193. Only the test harness used synchronization to control the order.

**Repair.** On a short read that also observes EOF or abandonment, check for a complete frame again before ending. Continue normal delivery if one is present. The trial returned `0.75`, `-0.75`, then `None`. Keep the usual path to one slot check, silence on transient starvation and no waits or allocations in the callback. Add a deterministic interleaving test alongside [playback/tests/playback.rs:601](../../crates/autolight-playback/src/tests/playback.rs#L601) and [playback/tests/playback.rs:694](../../crates/autolight-playback/src/tests/playback.rs#L694). Cover mono, stereo, an initial partial frame, permanent exhaustion and exact transport restart.

### 2. Frame-aligned seeks can land one frame early

[audio/source/mod.rs:271](../../crates/autolight-audio/src/source/mod.rs#L271) · [playback/playback/stream.rs:37–45](../../crates/autolight-playback/src/playback/stream.rs#L37-L45) · [gpui/annotations/browser/mod.rs:281–290](../../crates/autolight-gpui/src/annotations/browser/mod.rs#L281-L290) · [gpui/app/workspace/transport.rs:20–24](../../crates/autolight-gpui/src/app/workspace/transport.rs#L20-L24)

The browser converts a cue frame to seconds. The decoder floors seconds times the rate. Floating-point division followed by multiplication sometimes yields the value immediately below the original integer. Clamping seconds to duration still allows the same error at the exact endpoint.

| Stereo fixture rate | Frames | Start frame at `source.duration_seconds()` | First sample |
| ---: | ---: | ---: | ---: |
| 8,000 | 8,001 | 8,000 | 0.25 |
| 44,100 | 44,109 | 44,108 | 0.25 |
| 48,000 | 48,005 | 48,004 | 0.25 |

**Repair.** Preserve exact frame destinations where available. For the seconds boundary, a small trial took the nearest integer only when dividing it by the rate reproduced the clamped seconds exactly. Otherwise it kept `floor`. All three real `WavStream::open` probes then yielded `None`. A blanket round would change fractional scrubbing. Test frame round trips, zero, beyond-end clamping, 0.7319 seconds at 8 kHz (5,855) and 8,000.9 frames (8,000). Keep this conversion test independent of the post-seek drain test.

### 3. Accepted cues and pending counts disagree

[app/document/cues/suggestions.rs:111–173](../../crates/autolight-app/src/document/cues/suggestions.rs#L111-L173) · [app/document/cues/acceptance.rs:87–110](../../crates/autolight-app/src/document/cues/acceptance.rs#L87-L110) · [gpui/layers/inspector/view.rs:138–147](../../crates/autolight-gpui/src/layers/inspector/view.rs#L138-L147) · [gpui/layers/inspector/view.rs:400–429](../../crates/autolight-gpui/src/layers/inspector/view.rs#L400-L429)

Insertion deduplicates by event identity, including the event name, start and optional end. Multi-selection review visits accepted keys and tests only the **first** row at a matching time. Single-selection review also converts the index back to a timestamp. The inspector then subtracts unique accepted keys from a count of raw rows. These operations count different things.

**Probe.** Publish three scored peaks at `[0.5, 0.5, 1.0]`, select zero-based indices `1..3`, prepare and accept. Two cues were inserted. The count reported one, the single second row reported one, and repeating the multi-selection inserted zero. Selecting all three also leaves a phantom pending row by subtraction even if matching searches every equal-time row. The [existing duplicate case](../../crates/autolight-gpui/src/tests/processing/event_detection/beat_filter/ui.rs#L536-L592) exercises seven rows and six unique insertions.

**Repair.** Count pending **distinct selected keys** using the same identity as insertion. Keep the raw selected count for row display. Build keys from the actual selected indices, including range ends. Restrict extra comparisons to equal-time groups or recompute on changes to selection, run and cue state to avoid a full selection walk on each paint. Test disjoint selections, equal starts with different ends or names, repeat acceptance, undo and the inspector's disabled “Accepted” state. Preserve cross-run deduplication.

### 4. Paused EQ can keep the worker awake

[playback/playback/worker.rs:251–281](../../crates/autolight-playback/src/playback/worker.rs#L251-L281) · [playback/playback/worker.rs:364–381](../../crates/autolight-playback/src/playback/worker.rs#L364-L381) · [playback/live.rs:139–199](../../crates/autolight-playback/src/live.rs#L139-L199) · [gpui/processing/eq/workspace.rs:9–32](../../crates/autolight-gpui/src/processing/eq/workspace.rs#L9-L32)

An EQ sender keeps the latest update when the bounded queue fills. A pending update alone enables the 8 ms timed wake. While paused, Rodio emits silence without pulling the inner source. The receiver cannot drain its queue, so each retry can leave exactly the same work pending.

**Probe.** Install paused stereo EQ on the injected mixer. Send two updates, waiting for a worker publication after each. Pull 1,024 mixer samples and sleep 10 ms, twenty times. An instrumented run counted 24 additional worker publications and zero revisions received. Removing pending EQ alone as a reason to poll produced zero additional publications. Both runs delivered the latest revision (4) after Play. These are observations of worker activity, with no CPU or battery estimate.

**Repair.** Let playback drive periodic retries. Keep explicit wakes on new revisions, Play, shutdown and device loss, and the separate timed reclamation of retired audio. Verify queue saturation while paused, latest-plan delivery on resume, replacement and prompt retirement. Check sender failure handling before deleting any now-unused predicate.

### 5. Publication allows incompatible results

[app/processing/jobs/state/mod.rs:135–167](../../crates/autolight-app/src/processing/jobs/state/mod.rs#L135-L167) · [app/processing/jobs/state/mod.rs:328–370](../../crates/autolight-app/src/processing/jobs/state/mod.rs#L328-L370) · [app/document/results/curves.rs:9–51](../../crates/autolight-app/src/document/results/curves.rs#L9-L51) · [app/processing/queue/demand.rs:230–241](../../crates/autolight-app/src/processing/queue/demand.rs#L230-L241)

`finish_with` checks token identity and cancellation. `publish` lets the caller pick a mutable result slot and `publish_with` gives the installer the entire layer collection. Several producers share the same Rust result type. A correct token and a matching type therefore say too little about which computation actually finished.

**Probe.** Adapt the [public consumer test](../../crates/autolight-app/tests/application_boundary.rs#L39-L54). Begin a job using the correct Energy origin and input. Derive `Request::Strength(curve)` and publish it to that layer's own `curve_result_mut`. The outcome was `Published` and `computation_current` returned true. Asking for `live_demand` then panicked at `unreachable!("audio features")`. No private field mutation was needed.

A second probe began a normal Onset Strength lease at import revision 42. `job_inputs_current(id, 43)` correctly returned false, yet direct publication still succeeded. The API lacks the current revision. This illustrates a caller obligation rather than a defect in the revision comparison. The normal GPUI path chooses the right result and separately checks ownership, origin and queued freshness. Neither failure was reproduced through the GUI.

**Repair.** Start with a checked curve installer that matches destination kind, producer and basis **before** replacing the old result. Make it the normal headless entry point. Move the existing scope check into the shared completion operation and restrict raw slot selection as consumers migrate. Keep PCM validation at the resource boundary and queued intent checks where the latest request is known. Avoid adding another complete graph walk, rejecting unsubmitted drafts or building a generic publication framework. Test mismatches, stale imports, cancellation and supersession from outside the crate. Assert that rejected completions drain only their own lease, retain previous output and never make a later query panic.

See [app/processing/graph/mod.rs:215–224](../../crates/autolight-app/src/processing/graph/mod.rs#L215-L224) · [gpui/processing/jobs/mod.rs:30–83](../../crates/autolight-gpui/src/processing/jobs/mod.rs#L30-L83) · [gpui/processing/queue/workspace.rs:395–424](../../crates/autolight-gpui/src/processing/queue/workspace.rs#L395-L424).

### 6. A stem request can wait for itself

[models/stem_separation/operations.rs:33–44](../../crates/autolight-models/src/stem_separation/operations.rs#L33-L44) · [models/stem_separation/operations.rs:172–230](../../crates/autolight-models/src/stem_separation/operations.rs#L172-L230) · [gpui/processing/stem_separation/mod.rs:141–180](../../crates/autolight-gpui/src/processing/stem_separation/mod.rs#L141-L180)

A computed request initially owns the unique `Work` ticket with the completion sender. Calling consuming `result(self, …)` before `take_work()` leaves the sender inside the future waiting for that very completion. No caller can then take the work. Cancellation or dropping the future can still end the wait. The GPUI dispatcher already takes the ticket correctly.

**Probe.** Keep the cancellation senders alive. Pin and poll the first result with `as_mut().now_or_never()` without taking its ticket. Request the same source and model again. The computed and shared futures were both pending. Dropping the first immediately released the second with “Stem separation worker failed”.

**Repair.** After checking cancellation, return a clear error before awaiting if `self.work.is_some()`. The existing `Work::drop` will release other subscribers. Test immediate failure, shared waiter release, successful retry, cancellation and the valid dispatch path. A new family of request types is unnecessary for this guard.

### 7. Density has two readiness rules

[app/processing/inputs/queries.rs:38–50](../../crates/autolight-app/src/processing/inputs/queries.rs#L38-L50) · [app/processing/queue/demand.rs:208–215](../../crates/autolight-app/src/processing/queue/demand.rs#L208-L215) · [gpui/processing/inputs/resolve.rs:113–135](../../crates/autolight-gpui/src/processing/inputs/resolve.rs#L113-L135)

Load an original source, insert Density under Events in a default document and leave Events uncomputed. `input_ready(density)` returned `Ok(())` because it followed audio ancestry. `live_demand(density)` returned “Update the parent events first”. The inspector compensates with a separate event-parent lookup. That branch is a sign that the public eligibility rule is incomplete.

**Repair.** Have Density and the filters share the borrowed event-parent check. Retain the extra Regions check for Region Filter. Remove the adapter workaround when its feedback is covered. Keep display of retained output independent from eligibility. Test missing, stale and refreshed parents, including Density after a filter.

The same drift affects placement errors. Inserting Density under Audio returned “This layer requires an audio parent”. Changes names Energy alone despite accepting Density and Frequency Balance too. Keep diagnostics with [app/document/layers/types.rs:68–90](../../crates/autolight-app/src/document/layers/types.rs#L68-L90) and use them in [app/document/layers/tree.rs:145–162](../../crates/autolight-app/src/document/layers/tree.rs#L145-L162). Test error text against the allowed parent set.

### 8. Nested regions have two membership rules

[analysis/event_detection/mod.rs:74–107](../../crates/autolight-analysis/src/event_detection/mod.rs#L74-L107) · [analysis/event_detection/mod.rs:168–209](../../crates/autolight-analysis/src/event_detection/mod.rs#L168-L209) · [analysis/event_detection/region_filter.rs:5–36](../../crates/autolight-analysis/src/event_detection/region_filter.rs#L5-L36)

Constructors accept ordered starts with overlapping ends. `region_at` checks only the last start at or before the cursor. With regions `[0, 1.5)` and `[0.2, 0.3)`, `region_at(0.5)` returned `None`. The Inside filter retained a scored point at 0.5, as its documented union semantics require. The ordinary detector emits disjoint spans, so this finding primarily affects library callers.

**Repair.** Define which containing region wins, for example the latest containing start. Keep binary search for disjoint data. If overlaps must be handled here, record their presence when building the columns and only search earlier candidates when necessary. Avoid an unconditional backwards scan on the [activity path](../../crates/autolight-gpui/src/layers/activity.rs#L85-L100). Test nested spans, identical starts, gaps and exclusive ends against filter membership.

### 9. A cancellation test races its worker

[analysis/tests/curve_events_dsp.rs:296–330](../../crates/autolight-analysis/src/tests/curve_events_dsp.rs#L296-L330) · [analysis/event_detection/dsp.rs:11–48](../../crates/autolight-analysis/src/event_detection/dsp.rs#L11-L48) · [audio/job_progress.rs:7–26](../../crates/autolight-audio/src/job_progress.rs#L7-L26)

The first locked release run failed at line 318. The test waits until progress appears positive, reads it again, asserts it is below 100%, then requests cancellation. A worker can change stages or finish between any of those steps, or before the observing thread runs. The assertion does not record which value it saw. The focused rerun and subsequent workspace runs passed this case.

**Repair.** Exercise a positive `checkpoint` and cancellation at the next checkpoint deterministically. If the end-to-end started-work guarantee is important, use a test-only rendezvous at the first positive checkpoint, set cancellation, release the worker and join it before asserting. Keep the separate successful completion assertion. Enlarging the fixture, extending the timeout or strengthening atomic ordering cannot ensure the observer runs in the interval.

## Simplifications

### 10. Let the decoder own its error

[playback/playback/mod.rs:416](../../crates/autolight-playback/src/playback/mod.rs#L416) · [playback/playback/stream.rs:9–31](../../crates/autolight-playback/src/playback/stream.rs#L9-L31) · [playback/playback/stream.rs:55–66](../../crates/autolight-playback/src/playback/stream.rs#L55-L66) · [playback/playback/worker.rs:320–326](../../crates/autolight-playback/src/playback/worker.rs#L320-L326) · [playback/playback/worker.rs:379](../../crates/autolight-playback/src/playback/worker.rs#L379)

`AudioError` is an `Arc<Mutex<Option<String>>>`. The worker creates an empty handle just to pass it into `WavStream`. The reader, its iterator and the code that drains the error all run under the same mutable worker ownership. Only the buffered stream reaches the callback.

Replace the alias and constructor parameter with a private `Option<String>` initialized to `None`. Assign on read failure and use `.take()` after refill. This removes an allocation, locking on each check and two lock-poison panic sites. Keep late read errors distinguishable from clean exhaustion. An isolated optimized test build with this change and the trials for findings 1 and 2 passed 52 playback tests with three ignored. Cover truncated input during initial fill, delayed corruption and successful replacement.

### 11. Stop rebuilding the document for an unchanged drag destination

[gpui/layers/edit.rs:234–316](../../crates/autolight-gpui/src/layers/edit.rs#L234-L316) · [gpui/layers/edit.rs:443–455](../../crates/autolight-gpui/src/layers/edit.rs#L443-L455) · [app/document/layers/tree.rs:186–245](../../crates/autolight-app/src/document/layers/tree.rs#L186-L245) · [app/processing/branches/placement.rs:14–46](../../crates/autolight-app/src/processing/branches/placement.rs#L14-L46)

For each valid reorder preview, the UI collects the branch, clones `Layers`, moves a subtree in that clone, reveals the parent and builds rows. It then scans branch IDs and frozen rows for each new row. This happens even when pointer jitter retains the previous destination. `same_positions` arrives after construction. Computations and cue storage share data, but records still carry owned names, labels, settings and boxed editors. The repeated vector searches can take quadratic work.

1. Keep validating the hover. Reuse the existing geometry when placement, visible structure, heights and viewport are unchanged. Still update the pointer, invalid-target feedback and animation.
2. Have the private structural check return the range and insertion index it already computed. Consume them immediately in `move_subtree`. Revalidate at drop because jobs and dependencies can change mid-gesture.
3. If measured cost still warrants it, project the [copyable headers](../../crates/autolight-app/src/document/layers/types.rs#L297-L306) for [row layout](../../crates/autolight-gpui/src/layers/layout.rs#L40-L79) and index frozen heights once per drag. Keep one placement policy for preview and commit.

Count destination builds during repeated same-target moves and deliberate crossings. Compare paired release timings on flat and deep trees. Preserve [jitter, failed drop, hidden descendant, frozen gap and collapsed target tests](../../crates/autolight-gpui/src/tests/layers/layer_drag.rs#L30-L51).

### 12. Use records already in hand on frequent UI paths

[gpui/app/workspace/transport.rs:33–89](../../crates/autolight-gpui/src/app/workspace/transport.rs#L33-L89) · [gpui/layers/activity.rs:25–60](../../crates/autolight-gpui/src/layers/activity.rs#L25-L60) · [gpui/annotations/browser/mod.rs:103–127](../../crates/autolight-gpui/src/annotations/browser/mod.rs#L103-L127) · [app/document/layers/record.rs:64–69](../../crates/autolight-app/src/document/layers/record.rs#L64-L69) · [app/document/layers/record.rs:122–137](../../crates/autolight-app/src/document/layers/record.rs#L122-L137)

The monitor checks for a changed snapshot every 8 ms. On a change, `accept_audio` iterates records, resolves cue or event data by ID again and collects a temporary vector. `LayerActivity::update` already accepts an iterator and can exit early while inactive. The open browser checks its cache by counting and then comparing sources. Both passes resolve each record by ID, and comparing a name also looks up and clones it. For a pass calling `cue` on every one of N records, the linear searches alone inspect N(N+1)/2 records.

Pass a lazy iterator of borrowed records to activity. Put the [event projection](../../crates/autolight-app/src/document/results/review.rs#L12-L32) on the record and delegate the by-ID method to it. In the browser use `cue_layers()` or project ID, borrowed label and editor together. Check ordered equality in one pass and allocate names on a rebuild. Preserve order, the default label fallback and editor identity across undo. Test seek, pause, follow, rename, reorder and cache reuse with mixed layers. Count lookups before considering a permanent ID index.

### 13. Build Region Filter choices when the popover opens

[gpui/processing/event_detection/ui.rs:13–80](../../crates/autolight-gpui/src/processing/event_detection/ui.rs#L13-L80) · [app/processing/inputs/regions.rs:11–18](../../crates/autolight-app/src/processing/inputs/regions.rs#L11-L18) · [gpui/layers/menu.rs:31–54](../../crates/autolight-gpui/src/layers/menu.rs#L31-L54) · [gpui/layers/menu.rs:264](../../crates/autolight-gpui/src/layers/menu.rs#L264)

The closed inspector needs the selected label. It currently enumerates every record, checks dependencies for candidate Regions, walks ancestors, formats paths and collects a vector before creating the lazy content closure. Follow the existing child menu pattern. Read the workspace inside the content builder and compute the list there. Pass the GPUI context through the selector helper if needed. Keep cycle and existence checks at selection time. Test an empty list, removed source, changed ancestor name, invalid dependency and keyboard activation. Verify zero choice-list builds while closed.

### 14. Move prepared cue provenance into the editor

[app/document/cues/suggestions.rs:14–23](../../crates/autolight-app/src/document/cues/suggestions.rs#L14-L23) · [app/document/cues/suggestions.rs:55–108](../../crates/autolight-app/src/document/cues/suggestions.rs#L55-L108) · [app/document/cues/acceptance.rs:55–124](../../crates/autolight-app/src/document/cues/acceptance.rs#L55-L124) · [app/document/results/events.rs:93–152](../../crates/autolight-app/src/document/results/events.rs#L93-L152)

Range preparation first builds a point vector with end metadata, then walks the selection and resolves ranges again. `PreparedCues::accept` consumes its input yet lends it to a path that clones every accepted origin into another vector. Filtered origins include owned stage vectors and event strings. Keeping the shared root metadata is useful.

Build one owned list with start, optional end and origin. Validate everything first, compute accepted indices using borrowed keys, end those borrows, then move the surviving origins into the editor. Keep borrowed callers on the same validation and identity rules. Preserve atomic failure, the acceptance index, exact detected times, parent indices and a single undo step. Compare allocations for a large filtered selection, an all-duplicate retry and mixed valid/invalid ranges. Fix the identity issue in finding 3 first.

### 15. Remove parallel definitions of the same UI decision

**Selector values.** [gpui/layers/inspector/choice.rs:48–78](../../crates/autolight-gpui/src/layers/inspector/choice.rs#L48-L78) · [gpui/layers/inspector/choice.rs:200–249](../../crates/autolight-gpui/src/layers/inspector/choice.rs#L200-L249) · [gpui/processing/event_detection/ui.rs:96–140](../../crates/autolight-gpui/src/processing/event_detection/ui.rs#L96-L140)

Five selectors declare an ordered enum list in `options!` and reconstruct it by index in `apply`. A reorder can silently bind a visible label to another setting. Use one typed slice per list and checked `.get(i)` or pass the selected enum directly. Preserve the specialized setters and their side effects. Round-trip every displayed choice, including restricted subsets. Avoid adding a registry.

**Section edits.** [gpui/processing/section_detection/editing.rs:150–197](../../crates/autolight-gpui/src/processing/section_detection/editing.rs#L150-L197) · [gpui/processing/section_detection/editing.rs:204–233](../../crates/autolight-gpui/src/processing/section_detection/editing.rs#L204-L233) · [app/document/results/sections.rs:66–94](../../crates/autolight-app/src/document/results/sections.rs#L66-L94)

Move and merge repeat the selection, editor, job, import and drag guards. They acquire mutable state early. Moving also clones the output handle just before `Arc::make_mut`, guaranteeing a copy even for a uniquely held result. Only one start can change. Share a short eligibility check, read the old scalar and take the mutable borrow late. A successful no-op currently advances the run while [drag finish](../../crates/autolight-gpui/src/processing/section_detection/editing.rs#L49-L61) advances only on change. Define and test the same no-op policy for typing and dragging, including rounding back to the original value. Keep history snapshots isolated.

### 16. Smaller ownership and lifecycle cleanups

| Location | Action | Preservation check |
| --- | --- | --- |
| [gpui/layers/lifecycle.rs:227–236](../../crates/autolight-gpui/src/layers/lifecycle.rs#L227-L236) · [gpui/layers/lifecycle.rs:272–276](../../crates/autolight-gpui/src/layers/lifecycle.rs#L272-L276) · [gpui/app/history/restore.rs:14–25](../../crates/autolight-gpui/src/app/history/restore.rs#L14-L25) | Removal takes the job twice and tries to clear progress after removal. Have one helper remove it and finish or return the diagnostic span once. | Subtree deletion and history restoration with queued and running jobs. |
| [app/processing/jobs/state/mod.rs:25–49](../../crates/autolight-app/src/processing/jobs/state/mod.rs#L25-L49) · [app/processing/jobs/state/mod.rs:243–257](../../crates/autolight-app/src/processing/jobs/state/mod.rs#L243-L257) | `ensure` creates a default job with no kind. Use `or_insert_with(\|\| Job::new(id))` so feedback matches installation. | First progress and cancellation through either path. Preserve copied EQ generations. |
| [app/document/layers/tree.rs:104–118](../../crates/autolight-app/src/document/layers/tree.rs#L104-L118) · [app/document/layers/tree.rs:262–283](../../crates/autolight-app/src/document/layers/tree.rs#L262-L283) | Duplication creates a default record only to read its ID. Extract the ID allocation used by both paths. | Monotonic IDs, remapped children, independent cue edits and retained result bindings. |
| [audio/audio_import.rs:19–35](../../crates/autolight-audio/src/audio_import.rs#L19-L35) · [audio/source/mod.rs:53–100](../../crates/autolight-audio/src/source/mod.rs#L53-L100) | Import opens the original, capture opens it again, then hashing opens it again. Hash a borrowed reader and capture metadata from the import handle. The decoder already rewinds. | Keep before/after path and descriptor checks, replacement rejection, Unix change-time revalidation and private PCM rules. The full digest read remains necessary. |
| [app/document/provenance/audio.rs:55–157](../../crates/autolight-app/src/document/provenance/audio.rs#L55-L157) · [app/processing/inputs/audio.rs:80–114](../../crates/autolight-app/src/processing/inputs/audio.rs#L80-L114) | One metadata enum becomes three optional fields repeated on stage, snapshot and provenance. Construct and format a stage in one place. Repeated `lineage.to_vec()` copies prior stages at each depth. | Keep the serialized field layout, old empty-lineage fallback and exact descriptions. Measure deep chains before changing the storage representation. |

## Rust lint triage and verification

The normal strict Clippy gate passed. A second advisory sweep of library and binary targets produced 24 warnings. Four redundant clones have straightforward moves at [gpui/controls/numeric_parameter/value_drag.rs:115](../../crates/autolight-gpui/src/controls/numeric_parameter/value_drag.rs#L115), [gpui/controls/numeric_parameter/mod.rs:341](../../crates/autolight-gpui/src/controls/numeric_parameter/mod.rs#L341), [gpui/processing/event_detection/ui.rs:50](../../crates/autolight-gpui/src/processing/event_detection/ui.rs#L50) and [gpui/processing/job_progress.rs:48](../../crates/autolight-gpui/src/processing/job_progress.rs#L48). Keep the earlier progress clone that gives the job a separate handle. At [app/document/cues/suggestions.rs:158](../../crates/autolight-app/src/document/cues/suggestions.rs#L158) the always-present `Option` is more useful as a real bounds check when deriving keys from indices in finding 3. Most remaining suggestions concern expression style or identical match arms. Preserve domain distinctions where they clarify future edits.

**Keep the existing safeguards.** Retain immutable PCM identity, bounded processing and callback queues, worker-side retirement, shared history snapshots and the distinction between displayable and current results. [History restoration](../../crates/autolight-app/src/processing/graph/restore.rs#L22-L57) can depend on a secondary input restored later in the list. Its repeated rejection pass has a correctness purpose. The [existing measurements](../evidence/README.md) are a baseline for any proposals that touch DSP or interaction latency.

**Checks on the audited revision.** Rust 1.95.0 on macOS arm64 with checksum-verified local Beat This! assets. Formatting, locked strict all-target/all-feature Clippy, rustdoc and the locked release GPUI build passed. The final locked release workspace run with four test threads passed **1,193 tests, 44 ignored**. The first run hit the cancellation assertion in finding 9. On retry, two native Core ML cache tests could not create working directories in the sandbox. Both passed with normal temporary-directory access. [Workspace commands](../PROCESS.md#verification)

The focused reproductions used public consumers, instrumented copies and the injected mixer. Trial changes stayed outside tracked source. No new native device, full-song corpus, visual smoothness, throughput or battery measurements were made. Validate any implementation with focused regressions first, then the workspace gates. Time performance changes separately from builds and tests.
