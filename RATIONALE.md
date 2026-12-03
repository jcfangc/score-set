# Design rationale

## Score composition

`Measure<C>` captures an objective observation and may return any output type.
`Intent` expresses an application's preference over that output and returns a
validated `V01`. `Metric<M, I>` composes those two steps, with the associated
input/output equality checked by Rust's type system. `Score<C>` is the common
interface for a context-dependent checked score. `Weighted<S>` scales any score
by another `V01`; it does not aggregate scores or claim that a collection of
weighted values sums to one.

The crate intentionally ships no concrete measurements or preference curves.
Those are domain decisions. It also does not add blanket closure adapters or a
`.weighted()` method: callers can implement the small traits directly and use
`Metric::new` / `Weighted::new`, while adapters would add public concepts without
adding composition capability. In particular, a blanket `Intent` impl for
closures is awkward because its associated `Input` cannot be inferred from an
unconstrained impl parameter.

## Progressive execution

`Evaluator<S>` owns a reusable, ordered stage plan. Each stage has the form
`Fn(&C) -> O`; `EvaluatorCursor` borrows the plan, owns one Context, and stores
only the next stage index. The cursor implements `Iterator`,
`ExactSizeIterator`, and `FusedIterator`. It runs a stage only when the caller
requests an item, passes every stage the same immutable Context, advances its
index before invoking user code, and transfers each output directly to the
caller. Outputs are not accumulated, retained, or interpreted by the crate.

`static_evaluator!` generates heterogeneous static storage and indexed dispatch
at the call site. It preserves concrete closure types, static dispatch, and
zero framework allocation. Dynamic plans store boxed `Fn + Send + Sync`
stages in a `Vec`; allocation happens while stages are added, not while a
cursor is created or advanced. Context and Output have no unconditional thread
or ownership bounds. If users need scratch state, they can put it in Context
and opt into interior mutability. The crate does not manage workspaces,
concurrency, or scheduling.

The hidden `StageStorage` and `from_static` hooks are public only because
procedural macro expansion occurs in a downstream crate. They are implementation
support rather than stable user-facing APIs.

## Numeric invariants

`V01` stores a finite `f64` in `[0, 1]`. `Vs01` materializes a nonempty sequence
of finite `f64` values in `[0, 1]` whose left-to-right `f64` sum is within an
explicit absolute tolerance of one. Construction validates without normalizing
or mutating values. These invariant wrappers are independent of evaluator and
score composition internals.

## Version 5 changes

Version 5 restores the useful measurement/intent composition model from 3.1
with typed `V01` outputs, while retaining version 4's progressive execution
plan. Stages now receive `&C`, and `Evaluation` / `iter` are named
`EvaluatorCursor` / `cursor`. This removes implicit mutable state threading;
callers that need it can choose `Cell`, `RefCell`, or another application-level
mechanism. No legacy partial/residual interface, concrete preference curve,
automatic aggregation, or pruning policy is restored.

## Performance comparison

A local release harness built both the 4.0.0 branch (`30cbfa8`) and the 5.0
working tree with identical heterogeneous stages, input values, output values,
`black_box` placement, and sample loops. Each case used 2,000,000 evaluations
per sample and the median of 9 samples. The final run was pinned to one CPU core:

| Stages | 4.0.0 | 5.0.0 | Cursor size (both) |
| ---: | ---: | ---: | ---: |
| 8 | 11.04 ns | 12.70 ns | 24 B |
| 16 | 24.63 ns | 24.36 ns | 24 B |
| 32 | 50.00 ns | 49.73 ns | 24 B |
| 64 | 102.01 ns | 100.31 ns | 24 B |

The 8-stage result was about 1.7 ns slower in 5.0, while the larger cases were
within the run's small variation. Repeated unpinned runs had more variance,
including an occasional 64-stage result about 10% slower; pinning the process
removed that signal. The evaluator cursor remained 24 B for every stage count.
This is a local measurement, not a claim of universal speedup or exact parity.
The comparison can be reproduced with `scripts/bench-v4.0-v5.sh`.

A separate score-composition harness compared the 3.1 `metric64` path
(measurement, map to witnessed `f64`, weight) with the 5.0
`Metric`/`Weighted` path on the same `u64` input and formula. Both returned the
same checksum; medians were 5.83 ns/op for 3.1 and 3.67 ns/op for 5.0. This is
consistent with a rerun at 5.87 ns/op for 3.1 and 3.64 ns/op for 5.0. The
comparison can be reproduced with `scripts/bench-v3.1.sh`; it is illustrative,
not a cross-machine guarantee.
