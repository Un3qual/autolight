#!/usr/bin/env python3
"""Fetch the pinned full Beat This! weights before building the GPUI app."""
import hashlib
import json
from pathlib import Path
import urllib.request

assets = Path(__file__).resolve().parents[1] / 'crates/autolight-models/assets/beat-this'
for model in json.loads((assets / 'models.json').read_text()):
    target = assets / model['name']
    if not target.exists():
        with urllib.request.urlopen(model['url'], timeout=60) as response:
            data = response.read()
        if hashlib.sha256(data).hexdigest() != model['sha256']:
            raise RuntimeError('Downloaded model checksum mismatch: ' + model['name'])
        target.write_bytes(data)
    if hashlib.sha256(target.read_bytes()).hexdigest() != model['sha256']:
        raise RuntimeError('Model checksum mismatch; remove and fetch again: ' + str(target))
    print('Verified', model['name'])
