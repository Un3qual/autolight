# Autolight

## Handoff

**Status** — Compact macOS workspace complete. PR #18 review follow-up in progress.

**Changed** — Annotation metadata, descriptor scales and EQ axes use shared secondary text. The existing 11 and 12 px sizes and gray palette are unchanged.

**Verification** — Focused release tests for the browser, descriptors and EQ passed (118 passed, 1 ignored). Both CodeQL paths originate in opt-in model tests that read operator-specified fixtures.

**Next batch** — Review the linked Rust analyzer findings, preserve behavior and run the PROCESS gates before pushing.
