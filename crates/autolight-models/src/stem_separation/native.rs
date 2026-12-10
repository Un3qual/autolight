#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString, c_char};
use std::{ffi::c_void, path::Path};
#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn autolight_stem_open(
        path: *const c_char,
        identity: *const c_char,
        error: *mut c_char,
        checkpoint: unsafe extern "C" fn(*mut c_void) -> i32,
        context: *mut c_void,
    ) -> *mut c_void;
    fn autolight_stem_close(model: *mut c_void);
    fn autolight_stem_predict(
        model: *mut c_void,
        spectrum: *const f32,
        spectrum_count: usize,
        waveform: *const f32,
        waveform_count: usize,
        output: *mut f32,
        output_count: usize,
        time: *mut f32,
        time_count: usize,
        error: *mut c_char,
    ) -> i32;
}
pub(super) struct CoreMl(*mut c_void);
impl CoreMl {
    #[cfg(target_os = "macos")]
    pub fn open(
        path: &Path,
        identity: &str,
        checkpoint: &dyn Fn() -> Result<(), String>,
    ) -> Result<Self, String> {
        use std::os::unix::ffi::OsStrExt;
        let path = CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
        let identity = CString::new(identity).map_err(|e| e.to_string())?;
        let mut message = [0; 1024];
        let mut check = Checkpoint {
            check: checkpoint,
            error: None,
        };
        // SAFETY: all buffers and the callback context live through this synchronous call.
        // The callback catches Rust panics and the bridge retains no context pointer.
        let model = unsafe {
            autolight_stem_open(
                path.as_ptr(),
                identity.as_ptr(),
                message.as_mut_ptr(),
                poll,
                (&mut check as *mut Checkpoint<'_>).cast(),
            )
        };
        if model.is_null() {
            return Err(check.error.unwrap_or_else(|| error(&message)));
        }
        Ok(Self(model))
    }
    #[cfg(not(target_os = "macos"))]
    pub fn open(_: &Path, _: &str, _: &dyn Fn() -> Result<(), String>) -> Result<Self, String> {
        Err("Core ML is available only on macOS".into())
    }
    #[cfg(target_os = "macos")]
    pub fn predict(
        &self,
        spectrum: &[f32],
        waveform: &[f32],
        output: &mut [f32],
        time: &mut [f32],
    ) -> Result<(), String> {
        let mut message = [0; 1024];
        // SAFETY: session is owned here; every pointer has its explicit slice length. The bridge
        // validates model shapes before copying, honors strides, and retains no borrowed buffers.
        let success = unsafe {
            autolight_stem_predict(
                self.0,
                spectrum.as_ptr(),
                spectrum.len(),
                waveform.as_ptr(),
                waveform.len(),
                output.as_mut_ptr(),
                output.len(),
                time.as_mut_ptr(),
                time.len(),
                message.as_mut_ptr(),
            )
        };
        if success == 0 {
            Err(error(&message))
        } else {
            Ok(())
        }
    }
    #[cfg(not(target_os = "macos"))]
    pub fn predict(
        &self,
        _: &[f32],
        _: &[f32],
        _: &mut [f32],
        _: &mut [f32],
    ) -> Result<(), String> {
        let _ = self.0;
        Err("Core ML is available only on macOS".into())
    }
}
#[cfg(target_os = "macos")]
struct Checkpoint<'a> {
    check: &'a dyn Fn() -> Result<(), String>,
    error: Option<String>,
}
#[cfg(target_os = "macos")]
unsafe extern "C" fn poll(context: *mut c_void) -> i32 {
    // SAFETY: open passes exclusive access to a live, stack-owned context; calls are serial.
    let state = unsafe { &mut *context.cast::<Checkpoint<'_>>() };
    state.error = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (state.check)()))
        .unwrap_or_else(|_| Err("Stem checkpoint failed".into()))
        .err();
    i32::from(state.error.is_none())
}
#[cfg(target_os = "macos")]
fn error(message: &[c_char; 1024]) -> String {
    // SAFETY: the bridge always writes a nul-terminated error into this initialized buffer.
    format!(
        "Core ML separation failed: {}",
        unsafe { CStr::from_ptr(message.as_ptr()) }.to_string_lossy()
    )
}
impl Drop for CoreMl {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        {
            // SAFETY: one retained session is released exactly once; no outstanding predictions exist.
            unsafe { autolight_stem_close(self.0) };
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
#[path = "../tests/stem_separation/native_callback.rs"]
mod callback_tests;
