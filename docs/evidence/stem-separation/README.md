# Stem models and native verification

SCNet Small is the default. SCNet Large is a higher-cost alternative. Standard HTDemucs and four-stem BS-RoFormer are selectable. macOS runs all four through Core ML, and the two SCNet variants can use RTEN on CPU. The small screening corpus favored SCNet Large on mean quality. Individual stems and songs varied.

## Set up the pinned models

Run the developer exporter on macOS with Xcode and uv. It verifies the source checkpoints and the exported artifact digests against the app manifest.

```sh
uv run --python 3.12 --with-requirements docs/evidence/stem-separation/requirements.lock scripts/setup-stem-models.py --fetch
```

The developer tools reuse `~/.cache/autolight/stem-eval`. Use `--root` for a different cache under your control. Start with a fresh cache if you previously used the shared temporary path. Keep the cache and any custom `--destination` free of links and writable only by your account.

The app loads resources from `AUTOLIGHT_STEM_MODELS`, its bundle's `Contents/Resources/stem-models`, or the checkout's ignored `crates/autolight-models/assets/stem-models/`. Setup uses the [asset pins](assets.json), [upstream source provenance](source-provenance.json) and [app artifact manifest](../../../crates/autolight-models/assets/stem-models.json).

Checkpoint distribution remains deferred. The SCNet author confirmed original and converted weight redistribution. The Demucs weights have a separate scientific-use clarification. Permission for the evaluated BS-RoFormer checkpoint was unresolved in the original evaluation. [SCNet clarification](https://github.com/starrytong/SCNet/issues/35) · [Demucs clarification](https://github.com/facebookresearch/demucs/issues/327) · [BS-RoFormer question](https://github.com/ZFTurbo/Music-Source-Separation-Training/issues/249)

## Acceptance

The historical native single-chunk and full-stream comparisons tested 32 combinations of model, stem and path. All stayed below 0.005 maximum absolute sample error and above 0.9999 correlation. These comparisons cover reconstruction parity with reference waveforms. They do not measure separation quality across arbitrary music.

| Model | Core ML precision | Highest sample error across paths | Lowest correlation across paths |
| --- | --- | ---: | ---: |
| SCNet Small | FP16 | 0.001019 | 0.999994997 |
| SCNet Large | FP16 | 0.001014 | 0.999990126 |
| HTDemucs | FP16 | 0.001079 | 0.999972676 |
| BS-RoFormer | FP32 | 0.000886 | 0.999998136 |

The ignored reference checks read the prepared audio and reference waveforms from `AUTOLIGHT_STEM_REFERENCE`. Run `native_checkpoints_preserve_reference_waveforms` and `complete_song_chunks_preserve_reference_waveforms` in a locked release `autolight-models` test build. The installed-model smoke check is `inference_permit_is_released_before_output_finalization` and needs only the pinned app resources. Use `--ignored --nocapture` for the named test. See the [source revisions](../README.md#full-records-and-source-revisions) for the complete historical fixture and command history.
