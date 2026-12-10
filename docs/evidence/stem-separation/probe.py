#!/usr/bin/env python3
"""Temporary model screening; this is not the app's separation implementation."""

import argparse
import importlib
import json
import platform
import resource
import sys
import time
import types
from pathlib import Path

import numpy as np
import soundfile as sf
import torch
import yaml

from asset_workspace import DEFAULT_ROOT, checked_workspace

STEMS = ["drums", "bass", "other", "vocals"]


def load_model(root, name):
    if name == "htdemucs":
        from demucs.states import load_model as load

        model = load(torch.load(root / "models/htdemucs.th", weights_only=False))
        return model.eval(), 343980, list(model.sources)
    if name == "bs-roformer":
        # Import just this model, without MSST's optional unrelated architectures.
        base = root / "sources/ZFTurbo-Music-Source-Separation-Training/models"
        for package, path in [("models", base), ("models.bs_roformer", base / "bs_roformer")]:
            module = types.ModuleType(package)
            module.__path__ = [str(path)]
            sys.modules[package] = module
        cls = importlib.import_module("models.bs_roformer.bs_roformer").BSRoformer
        config = yaml.load((root / "models/bs-roformer.yaml").read_text(), Loader=yaml.FullLoader)
        model = cls(**config["model"])
        model.load_state_dict(torch.load(root / "models/bs-roformer.ckpt", weights_only=True))
        return model.eval(), config["audio"]["chunk_size"], config["training"]["instruments"]
    sys.path.insert(0, str(root / "sources/starrytong-SCNet"))
    from scnet.SCNet import SCNet

    large = name.startswith("scnet-large")
    settings = yaml.load((root / "models/scnet-large.yaml").read_text(), Loader=yaml.FullLoader)["model"] if large else {}
    model = SCNet(**settings).eval()
    state = torch.load(root / "models" / ("scnet-large.ckpt" if large else "scnet-small.ckpt"), weights_only=True)
    model.load_state_dict(state)
    return model, 343980, list(model.sources)


def score(reference, estimate):
    """Whole-excerpt stereo SI-SDR and unfiltered SDR; not museval BSS Eval."""
    r = reference.astype(np.float64)
    e = estimate.astype(np.float64)
    r -= r.mean(axis=-1, keepdims=True)
    e -= e.mean(axis=-1, keepdims=True)
    target = r * (np.sum(r * e) / max(np.sum(r * r), 1e-30))
    return {
        "si_sdr_db": float(10 * np.log10(max(np.sum(target * target), 1e-30) / max(np.sum((e - target) ** 2), 1e-30))),
        "sdr_db": float(10 * np.log10(max(np.sum(r * r), 1e-30) / max(np.sum((e - r) ** 2), 1e-30))),
    }


def load_runtime(root, name, model):
    base = "scnet-large" if name.startswith("scnet-large") else "scnet"
    if name.endswith("-coreml"):
        import coremltools as ct

        return ct.models.MLModel(str(root / "models" / (base + ".mlpackage")), compute_units=ct.ComputeUnit.CPU_AND_GPU)
    if name.endswith("-onnx"):
        import onnxruntime as ort

        options = ort.SessionOptions()
        options.intra_op_num_threads = 4
        options.inter_op_num_threads = 1
        return ort.InferenceSession(str(root / "models" / (base + ".onnx")), options, providers=["CPUExecutionProvider"])
    return model


def infer(root, name, model, runtime, signal, chunk, device):
    # Normalization is model-specific: the released RoFormer config omits it.
    if name == "bs-roformer":
        mean, std = torch.tensor(0.0), torch.tensor(1.0)
        normalized = signal
    else:
        mono = signal.mean(0)
        mean, std = mono.mean(), mono.std()
        normalized = (signal - mean) / std.clamp_min(1e-8)
    if signal.shape[-1] > chunk:
        raise ValueError("This excerpt-only probe does not chunk longer recordings")
    padded = torch.nn.functional.pad(normalized, (0, chunk - signal.shape[-1]))[None]
    if name.endswith(("-coreml", "-onnx")):
        sys.path.insert(0, str(root / "sources/demixr-scnet-executorch"))
        from export_scnet_core import _waveform_to_spectrum, _spectrum_to_waveform

        spectrum, spectral_mean, spectral_std, padding = _waveform_to_spectrum(padded)
        if name.endswith("-coreml"):
            prediction = next(iter(runtime.predict({"mix_spec": spectrum.numpy()}).values()))
        else:
            prediction = runtime.run(None, {runtime.get_inputs()[0].name: spectrum.numpy()})[0]
        estimate = _spectrum_to_waveform(torch.from_numpy(prediction), spectral_mean, spectral_std, padding)
    else:
        estimate = runtime(padded.to(device)).cpu()
        if device == "mps":
            torch.mps.synchronize()
    estimate = estimate[0, :, :, : signal.shape[-1]] * std + mean
    return estimate.numpy()


def run(args):
    torch.set_num_threads(4)
    torch.set_num_interop_threads(1)
    torch.manual_seed(17)
    root = checked_workspace(args.root, "models", "sources", "results")
    output = root / "results" / (args.model + "-" + args.device)
    output.mkdir(parents=True, exist_ok=True)
    initial_rss = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    started = time.perf_counter()
    model, chunk, stems = load_model(root, args.model)
    parameters = sum(p.numel() for p in model.parameters())
    model.to(args.device)
    runtime = load_runtime(root, args.model, model)
    load_seconds = time.perf_counter() - started
    paths = sorted((root / "decoded").iterdir())
    if args.limit:
        paths = paths[:args.limit]
    assert paths, "Decode the corpus before running the probe"
    records = []
    with torch.inference_mode():
        for index, path in enumerate(paths):
            mixture, sample_rate = sf.read(path / "mixture.wav", dtype="float32", always_2d=True)
            assert sample_rate == 44100 and mixture.shape[1] == 2
            signal = torch.from_numpy(mixture.T.copy())
            repeats = args.repeats if index == 0 else 1
            for repeat in range(repeats):
                started = time.perf_counter()
                estimates = infer(root, args.model, model, runtime, signal, chunk, args.device)
                seconds = time.perf_counter() - started
                assert estimates.shape == (4, 2, len(mixture)), estimates.shape
                assert np.isfinite(estimates).all()
                record = {"track": path.name, "repeat": repeat, "seconds": seconds, "frames": len(mixture), "stem_scores": {}}
                for stem_index, stem in enumerate(stems):
                    reference, sr = sf.read(path / (stem + ".wav"), dtype="float32", always_2d=True)
                    assert sr == sample_rate and reference.shape == mixture.shape
                    record["stem_scores"][stem] = score(reference.T, estimates[stem_index])
                    if repeat == 0:
                        dest = output / path.name
                        dest.mkdir(exist_ok=True)
                        sf.write(dest / (stem + ".wav"), estimates[stem_index].T, sr, subtype="FLOAT")
                record["mixture_residual_rms"] = float(np.sqrt(np.mean((estimates.sum(axis=0) - mixture.T) ** 2)))
                records.append(record)
                print(json.dumps(record), flush=True)
    result = {
        "model": args.model, "device": args.device, "chunk_frames": chunk,
        "model_parameters": parameters, "model_load_seconds": load_seconds,
        "baseline_peak_rss_bytes": initial_rss,
        "peak_rss_bytes": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,
        "torch": torch.__version__, "macOS": platform.mac_ver()[0],
        "records": records,
    }
    (output / "results.json").write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model", choices=["scnet", "scnet-large", "htdemucs", "bs-roformer", "scnet-coreml", "scnet-onnx", "scnet-large-coreml", "scnet-large-onnx"])
    parser.add_argument("--root", type=Path, default=DEFAULT_ROOT)
    parser.add_argument("--device", choices=["cpu", "mps"], default="cpu")
    parser.add_argument("--repeats", type=int, default=4)
    parser.add_argument("--limit", type=int)
    run(parser.parse_args())
