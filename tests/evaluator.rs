use core::cell::Cell;
use score_set::{EvaluatorCursor, static_evaluator};

struct BorrowedContext<'a> {
    text: &'a str,
}

macro_rules! repeated_static_plan {
    ($($stage:literal),* $(,)?) => {
        static_evaluator!($({
            let increment = $stage + 1;
            move |context: &usize| *context + increment
        }),*)
    };
}

#[test]
fn static_cursor_is_lazy_ordered_and_has_exact_remaining_length() {
    use std::cell::RefCell;

    struct Context {
        value: Cell<i32>,
        trace: RefCell<Vec<usize>>,
    }
    let evaluator = static_evaluator!((
        |ctx: &Context| {
            ctx.trace.borrow_mut().push(0);
            ctx.value.set(ctx.value.get() + 2);
            format!("first:{}", ctx.value.get())
        },
        |ctx: &Context| {
            ctx.trace.borrow_mut().push(1);
            ctx.value.set(ctx.value.get() * 3);
            format!("second:{}", ctx.value.get())
        },
        |ctx: &Context| {
            ctx.trace.borrow_mut().push(2);
            ctx.value.set(ctx.value.get() - 1);
            format!("third:{}", ctx.value.get())
        },
    ));

    let context = Context {
        value: Cell::new(1),
        trace: RefCell::new(Vec::new()),
    };
    let mut cursor = evaluator.cursor(context);
    assert_eq!(cursor.stage_num(), 0);
    assert!(cursor.context().trace.borrow().is_empty());
    assert_eq!(cursor.size_hint(), (3, Some(3)));
    assert_eq!(cursor.next().as_deref(), Some("first:3"));
    assert_eq!(cursor.stage_num(), 1);
    assert_eq!(*cursor.context().trace.borrow(), [0]);
    assert_eq!(cursor.next().as_deref(), Some("second:9"));
    assert_eq!(cursor.next().as_deref(), Some("third:8"));
    assert_eq!(cursor.next(), None);
    assert_eq!(cursor.next(), None);
    assert_eq!(cursor.stage_num(), 3);
    assert_eq!(*cursor.context().trace.borrow(), [0, 1, 2]);
    assert_eq!(cursor.context().value.get(), 8);

    let other = Context {
        value: Cell::new(5),
        trace: RefCell::new(Vec::new()),
    };
    assert_eq!(
        evaluator.cursor(other).collect::<Vec<_>>(),
        ["first:7", "second:21", "third:20"]
    );
}

#[test]
fn panic_advances_cursor_before_calling_the_stage() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let evaluator = static_evaluator!((|_: &()| -> usize { panic!("stage panic") }, |_: &()| 42,));
    let mut cursor = evaluator.cursor(());
    assert!(catch_unwind(AssertUnwindSafe(|| cursor.next())).is_err());
    assert_eq!(cursor.stage_num(), 1);
    assert_eq!(cursor.len(), 1);
    assert_eq!(cursor.next(), Some(42));
    assert_eq!(cursor.next(), None);
}

#[test]
fn static_stages_can_capture_non_send_configuration() {
    use std::{cell::Cell, rc::Rc};

    let count = Rc::new(Cell::new(0));
    let evaluator = static_evaluator!(move |context: &usize| {
        count.set(count.get() + 1);
        *context + count.get()
    });
    assert_eq!(evaluator.cursor(10).next(), Some(11));
    assert_eq!(evaluator.cursor(20).next(), Some(22));
}

#[test]
fn static_plan_reuses_disjoint_borrowed_context_lifetimes() {
    let config = String::from("shared config");
    let evaluator =
        static_evaluator!(|context: &BorrowedContext<'_>| context.text.len() + config.len());

    {
        let input = String::from("first input");
        assert_eq!(
            evaluator.cursor(BorrowedContext { text: &input }).next(),
            Some(24)
        );
    }
    {
        let input = String::from("a different, short-lived input");
        assert_eq!(
            evaluator.cursor(BorrowedContext { text: &input }).next(),
            Some(43)
        );
    }
}

#[test]
fn option_and_result_outputs_are_ordinary_values() {
    let evaluator = static_evaluator!((
        |_: &()| None::<Result<(), &'static str>>,
        |_: &()| Some(Err("stage error")),
    ));
    let mut cursor = evaluator.cursor(());
    assert_eq!(cursor.next(), Some(None));
    assert_eq!(cursor.next(), Some(Some(Err("stage error"))));
    assert_eq!(cursor.next(), None);
}

#[test]
fn static_macro_supports_empty_and_more_than_sixty_four_stages() {
    let empty = static_evaluator!();
    assert_eq!(empty.cursor::<(), ()>(()).next(), None);

    let sixty_five = repeated_static_plan!(
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
        48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64
    );
    assert_eq!(sixty_five.cursor(0).count(), 65);
    assert_eq!(
        sixty_five.cursor(0).collect::<Vec<_>>(),
        (1..=65).collect::<Vec<_>>()
    );
    assert_eq!(
        core::mem::size_of_val(&sixty_five.cursor(0)),
        core::mem::size_of_val(&repeated_static_plan!(0).cursor(0))
    );

    #[cfg(target_pointer_width = "64")]
    assert_eq!(core::mem::size_of_val(&sixty_five.cursor(0)), 24);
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
    assert_eq!(one.cursor(0).count(), 1);
    assert_eq!(two.cursor(0).count(), 2);
    assert_eq!(eight.cursor(0).count(), 8);
    assert_eq!(sixteen.cursor(0).count(), 16);
    assert_eq!(thirty_two.cursor(0).count(), 32);
    assert_eq!(sixty_four.cursor(0).count(), 64);
}

#[test]
fn static_macro_evaluates_stage_expressions_once() {
    use std::cell::Cell;

    let constructions = Cell::new(0);
    let factor = 3;
    let evaluator = static_evaluator!(
        {
            constructions.set(constructions.get() + 1);
            move |context: &usize| *context + factor
        },
        (|context: &usize| *context * 2),
    );
    assert_eq!(constructions.get(), 1);
    assert_eq!(evaluator.cursor(2).collect::<Vec<_>>(), [5, 4]);
}

#[test]
fn static_output_ownership_and_drop_are_independent_of_the_cursor() {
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
                move |_: &()| {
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
                move |_: &()| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    TrackedOutput {
                        id: 2,
                        drops: Arc::clone(&drops),
                    }
                }
            },
        ));
        let mut cursor = plan.cursor(());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let output = cursor.next().unwrap();
        assert_eq!(output.id, 1);
        output
    };
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    drop(escaped);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

#[test]
fn one_static_evaluator_can_run_independent_cursors_concurrently() {
    use std::cell::RefCell;
    use std::sync::{Arc, Barrier};

    struct Work {
        id: usize,
        scratch: RefCell<Vec<usize>>,
    }
    let evaluator = static_evaluator!((
        |context: &Work| {
            context.scratch.borrow_mut().push(context.id + 10);
            context.scratch.borrow()[1]
        },
        |context: &Work| {
            context.scratch.borrow_mut().push(context.id + 20);
            context.scratch.borrow().iter().sum::<usize>()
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
                    let context = Work {
                        id,
                        scratch: RefCell::new(vec![id]),
                    };
                    let mut cursor = evaluator.cursor(context);
                    assert_eq!(cursor.stage_num(), 0);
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

mod macro_name_hygiene {
    use score_set::static_evaluator;

    #[allow(dead_code)]
    trait Fn {}
    #[allow(dead_code, non_camel_case_types)]
    type usize = ();
    #[allow(unused_macros)]
    macro_rules! unreachable {
        ($($tokens:tt)*) => {
            panic!("shadowed")
        };
    }

    #[test]
    fn generated_code_uses_absolute_core_paths() {
        let evaluator = static_evaluator!((|context: &i32| *context + 1,));
        assert_eq!(evaluator.cursor(41).next(), Some(42));
    }
}

// Keep the public cursor type usable from downstream code.
#[test]
fn cursor_type_can_be_named() {
    fn accepts_cursor<S, C, O>(_: &EvaluatorCursor<'_, S, C, O>) {}
    let evaluator = static_evaluator!((|n: &usize| *n,));
    accepts_cursor(&evaluator.cursor(1));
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
