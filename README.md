# Autolight

Autolight is a macOS app for annotating songs with musical cues for lighting designers. Play and navigate a song, generate suggestions from audio, then review them and turn useful suggestions into editable points or ranges. Cue names, colors and notes carry the designer's intent.

## Run on macOS

Use Rust 1.95 or newer and an installed Xcode toolchain. Fetch the checksum-verified Beat This! assets once and launch the optimized GPUI app.

```sh
python3 scripts/fetch-beat-models.py
cargo run -p autolight-gpui --release --locked
# Or open an audio file at launch
cargo run -p autolight-gpui --release --locked -- /absolute/path/audio.wav
```

Use **Import Audio** or **⌘O** to load WAV, MP3, AAC-LC or ALAC in M4A, FLAC, Ogg/Vorbis, or integer PCM AIFF. Import supports mono and stereo at 8–384 kHz and up to 4 GB of decoded PCM. Each import creates a temporary playback and analysis snapshot. AAC timing follows the decoded samples, including any retained encoder padding. Failed replacement imports leave the current song available.

## Work on a song

| Task | Controls |
| --- | --- |
| Navigate and listen | Scroll to pan. Pinch or use Command-scroll to zoom. Drag the ruler or waveform to seek. Press Space to play or pause and **⌘0** to fit the song. **Follow** keeps the playhead in view. |
| Add and edit cues | Drag in an annotation lane to create a range, or use **+ Point** or **+ Range**. Drag a cue to move it and its edges to resize it. Use the inspector for timing, name and color. **⇧⌘A** opens the annotation browser. |
| Set the grid | Estimate beats/downbeats or enter BPM and phase. Use **Edit grid** to align bars, Shift-drag to adjust tempo, and enable snapping independently of grid visibility. |
| Analyze and review | Add a compatible child from a layer's **+** menu. Audio can produce Energy, Onset strength, Frequency balance, beats or Sections. Curve children offer Events, Changes and sustained Regions. Beat and Region Filters operate on compatible suggestions, and Rhythmic density measures detected event counts. Select suggestions and accept them into editable cues. |
| Inspect audio | Choose Blue, RGB or 3 Band waveform colors or enable the spectrogram. Audio layers can host harmonic/percussive separation, visual parametric EQ and stem separation. Select an audio source for listening without changing its analysis inputs. |

Cue edits, layer edits, grid changes and bulk acceptance participate in undo/redo. Suggestions keep their applied settings and source provenance. The timeline shows the confirmed rendered-sample position and gives immediate seek preview. The actual sound reaches the speakers after device buffering.

## Optional stem models

Stem audio offers SCNet Small, SCNet Large, HTDemucs and four-stem BS-RoFormer. Choose Drums, Bass, Other, Vocals or Instrumental. A change to an already prepared stem reuses the completed model set. Instrumental combines Drums, Bass and Other on demand.

The model weights are external resources. See [stem setup, fidelity and checkpoint provenance](docs/evidence/stem-separation/README.md).

## Develop

[Current handoff](docs/NOW.md) · [Architecture](docs/ARCHITECTURE.md) · [Roadmap](docs/ROADMAP.md) · [Verification](docs/PROCESS.md) · [Engineering evidence](docs/evidence/README.md)
