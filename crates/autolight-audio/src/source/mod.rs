//! Owned audio snapshots, frame-domain validation and private PCM cache lifetime.
mod writer;
use crate::{pcm::PcmReader, viewport::Viewport, waveform::PeakLevel};
use std::{
    fs::{File, Metadata},
    io::BufReader,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};
pub use writer::PcmWriter;
/// Whether a nonempty float32 WAV payload fits RIFF, reserving 128 bytes for its header.
pub fn float32_wav_size_supported(frames: u64, channels: usize) -> bool {
    frames != 0
        && channels != 0
        && frames
            .checked_mul(channels as u64)
            .and_then(|samples| samples.checked_mul(4))
            .and_then(|bytes| bytes.checked_add(128))
            .is_some_and(|bytes| bytes <= u64::from(u32::MAX))
}

/// A source stamp with strict metadata checks and optional content-assisted ctime validation.
/// Use [`Self::capture`] for originals and [`Self::from_metadata`] for finalized private caches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileVersion {
    size: u64,
    modified: Option<SystemTime>,
    content: Option<Arc<ContentStamp>>,
    #[cfg(unix)]
    unix_stamp: UnixMetadataStamp,
}
#[cfg(unix)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct UnixMetadataStamp {
    device: u64,
    inode: u64,
    ctime_seconds: i64,
    ctime_nanoseconds: i64,
}
#[derive(Debug)]
struct ContentStamp {
    digest: [u8; 32],
    accepted: std::sync::Mutex<FileVersion>,
}
impl PartialEq for ContentStamp {
    fn eq(&self, other: &Self) -> bool {
        self.digest == other.digest
    }
}
impl Eq for ContentStamp {}
fn content_digest(mut reader: impl std::io::Read) -> Result<[u8; 32], String> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hash.finalize().into())
}
impl FileVersion {
    /// Captures metadata without reading file contents. Any Unix ctime change is rejected.
    /// Intended for a private PCM cache after its writer has finalized it.
    pub fn from_metadata(metadata: &Metadata) -> Self {
        Self {
            size: metadata.len(),
            modified: metadata.modified().ok(),
            content: None,
            #[cfg(unix)]
            unix_stamp: {
                use std::os::unix::fs::MetadataExt;
                UnixMetadataStamp {
                    device: metadata.dev(),
                    inode: metadata.ino(),
                    ctime_seconds: metadata.ctime(),
                    ctime_nanoseconds: metadata.ctime_nsec(),
                }
            },
        }
    }
    /// Reads and hashes an original, then verifies its metadata snapshot is still current.
    /// Unix ctime-only changes may later be accepted after content verification; clones share
    /// that verified-stamp memoization. Size, mtime and file-identity changes remain rejected.
    pub fn capture(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|e| format!("Cannot check audio version: {e}"))?;
        Self::capture_file(path, &mut file)
    }

    /// Hash this descriptor from the start. The decoder rewinds it before probing.
    pub(crate) fn capture_file(path: &Path, file: &mut File) -> Result<Self, String> {
        use std::io::Seek;
        #[cfg(test)]
        tests::CAPTURES.with(|n| n.set(n.get() + 1));
        let version = Self::from_metadata(&file.metadata().map_err(|e| e.to_string())?);
        file.rewind().map_err(|e| e.to_string())?;
        let digest = content_digest(&mut *file)?;
        version.validate(file, path)?;
        Ok(version.with_content(digest))
    }
    fn with_content(mut self, digest: [u8; 32]) -> Self {
        self.content = Some(Arc::new(ContentStamp {
            digest,
            accepted: std::sync::Mutex::new(self.clone()),
        }));
        self
    }
    fn same_basis(&self, other: &Self) -> bool {
        if self.size != other.size || self.modified != other.modified {
            return false;
        }
        #[cfg(unix)]
        if (self.unix_stamp.device, self.unix_stamp.inode)
            != (other.unix_stamp.device, other.unix_stamp.inode)
        {
            return false;
        }
        true
    }
    /// Checks both the opened descriptor and path against this stamp.
    /// Captured originals can require a content read after a Unix ctime-only change;
    /// metadata-only stamps perform no hash/readback and reject that change immediately.
    pub fn validate(&self, file: &File, path: &Path) -> Result<(), String> {
        for metadata in [file.metadata(), std::fs::metadata(path)] {
            let current = Self::from_metadata(
                &metadata.map_err(|e| format!("Cannot check audio version: {e}"))?,
            );
            if !self.same_basis(&current) {
                return Err("Audio changed; import it again".into());
            }
            #[cfg(unix)]
            if self.unix_stamp != current.unix_stamp {
                // macOS may update access attributes after the open dialog returns.
                // Verify content on a ctime-only change; cache that verified stamp.
                let stamp = self
                    .content
                    .as_ref()
                    .ok_or("Audio changed; import it again")?;
                let mut accepted = stamp
                    .accepted
                    .lock()
                    .map_err(|_| "Cannot check audio version")?;
                if *accepted != current {
                    let content =
                        File::open(path).map_err(|e| format!("Cannot check audio content: {e}"))?;
                    let digest = content_digest(content)?;
                    let after =
                        Self::from_metadata(&std::fs::metadata(path).map_err(|e| e.to_string())?);
                    if digest != stamp.digest || after != current {
                        return Err("Audio changed; import it again".into());
                    }
                    *accepted = current;
                }
            }
        }
        Ok(())
    }
}
/// Finalized float32 PCM with a private cache stamp and temporary-file lifetime.
/// Use [`PcmWriter`] to construct one. Readers do not retain this owner: keep it
/// (or the source/Arc containing it) until reading and final validation have finished.
///
/// ```
/// use autolight_audio::source::PcmWriter;
/// use std::sync::Arc;
/// let mut writer = PcmWriter::raw(48_000, 2)?;
/// writer.write(&[0.25, -0.25, 0.5, -0.5])?;
/// let pcm = Arc::new(writer.finish_pcm(2)?);
/// let retained = pcm.clone();
/// let mut reader = pcm.open_pcm(48_000, 2, 2)?;
/// drop(pcm); // The retained owner keeps the cache alive for the reader.
/// let samples = reader.by_ref().collect::<Result<Vec<_>, _>>()?;
/// assert_eq!(samples, [0.25, -0.25, 0.5, -0.5]);
/// retained.validate(reader.get_ref().get_ref())?;
/// drop(reader); // Retire the reader before its final resource owner.
/// drop(retained);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct DecodedAudio {
    file: tempfile::NamedTempFile,
    version: FileVersion,
}
impl DecodedAudio {
    fn open_audio(&self) -> Result<File, String> {
        let file = File::open(self.file.path()).map_err(|e| format!("Cannot open audio: {e}"))?;
        self.validate(&file)?;
        Ok(file)
    }
    /// Opens the finalized cache, validating its stamp and the caller's expected frame domain.
    /// Samples remain checked for finiteness/truncation as the reader consumes them.
    // Keep reader construction visible to consumers: otherwise buffered per-sample
    // reads lose their inlined fast path (see the owned-PCM comparison).
    #[inline(always)]
    pub fn open_pcm(
        &self,
        sample_rate: u32,
        channels: u16,
        frames: u64,
    ) -> Result<PcmReader, String> {
        crate::validate_channels(usize::from(channels))?;
        let reader = PcmReader::new(BufReader::new(self.open_audio()?))?;
        let spec = reader.spec();
        if spec.sample_rate != sample_rate
            || spec.channels != channels
            || frames.checked_mul(u64::from(channels)) != Some(reader.sample_count())
        {
            return Err("Audio frame domain changed; import it again".into());
        }
        Ok(reader)
    }
    /// Checks the descriptor and current cache path without changing the read position.
    /// Call again after processing to reject changes made during the read.
    pub fn validate(&self, file: &File) -> Result<(), String> {
        self.version.validate(file, self.file.path())
    }
}
#[derive(Debug)]
pub struct WaveformSource {
    /// Original location for labels and provenance; PCM reads use the owned snapshot.
    pub path: PathBuf,
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: u64,
    pub levels: Vec<PeakLevel>,
    pub features: Vec<crate::frequency::FeatureLevel>,
    /// Identity of the imported PCM snapshot, shared by all derived audio.
    pub version: FileVersion,
    /// Owned float32 PCM, retained independently of the original file.
    pub(crate) decoded: Arc<DecodedAudio>,
}
impl WaveformSource {
    /// Retainable PCM owner, shared independently of waveform data and imported identity.
    /// Arc identity identifies the physical cache for retention accounting; cloning it
    /// keeps that cache alive after this waveform source is dropped.
    pub fn pcm(&self) -> &Arc<DecodedAudio> {
        &self.decoded
    }
    /// Checks float32 format, rate, channels and exact interleaved sample count.
    /// File-version validation remains separate.
    pub fn matches_pcm_domain(&self, spec: hound::WavSpec, samples: u64) -> bool {
        spec.sample_format == hound::SampleFormat::Float
            && spec.bits_per_sample == 32
            && spec.sample_rate == self.sample_rate
            && spec.channels == self.channels
            && samples == self.frames * u64::from(self.channels)
    }
    pub fn audio_path(&self) -> &Path {
        self.decoded.file.path()
    }
    pub fn open_audio(&self) -> Result<File, String> {
        crate::validate_channels(usize::from(self.channels))?;
        self.decoded.open_audio()
    }
    /// Opens the owned PCM snapshot and checks its complete float32 frame domain.
    pub fn open_pcm(&self) -> Result<PcmReader, String> {
        self.decoded
            .open_pcm(self.sample_rate, self.channels, self.frames)
    }
    pub fn validate_audio(&self, file: &File) -> Result<(), String> {
        self.decoded.validate(file)
    }
    pub fn feature_at(&self, frame: u64, frames_per_column: u64) -> crate::frequency::BandBin {
        let level = self
            .features
            .iter()
            .find(|level| level.frames_per_bin >= frames_per_column)
            .or_else(|| self.features.last());
        level
            .and_then(|level| level.bins.get((frame / level.frames_per_bin) as usize))
            .copied()
            .unwrap_or_default()
    }

    pub fn duration_seconds(&self) -> f64 {
        self.frames as f64 / self.sample_rate as f64
    }

    pub fn visible_range(&self, view: &Viewport, width: f64, scale: f64) -> (usize, Range<usize>) {
        if !width.is_finite() || width <= 0.0 || self.levels.is_empty() {
            return (0, 0..0);
        }
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let frames_per_pixel = self.sample_rate as f64 / (view.pixels_per_second * scale);
        let level = self
            .levels
            .iter()
            .position(|level| level.frames_per_peak as f64 >= frames_per_pixel / 2.0)
            .unwrap_or(self.levels.len() - 1);
        let bins_per_second = self.sample_rate as f64 / self.levels[level].frames_per_peak as f64;
        let len = self.levels[level].peaks.len();
        let start = (view.start_seconds * bins_per_second).floor() as usize;
        let end = ((view.start_seconds + width / view.pixels_per_second) * bins_per_second).ceil()
            as usize;
        (
            level,
            start.saturating_sub(1).min(len)..end.saturating_add(1).min(len),
        )
    }
}

#[cfg(any(test, feature = "test-support"))]
#[path = "../test_support/pcm.rs"]
pub(crate) mod test_support;

#[cfg(test)]
#[path = "../tests/source.rs"]
pub(crate) mod tests;
