use core::iter::FusedIterator;
use score_set::{Evaluator, static_evaluator};

#[derive(Debug, PartialEq)]
struct Context {
    value: i32,
    trace: Vec<i32>,
}

struct BorrowedContext<'a> {
    text: &'a str,
}

macro_rules! repeated_static_plan {
    ($($stage:literal),* $(,)?) => {
        static_evaluator!($({
            let increment = $stage + 1;
            move |context: &mut usize| {
                *context += increment;
                *context
            }
        }),*)
    };
}

#[test]
fn static_evaluation_is_lazy_ordered_reusable_and_exact_sized() {
    let evaluator = static_evaluator!((
        |ctx: &mut Context| {
            ctx.value += 2;
            ctx.trace.push(0);
            format!("first:{}", ctx.value)
        },
        |ctx: &mut Context| {
            ctx.value *= 3;
            ctx.trace.push(1);
            format!("second:{}", ctx.value)
        },
        |ctx: &mut Context| {
            ctx.value -= 1;
            ctx.trace.push(2);
            format!("third:{}", ctx.value)
        },
    ));

    let context = Context {
        value: 1,
        trace: Vec::new(),
    };
    let mut first = evaluator.iter(context);
    assert_eq!(first.stage_num(), 0);
    assert_eq!(first.context().trace, []);
    assert_eq!(first.size_hint(), (3, Some(3)));
    assert_eq!(first.next().as_deref(), Some("first:3"));
    assert_eq!(first.stage_num(), 1);
    assert_eq!(first.context().trace, [0]);
    assert_eq!(first.next().as_deref(), Some("second:9"));
    first.context_mut().value += 10;
    assert_eq!(first.next().as_deref(), Some("third:18"));
    assert_eq!(first.next(), None);
    assert_eq!(first.next(), None);
    assert_eq!(first.stage_num(), 3);
    assert_eq!(
        first.context(),
        &Context {
            value: 18,
            trace: vec![0, 1, 2]
        }
    );

    let second = evaluator
        .iter(Context {
            value: 5,
            trace: Vec::new(),
        })
        .collect::<Vec<_>>();
    assert_eq!(second, ["first:7", "second:21", "third:20"]);
}

#[test]
fn a_panicking_stage_advances_the_cursor_before_calling_user_code() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let evaluator = static_evaluator!((
        |_: &mut ()| -> usize { panic!("stage panic") },
        |_: &mut ()| 42,
    ));
    let mut evaluation = evaluator.iter(());

    assert!(catch_unwind(AssertUnwindSafe(|| evaluation.next())).is_err());
    assert_eq!(evaluation.stage_num(), 1);
    assert_eq!(evaluation.len(), 1);
    assert_eq!(evaluation.next(), Some(42));
    assert_eq!(evaluation.next(), None);
}

#[test]
fn a_panicking_dynamic_stage_keeps_exact_size_and_progress_consistent() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let evaluator = Evaluator::new_dynamic::<(), usize>()
        .stage(|_: &mut ()| -> usize { panic!("dynamic stage panic") })
        .stage(|_: &mut ()| 42);
    let mut evaluation = evaluator.iter(());

    assert!(catch_unwind(AssertUnwindSafe(|| evaluation.next())).is_err());
    assert_eq!(evaluation.stage_num(), 1);
    assert_eq!(evaluation.len(), 1);
    assert_eq!(evaluation.next(), Some(42));
    assert_eq!(evaluation.next(), None);
}

#[test]
fn static_empty_and_single_stage_plans_obey_iterator_contracts() {
    let empty = static_evaluator!(());
    let mut iter = empty.iter::<(), ()>(());
    assert_eq!(iter.size_hint(), (0, Some(0)));
    assert!(iter.next().is_none());
    assert!(iter.next().is_none());
    assert_eq!(iter.stage_num(), 0);
    fn assert_fused<I: FusedIterator>(_: &I) {}
    assert_fused(&iter);

    let dynamic_empty = Evaluator::new_dynamic::<(), ()>();
    assert_eq!(dynamic_empty.iter(()).next(), None);

    let single = static_evaluator!((|ctx: &mut usize| {
        *ctx += 1;
        *ctx
    },));
    let mut iter = single.iter(0);
    assert_eq!(iter.next(), Some(1));
    assert_eq!(iter.next(), None);
    assert_eq!(iter.next(), None);
}

#[test]
fn dynamic_stages_can_borrow_configuration_and_share_one_context() {
    let factor = 4;
    let evaluator = Evaluator::new_dynamic::<i32, i32>()
        .stage(|ctx: &mut i32| {
            *ctx += factor;
            *ctx
        })
        .stage(|ctx: &mut i32| {
            *ctx *= 2;
            *ctx
        });

    let mut first = evaluator.iter(1);
    let mut second = evaluator.iter(10);
    assert_eq!(first.size_hint(), (2, Some(2)));
    assert_eq!(first.next(), Some(5));
    assert_eq!(second.next(), Some(14));
    assert_eq!(first.next(), Some(10));
    assert_eq!(second.next(), Some(28));
    assert_eq!(first.next(), None);
    assert_eq!(first.next(), None);
    assert_eq!(second.next(), None);
    assert_eq!(first.into_context(), 10);
    assert_eq!(second.into_context(), 28);
}

#[test]
fn shared_dynamic_and_static_plans_are_send_and_sync_when_their_stages_are() {
    fn assert_send_sync<T: Send + Sync>(_: &T) {}

    let static_plan = static_evaluator!((|ctx: &mut usize| {
        *ctx += 1;
        *ctx
    },));
    assert_send_sync(&static_plan);

    let shared = Evaluator::new_dynamic::<usize, usize>().stage(|ctx: &mut usize| {
        *ctx += 1;
        *ctx
    });
    assert_send_sync(&shared);
}

#[test]
fn shared_evaluation_can_move_threads_when_its_context_can() {
    let evaluator = Evaluator::new_dynamic::<usize, usize>().stage(|context: &mut usize| {
        *context += 1;
        *context
    });
    let evaluation = evaluator.iter(4);
    std::thread::scope(|scope| {
        let handle = scope.spawn(move || {
            let mut evaluation = evaluation;
            assert_eq!(evaluation.next(), Some(5));
            assert_eq!(evaluation.into_context(), 5);
        });
        handle.join().unwrap();
    });
}

#[test]
fn dynamic_plan_accepts_a_short_lived_context_type() {
    let evaluator = Evaluator::new_dynamic::<String, usize>().stage(|ctx: &mut String| ctx.len());
    let text = String::from("short-lived input");
    let expected = text.len();
    assert_eq!(evaluator.iter(text).next(), Some(expected));
}

#[test]
fn dynamic_stages_do_not_impose_send_sync_on_context_or_output() {
    use std::rc::Rc;

    let evaluator = Evaluator::new_dynamic::<Rc<usize>, Rc<usize>>()
        .stage(|context: &mut Rc<usize>| Rc::new(**context + 1));
    let input = Rc::new(8);
    let output = evaluator.iter(input.clone()).next().unwrap();
    assert_eq!(*output, 9);
    assert_eq!(*input, 8);
}

#[test]
fn static_stages_can_capture_non_send_configuration() {
    use std::cell::Cell;
    use std::rc::Rc;

    let count = Rc::new(Cell::new(0));
    let evaluator = static_evaluator!(move |context: &mut usize| {
        count.set(count.get() + 1);
        *context += count.get();
        *context
    });
    assert_eq!(evaluator.iter(10).next(), Some(11));
    assert_eq!(evaluator.iter(20).next(), Some(22));
}

#[test]
fn static_plan_can_process_context_with_a_short_borrowed_field() {
    let evaluator = static_evaluator!((|context: &mut BorrowedContext<'_>| context.text.len(),));

    let text = String::from("borrowed input");
    let evaluation = evaluator.iter(BorrowedContext { text: &text });
    assert_eq!(evaluation.collect::<Vec<_>>(), [text.len()]);

    {
        let first_text = String::from("short one");
        assert_eq!(
            evaluator.iter(BorrowedContext { text: &first_text }).last(),
            Some(first_text.len())
        );
    }
    {
        let second_text = String::from("another short input");
        assert_eq!(
            evaluator
                .iter(BorrowedContext { text: &second_text })
                .last(),
            Some(second_text.len())
        );
    }
}

#[test]
fn static_plan_can_borrow_configuration_and_reuse_disjoint_context_lifetimes() {
    let config = String::from("shared config");
    let evaluator =
        static_evaluator!(|context: &mut BorrowedContext<'_>| context.text.len() + config.len(),);

    {
        let input = String::from("first input");
        assert_eq!(
            evaluator.iter(BorrowedContext { text: &input }).next(),
            Some(24)
        );
    }
    {
        let input = String::from("a different, short-lived input");
        assert_eq!(
            evaluator.iter(BorrowedContext { text: &input }).next(),
            Some(43)
        );
    }
}

#[test]
fn empty_and_error_outputs_are_values_not_evaluator_control_flow() {
    let evaluator = static_evaluator!((
        |_: &mut ()| None::<Result<(), &'static str>>,
        |_: &mut ()| Some(Err("stage error")),
    ));
    let mut iter = evaluator.iter(());
    assert_eq!(iter.next(), Some(None));
    assert_eq!(iter.next(), Some(Some(Err("stage error"))));
    assert_eq!(iter.next(), None);
}

#[test]
fn dynamic_stage_counts_and_early_consumption_scale_linearly() {
    for stage_count in [0, 1, 2, 8, 17, 64] {
        let mut evaluator = Evaluator::new_dynamic::<usize, usize>();
        for _ in 0..stage_count {
            evaluator = evaluator.stage(|context: &mut usize| {
                *context += 1;
                *context
            });
        }

        for requested_count in [0, 1, stage_count / 2, stage_count] {
            let consume_count = requested_count.min(stage_count);
            let mut evaluation = evaluator.iter(0);
            let outputs = evaluation.by_ref().take(consume_count).collect::<Vec<_>>();
            assert_eq!(outputs.len(), consume_count);
            assert_eq!(evaluation.context(), &consume_count);
            assert_eq!(evaluation.stage_num(), consume_count);
        }
    }
}

#[test]
fn dynamic_evaluator_can_add_stages_after_prior_evaluations_finish() {
    let evaluator =
        Evaluator::new_dynamic::<usize, usize>().stage(|context: &mut usize| *context + 1);

    {
        let mut evaluation = evaluator.iter(4);
        assert_eq!(evaluation.next(), Some(5));
    }

    let evaluator = evaluator.stage(|context: &mut usize| *context + 2);
    assert_eq!(evaluator.iter(4).collect::<Vec<_>>(), [5, 6]);
}

#[test]
fn dynamic_context_can_contain_a_borrow() {
    let input = String::from("borrowed dynamic context");
    let evaluator = Evaluator::new_dynamic::<BorrowedContext<'_>, usize>()
        .stage(|context: &mut BorrowedContext<'_>| context.text.len());
    assert_eq!(
        evaluator.iter(BorrowedContext { text: &input }).next(),
        Some(input.len())
    );
}

#[test]
fn static_and_dynamic_plans_have_the_same_execution_contract() {
    let static_plan = static_evaluator!((
        |context: &mut Context| {
            context.value += 2;
            context.trace.push(0);
            context.value
        },
        |context: &mut Context| {
            context.value *= 3;
            context.trace.push(1);
            context.value
        },
        |context: &mut Context| {
            context.value -= 1;
            context.trace.push(2);
            context.value
        },
    ));
    let dynamic_plan = Evaluator::new_dynamic::<Context, i32>()
        .stage(|context: &mut Context| {
            context.value += 2;
            context.trace.push(0);
            context.value
        })
        .stage(|context: &mut Context| {
            context.value *= 3;
            context.trace.push(1);
            context.value
        })
        .stage(|context: &mut Context| {
            context.value -= 1;
            context.trace.push(2);
            context.value
        });

    let input = Context {
        value: 7,
        trace: Vec::new(),
    };
    let mut static_eval = static_plan.iter(input);
    let mut dynamic_eval = dynamic_plan.iter(Context {
        value: 7,
        trace: Vec::new(),
    });
    assert_eq!(
        static_eval.by_ref().collect::<Vec<_>>(),
        dynamic_eval.by_ref().collect::<Vec<_>>()
    );
    assert_eq!(static_eval.into_context(), dynamic_eval.into_context());
}

#[test]
fn dynamic_outputs_may_borrow_independent_configuration() {
    let label = String::from("borrowed output");
    let evaluator = Evaluator::new_dynamic::<(), &'_ str>().stage(|_: &mut ()| label.as_str());
    assert_eq!(evaluator.iter(()).next(), Some("borrowed output"));
}

#[test]
fn static_macro_supports_empty_and_arbitrarily_large_plans() {
    let empty = static_evaluator!();
    assert_eq!(empty.iter::<(), ()>(()).next(), None);

    let sixty_five = repeated_static_plan!(
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
        48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64
    );
    assert_eq!(sixty_five.iter(0).count(), 65);
    assert_eq!(
        sixty_five.iter(0).collect::<Vec<_>>(),
        (1..=65)
            .scan(0, |sum, increment| {
                *sum += increment;
                Some(*sum)
            })
            .collect::<Vec<_>>()
    );
    assert_eq!(
        std::mem::size_of_val(&sixty_five.iter(0)),
        std::mem::size_of_val(&repeated_static_plan!(0).iter(0))
    );

    let dynamic_empty = Evaluator::new_dynamic::<usize, usize>();
    let dynamic_many = Evaluator::new_dynamic::<usize, usize>()
        .stage(|context: &mut usize| *context + 1)
        .stage(|context: &mut usize| *context + 2)
        .stage(|context: &mut usize| *context + 3);
    assert_eq!(
        std::mem::size_of_val(&dynamic_empty.iter(0)),
        std::mem::size_of_val(&dynamic_many.iter(0))
    );
    #[cfg(target_pointer_width = "64")]
    assert_eq!(std::mem::size_of_val(&sixty_five.iter(0)), 24);
}

#[test]
fn static_macro_compiles_representative_stage_counts() {
    let one = repeated_static_plan!(0);
    let two = repeated_static_plan!(0, 1);
    let eight = repeated_static_plan!(0, 1, 2, 3, 4, 5, 6, 7);
    let sixteen = repeated_static_plan!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
    let thirty_two = repeated_static_plan!(
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        25, 26, 27, 28, 29, 30, 31
    );
    let sixty_four = repeated_static_plan!(
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
        48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63
    );
    assert_eq!(one.iter(0).count(), 1);
    assert_eq!(two.iter(0).count(), 2);
    assert_eq!(eight.iter(0).count(), 8);
    assert_eq!(sixteen.iter(0).count(), 16);
    assert_eq!(thirty_two.iter(0).count(), 32);
    assert_eq!(sixty_four.iter(0).count(), 64);
}

#[test]
fn static_macro_evaluates_stage_expressions_once_and_accepts_complex_expressions() {
    use std::cell::Cell;
    let constructions = Cell::new(0);
    let factor = 3;
    let evaluator = static_evaluator!(
        {
            constructions.set(constructions.get() + 1);
            move |context: &mut usize| {
                *context += factor;
                *context
            }
        },
        (|context: &mut usize| {
            *context *= 2;
            *context
        }),
    );
    assert_eq!(constructions.get(), 1);
    assert_eq!(evaluator.iter(2).collect::<Vec<_>>(), [5, 10]);
}

struct TrackedOutput {
    id: usize,
    drops: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Drop for TrackedOutput {
    fn drop(&mut self) {
        self.drops.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[test]
fn static_output_is_owned_independently_and_dropped_exactly_once() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let drops = Arc::new(AtomicUsize::new(0));
    let calls = Arc::new(AtomicUsize::new(0));
    let escaped = {
        let plan = static_evaluator!((
            {
                let drops = Arc::clone(&drops);
                let calls = Arc::clone(&calls);
                move |_: &mut ()| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    TrackedOutput {
                        id: 1,
                        drops: Arc::clone(&drops),
                    }
                }
            },
            {
                let drops = Arc::clone(&drops);
                let calls = Arc::clone(&calls);
                move |_: &mut ()| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    TrackedOutput {
                        id: 2,
                        drops: Arc::clone(&drops),
                    }
                }
            },
        ));
        let mut evaluation = plan.iter(());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let output = evaluation.next().unwrap();
        assert_eq!(output.id, 1);
        output
    };
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    drop(escaped);
    assert_eq!(drops.load(Ordering::SeqCst), 1);

    let plan = static_evaluator!((
        {
            let drops = Arc::clone(&drops);
            move |_: &mut ()| TrackedOutput {
                id: 3,
                drops: Arc::clone(&drops),
            }
        },
        {
            let drops = Arc::clone(&drops);
            move |_: &mut ()| TrackedOutput {
                id: 4,
                drops: Arc::clone(&drops),
            }
        },
    ));
    let second = {
        let mut evaluation = plan.iter(());
        let first = evaluation.next().unwrap();
        drop(first);
        assert_eq!(drops.load(Ordering::SeqCst), 2);
        evaluation.next().unwrap()
    };
    assert_eq!(second.id, 4);
    assert_eq!(drops.load(Ordering::SeqCst), 2);
    drop(second);
    assert_eq!(drops.load(Ordering::SeqCst), 3);
}

#[test]
fn dynamic_output_is_owned_independently_and_dropped_exactly_once() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let drops = Arc::new(AtomicUsize::new(0));
    let calls = Arc::new(AtomicUsize::new(0));
    let escaped = {
        let plan = Evaluator::new_dynamic::<(), TrackedOutput>()
            .stage({
                let drops = Arc::clone(&drops);
                let calls = Arc::clone(&calls);
                move |_: &mut ()| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    TrackedOutput {
                        id: 1,
                        drops: Arc::clone(&drops),
                    }
                }
            })
            .stage({
                let drops = Arc::clone(&drops);
                let calls = Arc::clone(&calls);
                move |_: &mut ()| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    TrackedOutput {
                        id: 2,
                        drops: Arc::clone(&drops),
                    }
                }
            });
        let mut evaluation = plan.iter(());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let output = evaluation.next().unwrap();
        assert_eq!(output.id, 1);
        output
    };
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    drop(escaped);
    assert_eq!(drops.load(Ordering::SeqCst), 1);

    let plan = Evaluator::new_dynamic::<(), TrackedOutput>()
        .stage({
            let drops = Arc::clone(&drops);
            move |_: &mut ()| TrackedOutput {
                id: 3,
                drops: Arc::clone(&drops),
            }
        })
        .stage({
            let drops = Arc::clone(&drops);
            move |_: &mut ()| TrackedOutput {
                id: 4,
                drops: Arc::clone(&drops),
            }
        });
    let second = {
        let mut evaluation = plan.iter(());
        drop(evaluation.next().unwrap());
        assert_eq!(drops.load(Ordering::SeqCst), 2);
        evaluation.next().unwrap()
    };
    assert_eq!(second.id, 4);
    assert_eq!(drops.load(Ordering::SeqCst), 2);
    drop(second);
    assert_eq!(drops.load(Ordering::SeqCst), 3);
}

#[test]
fn one_static_evaluator_can_run_independent_evaluations_concurrently() {
    use std::sync::{Arc, Barrier};

    struct Work {
        id: usize,
        scratch: Vec<usize>,
    }
    let evaluator = static_evaluator!((
        |context: &mut Work| {
            context.scratch.push(context.id + 10);
            context.scratch[1]
        },
        |context: &mut Work| {
            context.scratch.push(context.id + 20);
            context.scratch.iter().sum::<usize>()
        },
    ));
    const THREADS: usize = 4;
    let barrier = Arc::new(Barrier::new(THREADS));
    let results = std::thread::scope(|scope| {
        let handles = (0..THREADS)
            .map(|id| {
                let barrier = Arc::clone(&barrier);
                let evaluator = &evaluator;
                scope.spawn(move || {
                    let mut evaluation = evaluator.iter(Work {
                        id,
                        scratch: vec![id],
                    });
                    assert_eq!(evaluation.stage_num(), 0);
                    barrier.wait();
                    assert_eq!(evaluation.next(), Some(id + 10));
                    assert_eq!(evaluation.stage_num(), 1);
                    assert_eq!(evaluation.next(), Some(id * 3 + 30));
                    assert_eq!(evaluation.stage_num(), 2);
                    assert_eq!(evaluation.next(), None);
                    let context = evaluation.into_context();
                    (id, context.scratch)
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    for (id, scratch) in results {
        assert_eq!(scratch, [id, id + 10, id + 20]);
    }
}

#[test]
fn one_dynamic_evaluator_can_run_independent_evaluations_concurrently() {
    use std::sync::{Arc, Barrier};

    struct Work {
        id: usize,
        scratch: Vec<usize>,
    }
    let evaluator = Evaluator::new_dynamic::<Work, usize>()
        .stage(|context: &mut Work| {
            context.scratch.push(context.id + 10);
            context.scratch[1]
        })
        .stage(|context: &mut Work| {
            context.scratch.push(context.id + 20);
            context.scratch.iter().sum::<usize>()
        });
    const THREADS: usize = 4;
    let barrier = Arc::new(Barrier::new(THREADS));
    let results = std::thread::scope(|scope| {
        let handles = (0..THREADS)
            .map(|id| {
                let barrier = Arc::clone(&barrier);
                let evaluator = &evaluator;
                scope.spawn(move || {
                    let mut evaluation = evaluator.iter(Work {
                        id,
                        scratch: vec![id],
                    });
                    assert_eq!(evaluation.stage_num(), 0);
                    barrier.wait();
                    assert_eq!(evaluation.next(), Some(id + 10));
                    assert_eq!(evaluation.stage_num(), 1);
                    assert_eq!(evaluation.next(), Some(id * 3 + 30));
                    assert_eq!(evaluation.stage_num(), 2);
                    assert_eq!(evaluation.next(), None);
                    let context = evaluation.into_context();
                    (id, context.scratch)
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    for (id, scratch) in results {
        assert_eq!(scratch, [id, id + 10, id + 20]);
    }
}

#[test]
fn dynamic_iterator_operations_match_a_deterministic_reference_machine() {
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
        let mut evaluator = Evaluator::new_dynamic::<usize, (usize, usize)>();
        for (index, increment) in increments.iter().copied().enumerate() {
            evaluator = evaluator.stage(move |context: &mut usize| {
                *context += increment;
                (index, *context)
            });
        }

        for _ in 0..8 {
            let mut expected_context = (rng.next() % 100) as usize;
            let mut expected_stage = 0;
            let mut evaluation = evaluator.iter(expected_context);
            for _ in 0..40 {
                let remaining = stage_count - expected_stage;
                let operation = rng.next() % 5;
                match operation {
                    0 => {
                        let expected = if expected_stage < stage_count {
                            expected_context += increments[expected_stage];
                            let output = (expected_stage, expected_context);
                            expected_stage += 1;
                            Some(output)
                        } else {
                            None
                        };
                        assert_eq!(evaluation.next(), expected);
                        expected
                    }
                    1 => {
                        let skip = rng.next() as usize % (remaining.saturating_add(3));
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
                        assert_eq!(evaluation.nth(skip), expected);
                        expected
                    }
                    2 => {
                        let adjustment = (rng.next() % 11) as usize;
                        *evaluation.context_mut() += adjustment;
                        expected_context += adjustment;
                        None
                    }
                    3 => {
                        expected_context = (rng.next() % 100) as usize;
                        expected_stage = 0;
                        evaluation = evaluator.iter(expected_context);
                        None
                    }
                    _ => {
                        assert_eq!(evaluation.into_context(), expected_context);
                        expected_context = (rng.next() % 100) as usize;
                        expected_stage = 0;
                        evaluation = evaluator.iter(expected_context);
                        None
                    }
                };
                assert_eq!(evaluation.stage_num(), expected_stage);
                assert_eq!(evaluation.len(), stage_count - expected_stage);
                assert_eq!(
                    evaluation.size_hint(),
                    (
                        stage_count - expected_stage,
                        Some(stage_count - expected_stage)
                    )
                );
                assert_eq!(*evaluation.context(), expected_context);
                if expected_stage == stage_count {
                    assert_eq!(evaluation.next(), None);
                    assert_eq!(evaluation.next(), None);
                    assert_eq!(evaluation.stage_num(), stage_count);
                    break;
                }
            }
        }
    }
}

mod macro_name_hygiene {
    use score_set::static_evaluator;

    #[allow(dead_code)]
    trait Fn {}
    #[allow(dead_code, non_camel_case_types)]
    type usize = ();
    #[allow(unused_macros)]
    macro_rules! unreachable {
        ($($tokens:tt)*) => {
            panic!("caller macro shadowed generated code")
        };
    }

    #[test]
    fn generated_code_uses_absolute_core_paths() {
        let evaluator = static_evaluator!((|context: &mut i32| *context + 1,));
        assert_eq!(evaluator.iter(41).next(), Some(42));
    }
}
