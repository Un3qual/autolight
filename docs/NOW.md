# Autolight

## Handoff

**Status** — In progress. [Rust complexity follow-up](audits/2026-12-11-rust-complexity.md)

**Changed**

- Findings 6 and 10. General workers return Outcome directly. Only the stem adapter maps an inference handoff to a successful stage. The model and output menus pass Model and static output IDs and read current settings on activation.

**Verification**

- Locked release GPUI selection passed 18 tests with one ignored probe, including keyboard and pointer activation, handoff, publication and undo.

**Blockers** — None.

**Next batch** — Unify completed curve data and project serialized producer stamps only at downstream capture.

**Notes for the next agent**

Preserve the [checked publication contract](ARCHITECTURE.md#document-and-processing) and serialized provenance. Use the [workspace gates](PROCESS.md#verification) before closing the follow-up.
