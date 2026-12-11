# Autolight

## Handoff

**Status** — In progress. [Rust audit follow-up](audits/2026-12-11-rust-review.md)

**Changed**

- Layer drag previews project headers, reuse stable destinations and index frozen rows. Movement shares validated indices. Playback and the browser consume borrowed records directly. Removal retires jobs once and duplication allocates IDs without building throwaway records.

**Verification**

- Locked release app tests passed (98) and 19 selected GPUI tests passed with one ignored. The jitter test counts one build over the retained gap and a second on crossing. A release projection comparison preserved visible rows. Strict Clippy passed.

**Blockers** — None.

**Next batch** — Defer closed-menu work, share selector values and simplify section edits.

**Notes for the next agent**

[Engineering evidence](evidence/README.md) and the [node-processing proposal](design/node-processing.md) remain available. Product scope is unchanged.
