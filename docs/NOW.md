# Autolight

## Handoff

**Status** — In progress. [Rust audit follow-up](audits/2026-12-11-rust-review.md)

**Changed**

- Region options are built on open. Selectors share their labels and typed values. Section moves and merges share the edit path and rounded no-ops keep the committed result. Removed redundant clones from inspector interactions.

**Verification**

- Strict workspace Clippy and 51 selected locked release GPUI tests passed. Three opt-in tests were ignored. Coverage includes menu construction counts, selector round trips and section result identity.

**Blockers** — None.

**Next batch** — Reuse the import file handle and consolidate provenance stage construction.

**Notes for the next agent**

[Engineering evidence](evidence/README.md) and the [node-processing proposal](design/node-processing.md) remain available. Product scope is unchanged.
