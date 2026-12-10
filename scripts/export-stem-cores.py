#!/usr/bin/env python3
"""Developer-only native export; no Python dependency in the application."""
import argparse
import sys, types
from pathlib import Path
import torch
import coremltools as ct
# Reuse the pinned checkpoint loader used by the reference evaluation.
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'docs/evidence/stem-separation'))
from asset_workspace import checked_workspace
from probe import load_model
torch.backends.mha.set_fastpath_enabled(False)
torch.set_num_threads(4)
torch.set_num_interop_threads(1)
class DemucsCore(torch.nn.Module):
    def __init__(self, model):
        super().__init__()
        self.model = model
        assert model.cac
        def spec(m, _): return self.spectrum
        def magnitude(m, z): return z
        def mask(m, z, x): return x
        def ispec(m, z, length=None, scale=0):
            self.output_spectrum = z
            return torch.zeros(1,4,2,343980, device=z.device)
        model._spec = types.MethodType(spec, model)
        model._magnitude = types.MethodType(magnitude, model)
        model._mask = types.MethodType(mask, model)
        model._ispec = types.MethodType(ispec, model)
    def forward(self, waveform, spectrum):
        self.spectrum = spectrum
        time = self.model(waveform)
        return self.output_spectrum, time
class RoformerCore(torch.nn.Module):
    def __init__(self, model):
        super().__init__()
        self.model = model
    def forward(self, spectrum):
        # spectrum [1, 1025*2, 1101, 2], frequency-major stereo real/imag.
        m = self.model
        x = spectrum.permute(0,2,1,3).reshape(1,1101,4100)
        x = m.band_split(x)
        for time, frequency in m.layers:
            x = x.permute(0,2,1,3).reshape(62,1101,384)
            x = time(x)
            x = x.reshape(1,62,1101,384).permute(0,2,1,3).reshape(1101,62,384)
            x = frequency(x).reshape(1,1101,62,384)
        x = m.final_norm(x)
        mask = torch.stack([fn(x) for fn in m.mask_estimators], dim=1)
        mask = mask.reshape(1,4,1101,2050,2).permute(0,1,3,2,4)
        real = spectrum[:,None,:,:,0]*mask[:,:,:,:,0]-spectrum[:,None,:,:,1]*mask[:,:,:,:,1]
        imag = spectrum[:,None,:,:,0]*mask[:,:,:,:,1]+spectrum[:,None,:,:,1]*mask[:,:,:,:,0]
        out = torch.stack((real,imag),dim=-1)
        if m.zero_dc: out = torch.cat((torch.zeros_like(out[:,:,:2]),out[:,:,2:]),dim=2)
        return out
def main(name, root):
    root = checked_workspace(root, "models", "sources")
    model, chunk, stems = load_model(root, name)
    signal = torch.randn(1,2,chunk)*.02
    with torch.inference_mode():
        reference = model(signal)
        if name == 'htdemucs':
            spec = model._spec(signal)
            real = model._magnitude(spec)
            ispec = model._ispec
            core = DemucsCore(model).eval()
            sample = (signal, real)
            spectral, time = core(*sample)
            complex_out = torch.view_as_complex(spectral.reshape(1,4,2,2,2048,336).permute(0,1,2,4,5,3).contiguous())
            actual = ispec(complex_out,chunk)+time
            inputs=[ct.TensorType(name='waveform',shape=signal.shape),ct.TensorType(name='spectrum',shape=real.shape)]
        else:
            raw = torch.stft(signal.reshape(2,-1),**model.stft_kwargs,window=model.stft_window_fn(device=signal.device),return_complex=True)
            real = torch.view_as_real(raw).reshape(1,2,1025,1101,2).permute(0,2,1,3,4).reshape(1,2050,1101,2)
            core=RoformerCore(model).eval()
            out=core(real)
            complex_out=torch.view_as_complex(out.contiguous()).reshape(1,4,1025,2,1101).permute(0,1,3,2,4).reshape(8,1025,1101)
            actual=torch.istft(complex_out,**model.stft_kwargs,window=model.stft_window_fn(device=signal.device),length=chunk).reshape(1,4,2,chunk)
            sample=(real,)
            inputs=[ct.TensorType(name='spectrum',shape=real.shape)]
        print('core parity', name, (reference-actual).abs().max().item(),flush=True)
        assert (reference-actual).abs().max()<1e-5
        trace=torch.jit.trace(core,sample,check_trace=False,strict=False)
        # FP16 RoFormer failed the multi-chunk waveform fidelity gate. Retain
        # full precision here; HTDemucs passes the same gate with FP16.
        precision = ct.precision.FLOAT32 if name == "bs-roformer" else ct.precision.FLOAT16
        result=ct.convert(trace,inputs=inputs,minimum_deployment_target=ct.target.macOS13,convert_to='mlprogram',compute_precision=precision,compute_units=ct.ComputeUnit.CPU_AND_GPU)
        result.save(str(root/'models'/f'{name}.mlpackage'))
        # Protobuf map ordering varies between processes; pin equivalent graphs
        # to deterministic bytes before the app checks their resource digest.
        graph = root / 'models' / f'{name}.mlpackage/Data/com.apple.CoreML/model.mlmodel'
        graph.write_bytes(ct.utils.load_spec(str(graph)).SerializeToString(deterministic=True))
        print('exported',name,flush=True)
if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("name", choices=["htdemucs", "bs-roformer"])
    parser.add_argument("root", type=Path)
    args = parser.parse_args()
    main(args.name, args.root)
