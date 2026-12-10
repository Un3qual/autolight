# Embedded Beat This! full model

Autolight uses Beat This! `final0` (full FP32), converted to ONNX by
[beat-this-rs](https://github.com/danigb/beat-this-rs), with its mel front end.
The [original code and published weights](https://github.com/CPJKU/beat_this#license)
are MIT licensed; the accompanying LICENSE retains both copyright notices.

Run `python3 scripts/fetch-beat-models.py` from the repository root before the
first GPUI build. `models.json` pins sources, sizes and SHA-256 hashes. The build
verifies the hashes and embeds the two ignored ONNX assets into the executable.
The shipped binary performs no model download and needs no Python installation.
Keep this notice and LICENSE with redistributed builds.
