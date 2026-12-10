use crate::timeline::waveform::theme::{THEMES, WaveformTheme, by_id};
use std::{
    io::Read,
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Clone)]
pub struct Preferences {
    path: Option<PathBuf>,
    writer: Arc<Mutex<u64>>,
}
impl Preferences {
    pub fn at(path: Option<PathBuf>) -> Self {
        Self {
            path,
            writer: Arc::new(Mutex::new(0)),
        }
    }
    pub fn system() -> Self {
        Self::at(std::env::var_os("HOME").map(|home| {
            PathBuf::from(home).join("Library/Application Support/Autolight/waveform-theme")
        }))
    }
    pub fn load(&self) -> &'static WaveformTheme {
        let read = || -> Option<&'static WaveformTheme> {
            let mut bytes = vec![];
            std::fs::File::open(self.path.as_ref()?)
                .ok()?
                .take(257)
                .read_to_end(&mut bytes)
                .ok()?;
            if bytes.len() > 256 {
                return None;
            }
            by_id(std::str::from_utf8(&bytes).ok()?.trim())
        };
        read().unwrap_or(&THEMES[0])
    }
    pub fn save(&self, id: &str, revision: u64) -> Result<(), String> {
        if by_id(id).is_none() {
            return Err("Unknown waveform theme".into());
        }
        // Serialize shutdown flush with an in-flight background write.
        let mut writer = self
            .writer
            .lock()
            .map_err(|_| "Theme settings writer failed")?;
        if revision < *writer {
            return Ok(());
        }
        let Some(path) = &self.path else {
            return Ok(());
        };
        let parent = path.parent().ok_or("Theme settings have no directory")?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(parent)?;
            std::fs::write(&temp, format!("{id}\n"))?;
            std::fs::rename(&temp, path)
        };
        let result = write();
        if result.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        result.map_err(|error| format!("Could not save waveform theme: {error}"))?;
        *writer = revision;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/timeline/waveform_settings.rs"]
pub mod tests;
