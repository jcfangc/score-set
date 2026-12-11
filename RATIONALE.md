# Design rationale

## Source layout

The main types live in `src/type_<name>.rs`. `EvaluatorCursor` is defined
under `src/type_evaluator/` because it borrows an evaluator's stage storage
and is created by that evaluator. The numeric errors stay with the types
whose constructors return them. `src/traits.rs` defines the public trait
module, and `src/lib.rs` exposes the concrete types at the crate root.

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
zero framework allocation. Dynamic plans accept a caller-prepared `Vec` of
boxed `Fn + Send + Sync` stages. The caller chooses how to allocate, capture,
and order stages; creating or advancing a cursor adds no framework allocation.
Context and Output have no unconditional thread or ownership bounds. If users
need scratch state, they can put it in Context and opt into interior
mutability. The crate does not manage workspaces, concurrency, or scheduling.

The public traits are defined together in `traits.rs` and exported through
`score_set::traits`. `StageStorage` is a documented part of that API because
the static evaluator macro implements it in the downstream crate. The hidden
`Evaluator::from_static` constructor remains only as support for that macro.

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

Weighted uses a crate-private `V01::product` operation. The unit interval is
closed under multiplication, so reconstructing `V01` through its validating
constructor is redundant. The helper expresses this invariant-preserving
operation without expanding the public API.
