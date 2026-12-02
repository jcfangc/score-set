# Design Rationale

`score-set` keeps progressive execution separate from the meaning of stage
outputs.

## Progressive evaluation

An evaluator stores an ordered plan of `Fn(&mut Context) -> Output` stages.
`Evaluator::iter(context)` creates an `Evaluation` that borrows shared stage
storage, owns its Context, and stores one stage index. The iterator is lazy,
fused, exact-sized, and constant-sized independently of the stage count.

`static_evaluator!` generates a local generic storage type and an indexed
integer `match`. This avoids a fixed tuple implementation table while keeping
heterogeneous closure types, static dispatch, and deferred Context/Output
constraints. Stage expressions are bound once. The hidden `StageStorage`
contract, `from_static` constructor, and proc-macro re-export live under
`__macro_support` because generated code runs in downstream crates. This module
is public for macro expansion, but is not a stable user API or extension point;
`static_evaluator!` is the supported static entry.

Dynamic plans store `Vec<Box<dyn Fn(&mut C) -> O + Send + Sync>>`. The vector
and boxed closures are constructed as stages are added directly to `Evaluator`.
There is no separate builder or build transition. Rust borrowing prevents
adding stages while an `Evaluation` borrows the plan; after that evaluation is
dropped, the caller can consume the evaluator to append more stages. Evaluation
setup and stage advancement allocate nothing.

Ordinary dynamic evaluators take concrete Context and Output types. Dynamic
stages require `Send + Sync`, but Context and Output do not receive those bounds.
Dynamic plans retain one concrete Context type and borrow lifetime. Callers that
need a plan reused across distinct input lifetimes can choose owned data or a
static plan; the dynamic API no longer carries a type-family protocol. Static
plans defer `StageStorage<C, O>` bounds until `iter()` and remain reusable with
non-overlapping borrowed Context values.

## Checked numeric invariants

`V01` is a transparent `f64` wrapper. Its constructors validate that the value
is finite and in `[0, 1]`, without modifying it.

`Vs01` accepts any iterator whose items convert to `f64`, then converts,
validates, sums left-to-right with ordinary `f64` addition, and materializes
the validated values in `Vec<f64>`. The sum must be within the caller-provided
finite nonnegative absolute tolerance of one. A zero tolerance means the
computed floating-point sum itself must equal one; no exact real-number sum is
promised. One-pass materialization keeps validation and conversion in a single
traversal, though it does not promise reuse of an input Vec allocation.

The numerical wrappers keep their fields private and expose only immutable
access, so their guarantees remain valid through the object's lifetime.

## Measurements

Release measurements were taken on the same machine with the same evaluator
benchmark harness before and after removing Builder and ContextFamily. Medians
(ns/evaluation) were:

| Static stages | Before | Direct `Evaluator` construction | Evaluation size |
| ---: | ---: | ---: | ---: |
| 16 | 26.80 | 28.18 | 24 B |
| 32 | 54.96 | 55.71 | 24 B |
| 64 | 97.90 | 97.57 | 24 B |

The differences are within measurement noise between local runs. The current
64-stage runtime-stop measurement was 34.20 ns, while the dynamic 64-stage full
path was 196.28 ns (before: 33.43 ns and 192.53 ns). The 4.0 two-stage
benchmark against the real 3.1.0 tag measured 3.24 ns static and 6.99 ns
dynamic for full consumption, versus 4.45 ns for 3.1.0 `PartialEvalF64`. A
runtime one-stage stop measured 3.01 ns for static and 5.58 ns dynamic, versus
3.02 ns for 3.1.0. These local medians are not performance guarantees.

The benchmark executable built from `ecc60d5` and the macro version were both
604,048 and 604,096 bytes respectively (a 48-byte difference). This is the full
benchmark harness binary and does not isolate library code size. A clean,
controlled compile-time comparison was not collected. Main-crate Rust source
decreased from 817 to 420 lines; including the new 80-line macro crate, the
total is 500 lines. The 8-element Vs01 validation benchmark before and after
reserving the iterator's `size_hint().0` lower bound measured:

| Input path | Before | After |
| --- | ---: | ---: |
| Fused array | 113.46 ns | 36.19 ns |
| Owned Vec | 123.60 ns | 56.97 ns |
| Collect then validate comparison | 38.52 ns | 42.22 ns |

The collect-then-validate row uses an array and ordinary Vec collection; it is
not Vs01's conversion path for arbitrary `Into<f64>` items. The timing includes
normal local benchmark variation. The initial reservation uses the iterator's
lower size hint capped at 64 elements; this caps only the first allocation, not
the collection length. Allocation tests verify that arrays, owned Vecs, and a
lazy exact-size map iterator each require one allocation for the materialized
result; the previous Vec implementation could grow repeatedly.
An owned Vec input still materializes into a new Vec because arbitrary iterator
items are converted to `f64`; allocation reuse is not promised. SmallVec was
not added because the capacity hint removes the measured growth overhead
without another storage dependency.

## Boundaries

Evaluator execution does not depend on `V01`, `Vs01`, scoring primitives,
business rules, search algorithms, pruning, or concurrency schedulers. The
numeric wrappers do not depend on evaluator storage. Callers may compose them
inside their own stage functions when that relationship is useful.
