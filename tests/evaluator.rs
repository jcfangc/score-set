use core::iter::FusedIterator;
use score_set::{ContextFamily, EvaluatorBuilder, static_evaluator};

#[derive(Debug, PartialEq)]
struct Context {
    value: i32,
    trace: Vec<i32>,
}

struct BorrowedContext<'a> {
    text: &'a str,
}

impl ContextFamily for BorrowedContext<'static> {
    type Context<'a> = BorrowedContext<'a>;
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

    let evaluator = EvaluatorBuilder::new_dynamic::<(), usize>()
        .stage(|_: &mut ()| -> usize { panic!("dynamic stage panic") })
        .stage(|_: &mut ()| 42)
        .build();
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

    let dynamic_empty = EvaluatorBuilder::new_dynamic::<(), ()>().build();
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
    let evaluator = EvaluatorBuilder::new_dynamic::<i32, i32>()
        .stage(|ctx: &mut i32| {
            *ctx += factor;
            *ctx
        })
        .stage(|ctx: &mut i32| {
            *ctx *= 2;
            *ctx
        })
        .build();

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

    let shared = EvaluatorBuilder::new_dynamic::<usize, usize>()
        .stage(|ctx: &mut usize| {
            *ctx += 1;
            *ctx
        })
        .build();
    assert_send_sync(&shared);
}

#[test]
fn shared_evaluation_can_move_threads_when_its_context_can() {
    let evaluator = EvaluatorBuilder::new_dynamic::<usize, usize>()
        .stage(|context: &mut usize| {
            *context += 1;
            *context
        })
        .build();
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
    let evaluator = EvaluatorBuilder::new_dynamic::<String, usize>()
        .stage(|ctx: &mut String| ctx.len())
        .build();
    let text = String::from("short-lived input");
    let expected = text.len();
    assert_eq!(evaluator.iter(text).next(), Some(expected));
}

#[test]
fn dynamic_stages_do_not_impose_send_sync_on_context_or_output() {
    use std::rc::Rc;

    let evaluator = EvaluatorBuilder::new_dynamic::<Rc<usize>, Rc<usize>>()
        .stage(|context: &mut Rc<usize>| Rc::new(**context + 1))
        .build();
    let input = Rc::new(8);
    let output = evaluator.iter(input.clone()).next().unwrap();
    assert_eq!(*output, 9);
    assert_eq!(*input, 8);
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
fn dynamic_context_family_reuses_one_evaluator_across_borrow_lifetimes() {
    let evaluator = EvaluatorBuilder::new_dynamic_family::<BorrowedContext<'static>, usize>()
        .stage(|context: &mut BorrowedContext<'_>| context.text.len())
        .build();

    {
        let first = String::from("first scope");
        assert_eq!(
            evaluator.iter(BorrowedContext { text: &first }).last(),
            Some(first.len())
        );
    }
    {
        let second = String::from("a disjoint second scope");
        assert_eq!(
            evaluator.iter(BorrowedContext { text: &second }).last(),
            Some(second.len())
        );
    }
}

#[test]
fn shared_dynamic_context_family_is_thread_safe_and_reuses_borrow_lifetimes() {
    fn assert_send_sync<T: Send + Sync>(_: &T) {}

    let evaluator = EvaluatorBuilder::new_dynamic_family::<BorrowedContext<'static>, usize>()
        .stage(|context: &mut BorrowedContext<'_>| context.text.len())
        .build();
    assert_send_sync(&evaluator);

    let input = String::from("short shared-family input");
    assert_eq!(
        evaluator.iter(BorrowedContext { text: &input }).next(),
        Some(input.len())
    );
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
    let mut builder = EvaluatorBuilder::new_dynamic::<usize, usize>();
    for _ in 0..64 {
        builder = builder.stage(|context: &mut usize| {
            *context += 1;
            *context
        });
    }
    let evaluator = builder.build();

    for count in [0, 1, 2, 8, 17, 64] {
        let mut evaluation = evaluator.iter(0);
        let outputs = evaluation.by_ref().take(count).collect::<Vec<_>>();
        assert_eq!(outputs.len(), count);
        assert_eq!(evaluation.context(), &count);
        assert_eq!(evaluation.stage_num(), count);
    }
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
    let dynamic_plan = EvaluatorBuilder::new_dynamic::<Context, i32>()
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
        })
        .build();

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
    let evaluator = EvaluatorBuilder::new_dynamic::<(), &'_ str>()
        .stage(|_: &mut ()| label.as_str())
        .build();
    assert_eq!(evaluator.iter(()).next(), Some("borrowed output"));
}

#[test]
fn static_macro_supports_empty_and_arbitrarily_large_plans() {
    let empty = static_evaluator!();
    assert_eq!(empty.iter::<(), ()>(()).next(), None);

    let evaluator = static_evaluator!(
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        },
        |context: &mut usize| {
            *context += 1;
            *context
        }
    );
    assert_eq!(evaluator.iter(0).count(), 65);
    assert_eq!(std::mem::size_of_val(&evaluator.iter(0)), 24);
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
