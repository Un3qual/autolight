use serde::Serialize;
use std::time::Instant;
#[derive(Clone, Default, Serialize)]
pub struct Reading {
    pub cpu_percent: Option<f64>,
    pub resident_bytes: Option<u64>,
    pub threads: Option<i32>,
}
#[derive(Default)]
pub struct Sampler {
    previous: Option<(Instant, u64)>,
}
impl Sampler {
    pub fn sample(&mut self) -> Reading {
        let Some((cpu_ns, resident_bytes, threads)) = counters() else {
            return Reading::default();
        };
        let now = Instant::now();
        let cpu_percent = self.previous.and_then(|(at, cpu)| {
            let seconds = now.saturating_duration_since(at).as_secs_f64();
            (seconds > 0.0).then_some(cpu_ns.saturating_sub(cpu) as f64 / 1e9 / seconds * 100.0)
        });
        self.previous = Some((now, cpu_ns));
        Reading {
            cpu_percent,
            resident_bytes: Some(resident_bytes),
            threads: Some(threads),
        }
    }
    pub fn reset(&mut self) {
        self.previous = None;
    }
}
#[cfg(target_os = "macos")]
fn counters() -> Option<(u64, u64, i32)> {
    let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::zeroed();
    let size = std::mem::size_of::<libc::proc_taskinfo>();
    // SAFETY: libproc writes at most the supplied size to this aligned struct.
    // Read it only after the kernel confirms that it filled the entire buffer.
    let written = unsafe {
        libc::proc_pidinfo(
            std::process::id() as i32,
            libc::PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast(),
            size as i32,
        )
    };
    if written != size as i32 {
        return None;
    }
    // SAFETY: a successful full-size PROC_PIDTASKINFO result initialized all fields.
    let info = unsafe { info.assume_init() };
    Some((
        info.pti_total_user.saturating_add(info.pti_total_system),
        info.pti_resident_size,
        info.pti_threadnum,
    ))
}
#[cfg(not(target_os = "macos"))]
fn counters() -> Option<(u64, u64, i32)> {
    None
}
