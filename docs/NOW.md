# Autolight

## Handoff

**Status** — In progress. [Rust complexity follow-up](audits/2026-12-11-rust-complexity.md)

**Changed**

- Findings 1, 8 and 12. Jobs require a layer kind and active leases require a captured origin. Replaced the parallel task model with real checked publication, duplication, selection, removal and import tests. Completed values publish directly, and stem results expose only read accessors.

**Verification**

- Locked release suites passed 99 app and 680 GPUI tests with 31 ignored. The workspace all-target, all-feature check passed.

**Blockers** — None.

**Next batch** — Replace test-only manual wakeup logic with independent one-shot signals.

**Notes for the next agent**

Preserve the [checked publication contract](ARCHITECTURE.md#document-and-processing) and serialized provenance. Use the [workspace gates](PROCESS.md#verification) before closing the follow-up.
