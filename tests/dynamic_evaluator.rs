use core::{cell::Cell, iter::FusedIterator};
use score_set::Evaluator;
use score_set::static_evaluator;

struct BorrowedContext<'a> {
    text: &'a str,
}

macro_rules! dynamic_plan {
    ($context:ty, $output:ty; $($stage:expr),* $(,)?) => {{
        let stages: DynamicStages<'_, $context, $output> =
            vec![$(Box::new($stage)),*];
        Evaluator::from_dynamic(stages)
    }};
}

type DynamicStages<'s, C, O> = Vec<Box<dyn Fn(&C) -> O + Send + Sync + 's>>;

macro_rules! repeated_static_plan {
    ($($stage:literal),* $(,)?) => {
        static_evaluator!($({
            let increment = $stage + 1;
            move |context: &usize| *context + increment
        }),*)
    };
}

struct TrackedOutput {
    drops: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Drop for TrackedOutput {
    fn drop(&mut self) {
        self.drops.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[test]
fn dynamic_panic_keeps_iterator_progress_consistent() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let evaluator = dynamic_plan!((), usize;
        |_: &()| -> usize { panic!("dynamic stage panic") },
        |_: &()| 42,
    );
    let mut cursor = evaluator.cursor(());
    assert!(catch_unwind(AssertUnwindSafe(|| cursor.next())).is_err());
    assert_eq!(cursor.stage_num(), 1);
    assert_eq!(cursor.len(), 1);
    assert_eq!(cursor.next(), Some(42));
    assert_eq!(cursor.next(), None);
}

#[test]
fn empty_and_single_stage_plans_obey_iterator_contracts() {
    let empty = static_evaluator!();
    let mut cursor = empty.cursor::<(), ()>(());
    assert_eq!(cursor.size_hint(), (0, Some(0)));
    assert_eq!(cursor.next(), None);
    assert_eq!(cursor.next(), None);
    assert_eq!(cursor.stage_num(), 0);
    fn assert_fused<I: FusedIterator>(_: &I) {}
    assert_fused(&cursor);

    let dynamic_empty = dynamic_plan!((), (););
    assert_eq!(dynamic_empty.cursor(()).next(), None);

    let single = static_evaluator!((|ctx: &usize| *ctx + 1,));
    let mut cursor = single.cursor(0);
    assert_eq!(cursor.next(), Some(1));
    assert_eq!(cursor.next(), None);
    assert_eq!(cursor.next(), None);
}

#[test]
fn static_and_dynamic_stages_receive_the_same_context_through_shared_references() {
    use std::cell::RefCell;

    struct Context {
        value: i32,
        trace: RefCell<Vec<usize>>,
    }
    let static_plan = static_evaluator!((
        |ctx: &Context| {
            ctx.trace.borrow_mut().push(0);
            ctx.value + 2
        },
        |ctx: &Context| {
            ctx.trace.borrow_mut().push(1);
            ctx.value * 3
        },
        |ctx: &Context| {
            ctx.trace.borrow_mut().push(2);
            ctx.value - 1
        },
    ));
    let dynamic_plan = dynamic_plan!(Context, i32;
        |ctx: &Context| {
            ctx.trace.borrow_mut().push(0);
            ctx.value + 2
        },
        |ctx: &Context| {
            ctx.trace.borrow_mut().push(1);
            ctx.value * 3
        },
        |ctx: &Context| {
            ctx.trace.borrow_mut().push(2);
            ctx.value - 1
        },
    );

    let static_context = Context {
        value: 7,
        trace: RefCell::new(Vec::new()),
    };
    let dynamic_context = Context {
        value: 7,
        trace: RefCell::new(Vec::new()),
    };
    let mut static_cursor = static_plan.cursor(static_context);
    let mut dynamic_cursor = dynamic_plan.cursor(dynamic_context);
    assert_eq!(
        static_cursor.by_ref().collect::<Vec<_>>(),
        dynamic_cursor.by_ref().collect::<Vec<_>>()
    );
    assert_eq!(
        *static_cursor.context().trace.borrow(),
        *dynamic_cursor.context().trace.borrow()
    );
    assert_eq!(*static_cursor.context().trace.borrow(), [0, 1, 2]);
}

#[test]
fn dynamic_stages_can_borrow_configuration_and_context_can_borrow_data() {
    let input = String::from("borrowed dynamic context");
    let bias = String::from("bias");
    type BorrowedStage<'s> = dyn for<'a> Fn(&BorrowedContext<'a>) -> usize + Send + Sync + 's;
    let stages: Vec<Box<BorrowedStage<'_>>> = vec![Box::new(|context: &BorrowedContext<'_>| {
        context.text.len() + bias.len()
    })];
    let evaluator = Evaluator::from_dynamic(stages);
    assert_eq!(
        evaluator.cursor(BorrowedContext { text: &input }).next(),
        Some(input.len() + bias.len())
    );

    let first = String::from("short");
    let first_cursor = evaluator.cursor(BorrowedContext { text: &first });
    {
        let second = String::from("a longer second input");
        let mut second_cursor = evaluator.cursor(BorrowedContext { text: &second });
        assert_eq!(second_cursor.next(), Some(second.len() + bias.len()));
        assert_eq!(second_cursor.next(), None);
    }
    assert_eq!(first_cursor.collect::<Vec<_>>(), [first.len() + bias.len()]);
}

#[test]
fn dynamic_context_and_output_need_not_be_send_or_sync() {
    use std::rc::Rc;

    let evaluator =
        dynamic_plan!(Rc<usize>, Rc<usize>; |context: &Rc<usize>| Rc::new(**context + 1));
    let input = Rc::new(8);
    let output = evaluator.cursor(input.clone()).next().unwrap();
    assert_eq!(*output, 9);
    assert_eq!(*input, 8);
}

#[test]
fn dynamic_stage_counts_and_early_consumption_are_independent() {
    for stage_count in [0, 1, 2, 8, 17, 64] {
        let stages: DynamicStages<'static, usize, usize> = (0..stage_count)
            .map(|increment| {
                Box::new(move |context: &usize| *context + increment + 1)
                    as Box<dyn Fn(&usize) -> usize + Send + Sync>
            })
            .collect();
        let evaluator = Evaluator::from_dynamic(stages);

        for requested_count in [0, 1, stage_count / 2, stage_count] {
            let consume_count = requested_count.min(stage_count);
            let mut cursor = evaluator.cursor(10);
            let outputs = cursor.by_ref().take(consume_count).collect::<Vec<_>>();
            assert_eq!(outputs.len(), consume_count);
            assert_eq!(cursor.context(), &10);
            assert_eq!(cursor.stage_num(), consume_count);
        }
    }
}

#[test]
fn dynamic_evaluator_uses_user_prepared_runtime_stage_sequence() {
    let stage_count = if cfg!(debug_assertions) { 2 } else { 3 };
    let stages: DynamicStages<'static, usize, usize> = (0..stage_count)
        .map(|increment| {
            Box::new(move |context: &usize| *context + increment + 1)
                as Box<dyn Fn(&usize) -> usize + Send + Sync>
        })
        .collect();
    let evaluator = Evaluator::from_dynamic(stages);
    assert_eq!(
        evaluator.cursor(4).collect::<Vec<_>>(),
        (5..5 + stage_count).collect::<Vec<_>>()
    );
}

#[test]
fn evaluator_can_return_output_borrowing_independent_configuration() {
    let label = String::from("borrowed output");
    type Stage<'s> = dyn Fn(&()) -> &'s str + Send + Sync + 's;
    let stages: Vec<Box<Stage<'_>>> = vec![Box::new(|_: &()| label.as_str())];
    let evaluator = Evaluator::from_dynamic(stages);
    assert_eq!(evaluator.cursor(()).next(), Some("borrowed output"));
}

#[test]
fn dynamic_output_ownership_and_drop_are_independent_of_the_cursor() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let drops = Arc::new(AtomicUsize::new(0));
    let calls = Arc::new(AtomicUsize::new(0));
    let escaped = {
        let stages: DynamicStages<'static, (), TrackedOutput> = vec![
            Box::new({
                let drops = Arc::clone(&drops);
                let calls = Arc::clone(&calls);
                move |_: &()| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    TrackedOutput {
                        drops: Arc::clone(&drops),
                    }
                }
            }),
            Box::new({
                let drops = Arc::clone(&drops);
                let calls = Arc::clone(&calls);
                move |_: &()| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    TrackedOutput {
                        drops: Arc::clone(&drops),
                    }
                }
            }),
        ];
        let plan = Evaluator::from_dynamic(stages);
        let mut cursor = plan.cursor(());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        cursor.next().unwrap()
    };
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    drop(escaped);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

#[test]
fn one_dynamic_evaluator_can_run_independent_cursors_concurrently() {
    use std::cell::RefCell;
    use std::sync::{Arc, Barrier};

    struct Work {
        id: usize,
        scratch: RefCell<Vec<usize>>,
    }
    let stages: DynamicStages<'static, Work, usize> = vec![
        Box::new(|context: &Work| {
            context.scratch.borrow_mut().push(context.id + 10);
            context.scratch.borrow()[1]
        }),
        Box::new(|context: &Work| {
            context.scratch.borrow_mut().push(context.id + 20);
            context.scratch.borrow().iter().sum::<usize>()
        }),
    ];
    let evaluator = Evaluator::from_dynamic(stages);
    const THREADS: usize = 4;
    let barrier = Arc::new(Barrier::new(THREADS));
    let results = std::thread::scope(|scope| {
        let handles = (0..THREADS)
            .map(|id| {
                let barrier = Arc::clone(&barrier);
                let evaluator = &evaluator;
                scope.spawn(move || {
                    let context = Work {
                        id,
                        scratch: RefCell::new(vec![id]),
                    };
                    let mut cursor = evaluator.cursor(context);
                    barrier.wait();
                    assert_eq!(cursor.next(), Some(id + 10));
                    assert_eq!(cursor.next(), Some(id * 3 + 30));
                    assert_eq!(cursor.next(), None);
                    (id, cursor.context().scratch.borrow().clone())
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    for (id, scratch) in results {
        assert_eq!(scratch, [id, id + 10, id + 20]);
    }
}

#[test]
fn one_dynamic_evaluator_serves_borrowed_inputs_across_threads() {
    use std::sync::{Arc, Barrier};

    type TextStage = dyn for<'a> Fn(&BorrowedContext<'a>) -> usize + Send + Sync;
    let stages: Vec<Box<TextStage>> = vec![
        Box::new(|context| context.text.len()),
        Box::new(|context| context.text.bytes().filter(|byte| *byte == b'a').count()),
    ];
    let evaluator = Evaluator::from_dynamic(stages);
    const THREADS: usize = 4;
    let barrier = Arc::new(Barrier::new(THREADS));

    std::thread::scope(|scope| {
        let handles = (0..THREADS)
            .map(|index| {
                let barrier = Arc::clone(&barrier);
                let evaluator = &evaluator;
                scope.spawn(move || {
                    let input = format!("{} apples", "a".repeat(index + 1));
                    let mut cursor = evaluator.cursor(BorrowedContext { text: &input });
                    barrier.wait();
                    assert_eq!(cursor.next(), Some(input.len()));
                    assert_eq!(cursor.next(), Some(index + 2));
                    assert_eq!(cursor.next(), None);
                })
            })
            .collect::<Vec<_>>();
        for handle in handles {
            handle.join().unwrap();
        }
    });
}

#[test]
fn dynamic_cursor_operations_match_a_deterministic_reference_machine() {
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for stage_count in [0, 1, 2, 64, 65, 3 + (rng.next() as usize % 29)] {
        let increments = (0..stage_count)
            .map(|_| (rng.next() % 7) as usize)
            .collect::<Vec<_>>();
        let stages: DynamicStages<'static, Cell<usize>, (usize, usize)> = increments
            .iter()
            .copied()
            .enumerate()
            .map(|(index, increment)| {
                Box::new(move |context: &Cell<usize>| {
                    context.set(context.get() + increment);
                    (index, context.get())
                }) as Box<dyn Fn(&Cell<usize>) -> (usize, usize) + Send + Sync>
            })
            .collect();
        let evaluator = Evaluator::from_dynamic(stages);

        for _ in 0..8 {
            let mut expected_context = (rng.next() % 100) as usize;
            let mut expected_stage = 0;
            let mut cursor = evaluator.cursor(Cell::new(expected_context));
            for _ in 0..40 {
                let remaining = stage_count - expected_stage;
                match rng.next() % 4 {
                    0 => {
                        let expected = if expected_stage < stage_count {
                            expected_context += increments[expected_stage];
                            let item = (expected_stage, expected_context);
                            expected_stage += 1;
                            Some(item)
                        } else {
                            None
                        };
                        assert_eq!(cursor.next(), expected);
                    }
                    1 => {
                        let skip = rng.next() as usize % remaining.saturating_add(3);
                        let expected = if skip < remaining {
                            for increment in increments
                                .iter()
                                .copied()
                                .skip(expected_stage)
                                .take(skip + 1)
                            {
                                expected_context += increment;
                            }
                            let index = expected_stage + skip;
                            expected_stage = index + 1;
                            Some((index, expected_context))
                        } else {
                            for increment in &increments[expected_stage..] {
                                expected_context += increment;
                            }
                            expected_stage = stage_count;
                            None
                        };
                        assert_eq!(cursor.nth(skip), expected);
                    }
                    2 => {
                        expected_context = (rng.next() % 100) as usize;
                        cursor.context().set(expected_context);
                    }
                    _ => {
                        assert_eq!(cursor.into_context().get(), expected_context);
                        expected_context = (rng.next() % 100) as usize;
                        expected_stage = 0;
                        cursor = evaluator.cursor(Cell::new(expected_context));
                    }
                }
                assert_eq!(cursor.stage_num(), expected_stage);
                assert_eq!(cursor.len(), stage_count - expected_stage);
                assert_eq!(
                    cursor.size_hint(),
                    (
                        stage_count - expected_stage,
                        Some(stage_count - expected_stage)
                    )
                );
                assert_eq!(cursor.context().get(), expected_context);
                if expected_stage == stage_count {
                    assert_eq!(cursor.next(), None);
                    assert_eq!(cursor.next(), None);
                    assert_eq!(cursor.stage_num(), stage_count);
                    break;
                }
            }
        }
    }
}

#[test]
fn static_and_dynamic_plans_have_constant_sized_cursor_state() {
    let static_small = static_evaluator!((|n: &usize| *n,));
    let static_large = repeated_static_plan!(
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
        48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64
    );
    assert_eq!(
        core::mem::size_of_val(&static_small.cursor(0)),
        core::mem::size_of_val(&static_large.cursor(0))
    );

    let dynamic_small = dynamic_plan!(usize, usize; |n: &usize| *n);
    let dynamic_large = dynamic_plan!(usize, usize;
        |n: &usize| *n,
        |n: &usize| *n,
        |n: &usize| *n,
    );
    assert_eq!(
        core::mem::size_of_val(&dynamic_small.cursor(0)),
        core::mem::size_of_val(&dynamic_large.cursor(0))
    );
}
