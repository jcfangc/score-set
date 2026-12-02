use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use score_set::{Evaluator, Vs01, static_evaluator};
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
    let dynamic_plan = Evaluator::new_dynamic::<usize, usize>()
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        })
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        });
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
    let small_weights = [0.125_f64; 8];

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
    let mut static_early = static_plan.iter(0);
    assert_eq!(static_early.next(), Some(1));
    let mut dynamic_early = dynamic_plan.iter(0);
    assert_eq!(dynamic_early.next(), Some(1));
    let mut buffer_evaluation = buffer_plan.iter(buffer_context);
    let buffer_outputs = [
        buffer_evaluation.next().unwrap(),
        buffer_evaluation.next().unwrap(),
    ];
    let buffer_context = buffer_evaluation.into_context();
    let mut reused_evaluation = buffer_plan.iter(buffer_context);
    let reused_outputs = [
        reused_evaluation.next().unwrap(),
        reused_evaluation.next().unwrap(),
    ];
    let reused_context = reused_evaluation.into_context();
    TRACKING.store(false, Ordering::SeqCst);

    assert_eq!((built_static_sum, static_sum, dynamic_sum), (3, 3, 3));
    assert_eq!(buffer_outputs, [32, 64]);
    assert_eq!(reused_outputs, [32, 64]);
    assert_eq!(reused_context.scratch.capacity(), 32);
    assert_eq!(ALLOCATIONS.load(Ordering::SeqCst), 0);

    ALLOCATIONS.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    let array = Vs01::try_new(small_weights, 0.0).unwrap();
    TRACKING.store(false, Ordering::SeqCst);
    assert_eq!(array.values(), small_weights);
    assert_eq!(ALLOCATIONS.load(Ordering::SeqCst), 1);

    let input = vec![0.125_f64; 8];
    ALLOCATIONS.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    let owned_vec = Vs01::try_new(input, 0.0).unwrap();
    TRACKING.store(false, Ordering::SeqCst);
    assert_eq!(owned_vec.values(), small_weights);
    assert_eq!(ALLOCATIONS.load(Ordering::SeqCst), 1);

    ALLOCATIONS.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    let lazy = (0..8).map(|_| 0.125_f64);
    let lazy_set = Vs01::try_new(lazy, 0.0).unwrap();
    TRACKING.store(false, Ordering::SeqCst);
    assert_eq!(lazy_set.values(), small_weights);
    assert_eq!(ALLOCATIONS.load(Ordering::SeqCst), 1);
}
