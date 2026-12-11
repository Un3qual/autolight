# Autolight

## Handoff

**Status** — In progress. [Rust audit follow-up](audits/2026-12-11-rust-review.md)

**Changed**

- Headless publication now checks lease scope and chooses a compatible slot. Raw curve mutation and arbitrary installers are restricted. Density uses the same event eligibility as demand, placement errors name compatible parents and new jobs retain their layer kind. Earlier batches cover playback, detector cancellation, stem admission and cues.

**Verification**

- Locked release tests passed for the app (97) and GPUI (687). Public consumer regressions cover an incompatible producer, a foreign token and changed import revision. Strict workspace Clippy passed.

**Blockers** — None.

**Next batch** — Simplify layer movement and avoid repeated record lookups in playback and the annotation browser.

**Notes for the next agent**

[Engineering evidence](evidence/README.md) and the [node-processing proposal](design/node-processing.md) remain available. Product scope is unchanged.
