use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use score_set::{EvaluatorBuilder, Local, Owned};
use std::alloc::{GlobalAlloc, Layout, System};

struct CountingAllocator;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

struct ReusableContext {
    input: [usize; 32],
    scratch: Vec<usize>,
}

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
    let dynamic_plan = EvaluatorBuilder::new_dynamic::<Local, Owned<usize>, usize>()
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        })
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        })
        .build();
    let buffer_plan = EvaluatorBuilder::new_static()
        .stage(|context: &mut ReusableContext| {
            context.scratch.clear();
            context.scratch.extend_from_slice(&context.input);
            context.scratch.iter().sum::<usize>()
        })
        .stage(|context: &mut ReusableContext| {
            for value in &mut context.scratch {
                *value *= 2;
            }
            context.scratch.iter().sum::<usize>()
        })
        .build();
    let buffer_context = ReusableContext {
        input: [1; 32],
        scratch: Vec::with_capacity(32),
    };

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
    let mut buffer_evaluation = buffer_plan.iter(buffer_context);
    let buffer_outputs = [
        buffer_evaluation.next().unwrap(),
        buffer_evaluation.next().unwrap(),
    ];
    let buffer_context = buffer_evaluation.into_context();
    TRACKING.store(false, Ordering::SeqCst);

    assert_eq!((built_static_sum, static_sum, dynamic_sum), (3, 3, 3));
    assert_eq!(buffer_outputs, [32, 64]);
    assert_eq!(buffer_context.scratch.capacity(), 32);
    assert_eq!(ALLOCATIONS.load(Ordering::SeqCst), 0);
}
