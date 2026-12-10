use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
thread_local! { static COUNT: Cell<Option<usize>> = const { Cell::new(None) }; }
thread_local! { static DEALLOCATIONS: Cell<Option<(usize, usize)>> = const { Cell::new(None) }; }
struct Counter;
#[global_allocator]
static ALLOCATOR: Counter = Counter;
fn count() {
    let _ = COUNT.try_with(|n| {
        if let Some(value) = n.get() {
            n.set(Some(value + 1));
        }
    });
}
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        let _ = DEALLOCATIONS.try_with(|n| {
            if let Some((size, count)) = n.get()
                && size == layout.size()
            {
                n.set(Some((size, count + 1)));
            }
        });
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(ptr, layout, size) }
    }
}
pub fn measure(f: impl FnOnce()) -> usize {
    COUNT.with(|n| n.set(Some(0)));
    f();
    COUNT.with(|n| n.replace(None).unwrap())
}
pub fn measure_deallocations(size: usize, f: impl FnOnce()) -> usize {
    DEALLOCATIONS.with(|n| n.set(Some((size, 0))));
    f();
    DEALLOCATIONS.with(|n| n.replace(None).unwrap().1)
}
