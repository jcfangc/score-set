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
requests an item, passes every stage the same Context through a shared
reference, advances its index before invoking user code, and transfers each
output directly to the caller. A shared reference does not prevent interior
mutability, so this API does not imply referential transparency or purity.
Outputs are not accumulated, retained, or interpreted by the crate.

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

A local release harness built the official `v4.0.0` tag and the 5.0 working
tree with the same heterogeneous stage expressions, input values, returned
values, `black_box` placement, and sample loops. Both versions used read-only
stage bodies (`&mut C` in v4 without mutation, `&C` in v5), so each stage sees
the same original input. Full-consumption checksums matched. The harness also
measured runtime early stopping after three outputs and dynamic dispatch.
Each case used 2,000,000 evaluations per sample and the median of 9 samples.
The process was pinned to CPU 0. Environment: x86_64 Linux 6.12.118, Intel Xeon
E5-2686 v4 @ 2.30 GHz, rustc 1.100.0 / LLVM 23.1.5, release profile.

| Stages | Static 4.0.0 | Static 5.0.0 | Dynamic 4.0.0 | Dynamic 5.0.0 | Cursor size (both) |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 8 | 11.38 ns | 12.26 ns | 29.07 ns | 23.97 ns | 24 B |
| 16 | 24.77 ns | 24.79 ns | 52.85 ns | 46.08 ns | 24 B |
| 32 | 38.93 ns | 39.11 ns | 102.85 ns | 92.63 ns | 24 B |
| 64 | 79.76 ns | 79.43 ns | 206.37 ns | 191.86 ns | 24 B |

At 64 stages, early stopping after three outputs measured 3.07 / 3.04 ns for
static v4/v5 and 13.21 / 10.83 ns for dynamic v4/v5. The 8-stage static case
was 0.88 ns slower in v5; other static full-consumption results were
effectively tied. Dynamic results favored v5 in this run, but should be treated
as a local observation rather than a general performance claim. Cursor size
does not grow with stage count. Reproduce with
`CARGO_NET_OFFLINE=true taskset -c 0 scripts/bench-v4.0-v5.sh`.

A separate score-composition harness compared the official 3.1.0 `metric64`
path (measurement, map to witnessed `f64`, weight) with the 5.0
`Metric`/`Weighted` path on the same `u64` input and formula. Both returned the
same checksum. A pinned release run measured 5.20 ns/op for 3.1.0 and 3.37
ns/op for 5.0. Reproduce with
`CARGO_NET_OFFLINE=true taskset -c 0 scripts/bench-v3.1.sh`. These are
microbenchmark results from this environment, not cross-machine guarantees.

Weighted uses a crate-private `V01::product` operation. The unit interval is
closed under multiplication, so reconstructing `V01` through its validating
constructor is redundant. A local microbenchmark did not show a repeatable
timing improvement over checked reconstruction (roughly 1.0–1.1 ns in both
forms); the helper remains because it directly expresses the invariant-safe
operation without expanding the public API, not because a speedup was
established.
