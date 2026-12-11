# Autolight

## Handoff

**Status** — In progress. [Rust complexity follow-up](audits/2026-12-11-rust-complexity.md)

**Changed**

- Finding 3. Migrated all 57 gates to independent release closures and owned wait futures. A forgotten release fails the waiter, while a retired receiver can be released harmlessly.

**Verification**

- Locked GPUI all-target, all-feature check passed including the early release and dropped sender tests. Execution follows in the GPUI release suite.

**Blockers** — None.

**Next batch** — Use document queries directly and simplify detector submission and snapshot formatting.

**Notes for the next agent**

Preserve the [checked publication contract](ARCHITECTURE.md#document-and-processing) and serialized provenance. Use the [workspace gates](PROCESS.md#verification) before closing the follow-up.
