#!/usr/bin/env python3
"""Prepare the four curated separators as external app resources.

Use the reference evaluation's locked Python environment for exports.
Existing validated exports are copied without requiring Python ML packages.
"""
import argparse
import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
EVIDENCE = REPO / "docs/evidence/stem-separation"
DESTINATION = REPO / "crates/autolight-models/assets/stem-models"

sys.path.insert(0, str(EVIDENCE))
from asset_workspace import DEFAULT_ROOT, check_tree, checked_directory, checked_workspace

def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=DEFAULT_ROOT)
    parser.add_argument("--destination", type=Path, default=DESTINATION)
    parser.add_argument("--fetch", action="store_true", help="Fetch pinned source/checkpoint assets using the evaluation preparer")
    args = parser.parse_args()
    args.root = checked_workspace(args.root, "models", "sources")
    if args.fetch:
        subprocess.run([sys.executable, str(EVIDENCE / "prepare.py"), "--root", str(args.root), "--skip-corpus"], check=True)
    assets = json.loads((EVIDENCE / "assets.json").read_text())
    for asset in assets:
        if asset["path"].startswith("models/"):
            source = args.root / asset["path"]
            if not source.is_file() or digest(source) != asset["sha256"]:
                raise SystemExit(f"Missing/corrupt pinned checkpoint: {source}. Run with --fetch first.")
    manifest = json.loads((REPO / "crates/autolight-models/assets/stem-models.json").read_text())
    args.destination = checked_directory(args.destination)
    check_tree(args.destination)
    for model, files in manifest.items():
        if not (args.root / "models" / (model + ".mlpackage")).exists():
            if model.startswith("scnet"):
                command = [sys.executable, str(EVIDENCE / "export_scnet.py"), "--root", str(args.root), "--model", model]
            else:
                command = [sys.executable, str(REPO / "scripts/export-stem-cores.py"), model, str(args.root)]
            subprocess.run(command, check=True)
        for relative, expected in files.items():
            source = args.root / "models" / relative
            if not source.is_file() or digest(source) != expected:
                raise SystemExit(f"Export differs from validated resource: {source}. Use the locked exporter environment and rerun fidelity checks before updating stem-models.json.")
        # Only replace an individual package after every file in it has passed its gate.
        for suffix in [".mlpackage", ".onnx"]:
            source = args.root / "models" / (model + suffix)
            target = args.destination / source.name
            if not source.exists():
                continue
            if source.is_dir():
                shutil.copytree(source, target, dirs_exist_ok=True)
            else:
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(source, target)
        print(f"Prepared {model}", flush=True)
    print(f"Model resources: {args.destination}")

if __name__ == "__main__":
    main()
