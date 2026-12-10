"""Generate controlled mono HPSS fixtures with Librosa 0.11.0; no app dependency."""
import json
from pathlib import Path
import warnings

import librosa
import numpy as np

assert librosa.__version__ == "0.11.0"
cases = []
for length in (1, 503, 8193):
    t = np.arange(length) / 44100
    signal = (0.25 * np.sin(2 * np.pi * 440 * t)).astype(np.float32)
    signal[::997] += np.float32(0.6)
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", UserWarning)
        spectrum = librosa.stft(signal, n_fft=2048, hop_length=512,
                                window="hann", center=True, pad_mode="constant",
                                dtype=np.complex128)
    harmonic, percussive = librosa.decompose.hpss(spectrum, kernel_size=31,
                                                power=2.0, margin=1.0)
    restore = lambda value: librosa.istft(value, hop_length=512, window="hann",
                                          center=True, length=length).astype(np.float32).tolist()
    cases.append({"input": signal.tolist(), "harmonic": restore(harmonic),
                  "percussive": restore(percussive)})
target = Path(__file__).resolve().parents[3] / "crates/autolight-analysis/src/tests/fixtures/hpss/reference.json"
target.write_text(json.dumps({"librosa": librosa.__version__, "cases": cases}, separators=(",", ":")) + "\n")
print(f"Wrote {target}: {target.stat().st_size} bytes")
