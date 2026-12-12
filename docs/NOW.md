# Autolight

## Handoff

**Status** — Cue, timeline and inspector polish verified in the macOS release app.

**Changed** — Show names for points and narrow ranges. Accept timecodes or decimal seconds without rounding untouched frames. Give available height to the waveform, align choices and keep EQ routing separate from floating band controls.

**Verification** — Workspace gates in PROCESS passed (1,208 release tests passed, 44 ignored). Core ML tests required a rerun outside the sandbox. Native checks covered 1200×740 and 820×460, cue creation, the browser, Energy, EQ and panel resizing.

**Next batch** — Finish visual feedback for the beat grid and toolbar, and keep nested analysis on the selected audio branch.
