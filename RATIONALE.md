# Design Rationale

`score-set` separates the execution of calculations from the meaning assigned
to their outputs.

## Progressive evaluation

An evaluator is an ordered plan of functions with a shared context and output
type:

```text
Stage: Fn(&mut Context) -> Output
Evaluator: [Stage₀, Stage₁, ..., Stageₙ₋₁]
```

`Evaluator` stores the plan. `Evaluator::iter(context)` creates an
`Evaluation` that borrows the shared plan, owns the context, and stores one
stage index. Its framework state is constant-sized, independent of stage count.
Each call to `next` executes one stage. The iterator is lazy, fused, and
exact-sized.

The evaluator does not aggregate outputs, treat `None` or `Err` as control
signals, or infer any mathematical properties. A consumer can pause between
stages, inspect or modify context, and use the standard Iterator methods to
reduce outputs. Dropping an evaluation leaves remaining stages unexecuted.

Static evaluators are constructed directly from heterogeneous closure tuples
with `Evaluator::new_static((stage_a, stage_b))`. Dynamic evaluators use four
runtime builder constructors: local or shared stages, each for either one
concrete Context type or an explicitly implemented `ContextFamily`. Ordinary
Contexts need no family adapter. Static storage keeps concrete closures in a
tuple and dispatches through a generated integer `match`. Dynamic storage erases
heterogeneous closure types during construction. Both share the same
`Evaluation` iterator and index protocol. Dynamic stage storage owns one erased
closure allocation per stage; evaluation setup and advancement allocate
nothing. Static tuple implementations currently support at most 64 stages.

In the recorded release run, tuple+match 16/32/64-stage full consumption took
26.83/54.95/104.57 ns per evaluation, and each `Evaluation` was 24 bytes.
Initialization and one-step timings stayed around 3.2 and 3.4 ns. The
function-pointer-table prototype measured 47.55/92.20/183.18 ns, and a balanced
type-level tree of function-pointer leaves measured 72.66/164.15/360.88 ns.
The table and tree prototypes each used a 24-byte evaluation but add an indirect
call; the balanced tree also adds logarithmic routing. These are prototype
measurements, not guarantees; tuple+match is the current production choice
based on these results. The release assembly contains compiler-generated
`.LJTI` jump tables for the static integer match and indirect calls in the
function-pointer and dynamic prototypes. The benchmark harness includes all
three prototypes, so its executable size is not representative of the library
alone.

`scripts/bench-v3.1.sh` extracts the actual `v3.1.0` tag and builds it beside
the current crate in one temporary Cargo harness. Both versions use f64,
compute the same two-stage result, use the same black-box placement, and share
warmup and sampling. It also measures direct calls and a handwritten progressive
state machine. The current run measured 2.27 ns direct, 4.78 ns handwritten
progressive, 4.63 ns for 3.1 `PartialEvalF64`, and 3.45/7.35 ns for 4.0
static/dynamic full execution. First-stage-only consumption measured 3.66 ns
for 3.1 partial and 3.06/3.89 ns for 4.0 static/dynamic. Runtime stop after a
selected stage measured 3.11 ns for 3.1 and 3.41/5.59 ns for 4.0
static/dynamic. Results are medians from a local run and will vary by machine
and load.

## Checked numeric invariants

`V01<T>` represents a single finite `f32` or `f64` value in `[0, 1]`.
`Vs01<T, P>` accepts any finite `IntoIterator<Item = T>`, materializes its
values in a private `Vec<T>`, then validates a nonempty collection whose
elements satisfy the same range and whose sum satisfies one explicit policy:

* `Exact` accumulates the exact binary rational values in a fixed-width integer
  accumulator.
* `Rounded` performs a left-to-right sum in native precision.
* `Approx` compares the exact sum with one using an explicit absolute tolerance.

Construction validates without changing values. Private fields and read-only
access preserve these invariants for the lifetime of each wrapper.

Because `Vs01` now accepts general finite iterators, construction must
materialize values before validation. On the included 8-element array
benchmark, the current run measured 93.64 ns for Exact, 45.12 ns for Rounded,
and 136.42 ns for Approx. The prior storage-generic implementation measured
76.91/27.82/108.76 ns on the same harness. The difference is the Vec
materialization and allocation required for array inputs; collecting an owned
Vec iterator can reuse its allocation. The public type no longer exposes the
storage representation, leaving room for a future inlined Vec substitute if
measurements justify one.

Static plans defer their `StageStorage<C, O>` constraints until `iter()` and can
therefore be reused across distinct borrow lifetimes. Ordinary dynamic plans
accept a concrete Context type directly and erase stages as either
`dyn Fn(&mut C) -> O` or `dyn Fn(&mut C) -> O + Send + Sync`. When cross-lifetime
Context reuse is needed, users implement `ContextFamily` on a representative
such as `Context<'static>` and select a family constructor. The representative
is compile-time type information; actual Context values can contain short-lived
borrows. No `Owned`, `Local`, `Shared`, or `DynamicMode` marker participates in
the API.

## Boundaries

Evaluator execution does not depend on `V01`, `Vs01`, scoring primitives,
business rules, search algorithms, pruning, or concurrency schedulers. The
numeric wrappers do not depend on evaluator storage. Callers may compose them
inside their own stage functions when that relationship is useful.
