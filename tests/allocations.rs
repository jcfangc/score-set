use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use score_set::{EvaluatorBuilder, Local};
use std::alloc::{GlobalAlloc, Layout, System};

struct CountingAllocator;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn creating_and_advancing_evaluations_does_not_allocate() {
    let static_plan = EvaluatorBuilder::new_static()
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        })
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        })
        .build();
    let dynamic_plan = EvaluatorBuilder::new_dynamic::<Local, usize, usize>()
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        })
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        })
        .build();

    ALLOCATIONS.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    let built_static_plan = EvaluatorBuilder::new_static()
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        })
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        })
        .build();
    let built_static_sum = built_static_plan.iter(0).sum::<usize>();
    let static_sum = static_plan.iter(0).sum::<usize>();
    let dynamic_sum = dynamic_plan.iter(0).sum::<usize>();
    TRACKING.store(false, Ordering::SeqCst);

    assert_eq!((built_static_sum, static_sum, dynamic_sum), (3, 3, 3));
    assert_eq!(ALLOCATIONS.load(Ordering::SeqCst), 0);
}
