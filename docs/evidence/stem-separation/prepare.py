#!/usr/bin/env python3
"""Fetch pinned evaluation assets into a local cache."""

import argparse
import hashlib
import io
import json
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath

from asset_workspace import DEFAULT_ROOT, checked_workspace


def main(root, skip_corpus=False):
    trees = ("downloads", "models", "sources")
    if not skip_corpus:
        trees += ("corpus",)
    root = checked_workspace(root, *trees)
    assets = json.loads(Path(__file__).with_name("assets.json").read_text())
    for asset in assets:
        if skip_corpus and asset["kind"] == "corpus-zip":
            continue
        target = root / asset["path"]
        if target.is_file() and hashlib.sha256(target.read_bytes()).hexdigest() == asset["sha256"]:
            continue
        archive_cache = root / "downloads" / (asset["sha256"] + ".zip")
        if asset["kind"] != "file" and archive_cache.is_file():
            data = archive_cache.read_bytes()
        else:
            print("Fetching", asset["url"], flush=True)
            with urllib.request.urlopen(asset["url"], timeout=180) as response:
                data = response.read()
        if hashlib.sha256(data).hexdigest() != asset["sha256"]:
            raise ValueError("Asset checksum mismatch: " + asset["url"])
        if asset["kind"] == "file":
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
            continue
        archive_cache.parent.mkdir(parents=True, exist_ok=True)
        if not archive_cache.is_file():
            archive_cache.write_bytes(data)
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            for item in archive.infolist():
                if item.is_dir():
                    continue
                parts = PurePosixPath(item.filename).parts
                if asset["kind"] == "source-zip":
                    parts = parts[1:]
                elif not (parts[0] == "test" and parts[-1].endswith(".mp4")):
                    continue
                if not parts or ".." in parts or any(part.startswith("/") for part in parts):
                    raise ValueError("Invalid archive path: " + item.filename)
                dest = target.joinpath(*parts)
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(archive.read(item))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=DEFAULT_ROOT)
    parser.add_argument("--skip-corpus", action="store_true")
    args = parser.parse_args()
    main(args.root, args.skip_corpus)
