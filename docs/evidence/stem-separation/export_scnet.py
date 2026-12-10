#!/usr/bin/env python3
"""Export the screened SCNet weights for native-runtime feasibility probes."""

import argparse
import json
import sys
import time
from pathlib import Path

import coremltools as ct
import torch

from asset_workspace import DEFAULT_ROOT, checked_workspace
from probe import load_model


def main(root, name):
    root = checked_workspace(root, "models", "sources")
    torch.set_num_threads(4)
    torch.set_num_interop_threads(1)
    torch.manual_seed(17)
    model, _, _ = load_model(root, name)
    sys.path.insert(0, str(root / "sources/demixr-scnet-executorch"))
    from export_scnet_core import SCNetSpectralCore

    # Existing MIT export wrapper replaces internal FFTs with real DFT matrices.
    # Those changes must pass waveform/reference quality comparisons below.
    core = SCNetSpectralCore(model, 338, fixed_shape=True).eval()
    sample = torch.randn(1, 4, 2049, 338) * 0.1
    with torch.inference_mode():
        started = time.perf_counter()
        torch.onnx.export(core, sample, str(root / "models" / (name + ".onnx")),
                          input_names=["mix_spec"], output_names=["stems_spec"],
                          opset_version=17, dynamo=False)
        print(json.dumps({"export": "onnx", "seconds": time.perf_counter() - started}), flush=True)
        started = time.perf_counter()
        trace = torch.jit.trace(core, sample, check_trace=False, strict=False)
        converted = ct.convert(trace, inputs=[ct.TensorType(name="mix_spec", shape=sample.shape)],
                               minimum_deployment_target=ct.target.macOS13,
                               convert_to="mlprogram", compute_precision=ct.precision.FLOAT16,
                               compute_units=ct.ComputeUnit.CPU_AND_GPU)
        converted.save(str(root / "models" / (name + ".mlpackage")))
        # Package UUIDs are unpinned, but graph bytes must reproduce across processes.
        graph = root / "models" / f"{name}.mlpackage/Data/com.apple.CoreML/model.mlmodel"
        graph.write_bytes(ct.utils.load_spec(str(graph)).SerializeToString(deterministic=True))
        print(json.dumps({"export": "coreml", "seconds": time.perf_counter() - started}), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=DEFAULT_ROOT)
    parser.add_argument("--model", choices=["scnet", "scnet-large"], default="scnet")
    args = parser.parse_args()
    main(args.root, args.model)
