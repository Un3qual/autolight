//! Release-only probes share the default allocator and count only the calling thread.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    hint::black_box,
    time::Instant,
};

thread_local! {
    static COUNTS: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}
struct Allocator;
#[global_allocator]
static ALLOCATOR: Allocator = Allocator;
fn record(bytes: usize) {
    let _ = COUNTS.try_with(|counts| {
        if let Some((calls, total)) = counts.get() {
            counts.set(Some((calls + 1, total + bytes)));
        }
    });
}
// SAFETY: all operations forward the unchanged pointer/layout to the system allocator.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(size);
        unsafe { System.realloc(ptr, layout, size) }
    }
}

pub(crate) fn measure<T>(name: &str, iterations: usize, mut work: impl FnMut() -> T) {
    black_box(work());
    let mut samples = [0.0_f64; 9];
    for elapsed in &mut samples {
        let start = Instant::now();
        for _ in 0..iterations {
            black_box(work());
        }
        *elapsed = start.elapsed().as_nanos() as f64 / iterations as f64;
    }
    COUNTS.with(|counts| counts.set(Some((0, 0))));
    for _ in 0..iterations {
        black_box(work());
    }
    let (allocations, bytes) = COUNTS.with(|counts| counts.replace(None).unwrap());
    samples.sort_by(f64::total_cmp);
    eprintln!(
        "REUSE_PROBE {name} ns={:.3} allocations={:.3} allocated_bytes={:.3}",
        samples[4],
        allocations as f64 / iterations as f64,
        bytes as f64 / iterations as f64
    );
}
