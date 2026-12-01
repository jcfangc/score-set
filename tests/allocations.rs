use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use score_set::{EvaluatorBuilder, Vs01, static_evaluator};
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
    let static_plan = static_evaluator!((
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
    ));
    let dynamic_plan = EvaluatorBuilder::new_dynamic::<usize, usize>()
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        })
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        })
        .build();
    let buffer_plan = static_evaluator!((
        |context: &mut ReusableContext| {
            context.scratch.clear();
            context.scratch.extend_from_slice(&context.input);
            context.scratch.iter().sum::<usize>()
        },
        |context: &mut ReusableContext| {
            for value in &mut context.scratch {
                *value *= 2;
            }
            context.scratch.iter().sum::<usize>()
        },
    ));
    let buffer_context = ReusableContext {
        input: [1; 32],
        scratch: Vec::with_capacity(32),
    };

    ALLOCATIONS.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    let built_static_plan = static_evaluator!((
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
    ));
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

    ALLOCATIONS.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    let array = Vs01::try_new([0.25_f64, 0.75], 0.0).unwrap();
    TRACKING.store(false, Ordering::SeqCst);
    assert_eq!(array.values(), [0.25, 0.75]);
    assert_eq!(ALLOCATIONS.load(Ordering::SeqCst), 1);

    let input = vec![0.25_f64, 0.75];
    ALLOCATIONS.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    let owned_vec = Vs01::try_new(input, 0.0).unwrap();
    TRACKING.store(false, Ordering::SeqCst);
    assert_eq!(owned_vec.values(), [0.25, 0.75]);
    assert_eq!(ALLOCATIONS.load(Ordering::SeqCst), 1);

    ALLOCATIONS.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    let lazy = (0..4).map(|_| 0.25_f64);
    let lazy_set = Vs01::try_new(lazy, 0.0).unwrap();
    TRACKING.store(false, Ordering::SeqCst);
    assert_eq!(lazy_set.values(), [0.25, 0.25, 0.25, 0.25]);
    assert_eq!(ALLOCATIONS.load(Ordering::SeqCst), 1);
}
