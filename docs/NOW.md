# GPUI restart handoff

**PR #16 review fixes verified locally.** The integration includes the Rust/GPUI restart, native performance and reliability work, the thirteen measured simplifications, and the separate architecture review. [Engineering decisions and source revisions](evidence/README.md)

- Stem tools use a private cache and validate existing paths before writes or imports. Energy and Onset tests use private WAV fixtures. The streaming reference test reads its corpus without copying outputs back into it.
- The Librosa generator now writes to the Analysis fixture path and reproduced the checked-in file byte for byte. The Energy floor uses the explicit empty `OnceLock` constructor.
- The locked release workspace suite passed 1,192 checks with 44 ignored. Formatting, strict Clippy, rustdoc, the release build, four Python workspace tests, the Clang analyzer and the SCNet Small smoke test passed. The full-song reference corpus was unavailable.
- Before/after process medians against `df8cb87d` on Apple M1 Max were 53.98/55.13 ms for cached stem setup without fetch, 131.63/131.92 ms for setup with cached archive extraction, 7.37/7.54 ms for the Energy fixture and 9.87/9.72 ms for the Onset fixture. These were 12 paired runs with synthetic setup assets. The HPSS generator took 1.613/1.603 s across seven pairs. Full-song test timing remains unmeasured.
- The CodeQL workflow scans Rust and Python with extended queries and local sources. A separate macOS job analyzes the Objective-C bridge with Clang.
- The [node-processing proposal](design/node-processing.md) remains available for design review.

## Next

Review [PR #16](https://github.com/Un3qual/autolight/pull/16) and its scanning checks. The new workflows reach `main` with the PR. Project saving, presets, checkpoint distribution, metronome and looping remain deferred.
