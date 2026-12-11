# Autolight

## Handoff

**Status** — In progress. [Rust audit follow-up](audits/2026-12-11-rust-review.md)

**Changed**

- Playback drains the last complete frame, preserves exact frame times, lets the decoder own read errors and sleeps under paused EQ backpressure.

**Verification**

- Locked release playback tests passed (55 passed, 3 ignored). Both regressions failed before the fix. A paused mixer probe observed zero extra publications and delivered the latest EQ revision on Play. Workspace gates follow at integration.

**Blockers** — None.

**Next batch** — Fix nested region membership, cancellation coverage and stem worker admission.

**Notes for the next agent**

[Engineering evidence](evidence/README.md) and the [node-processing proposal](design/node-processing.md) remain available. Product scope is unchanged.
