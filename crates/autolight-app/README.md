# Autolight application library

The song document and its processing policy live here. GPUI owns the native window, controls, timers/executors, playback routing and ordered application effects.

- `src/document/`: layer tree and authored edits, completed results, frozen provenance, cues, history and settings/parameter contracts.
- `src/processing/`: borrowed input/currentness queries, captured numerical work, authoritative job/queue transitions, invalidation and restore decisions. Queries borrow the existing owners; no copied graph or runtime is created.
- `src/diagnostics/capture.rs`: shared processing measurements. Dashboard rendering and process/device sampling stay native.

Logical lookup does not open PCM. Call the explicitly named input validation at execution/publication boundaries. Completed results retain shared identities and resource lifetimes; cancellation does not free an occupied EQ worker before it drains. Native adapters remain responsible for the ordered effects described in the [architecture map](../../docs/ARCHITECTURE.md).

Run `cargo test -p autolight-app --locked` for ordinary owner tests and the external-consumer pipeline in `tests/application_boundary.rs`. The `test-support` feature exposes fixture-only construction and instrumentation for native integration tests; normal consumers cannot mutate stored records, queue slots, worker tokens or history stacks directly. This library has no GPUI or playback dependency. It still uses model contracts/resources through `autolight-models`.
