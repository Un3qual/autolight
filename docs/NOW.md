# Autolight

## Handoff

**Status** — In progress. [Rust audit follow-up](audits/2026-12-11-rust-review.md)

**Changed**

- Playback fixes landed in `05936d10`. Region lookup now falls back to earlier spans only when ends decrease. Undispatched stem work fails promptly and releases subscribers. Two detector tests cancel at the first positive checkpoint.

**Verification**

- The new lookup and subscriber tests failed before the changes. Locked release tests passed for Analysis (191) and Models (38 with native tests reserved for the full gate).

**Blockers** — None.

**Next batch** — Align cue review with acceptance identity and move prepared provenance into the editor.

**Notes for the next agent**

[Engineering evidence](evidence/README.md) and the [node-processing proposal](design/node-processing.md) remain available. Product scope is unchanged.
