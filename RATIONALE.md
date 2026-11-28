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

Static storage keeps concrete closures in a tuple and dispatches through a
generated integer `match`. Dynamic storage erases heterogeneous closure types
during construction. Both share the same `Evaluation` iterator and index
protocol. Dynamic stage storage owns one erased closure allocation per stage;
evaluation setup and advancement allocate nothing. Static tuple implementations
currently support at most 64 stages.

In the recorded release run, tuple+match 16/32/64-stage full consumption took
26.79/56.10/102.57 ns per evaluation, and each `Evaluation` was 24 bytes.
Initialization and one-step timings stayed around 3.0 and 3.2 ns. The
function-pointer-table prototype measured 47.35/87.75/182.20 ns, and a balanced
type-level tree of function-pointer leaves measured 70.92/148.03/313.86 ns.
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
state machine. The recorded run measured 3.59 ns direct, 7.47 ns handwritten
progressive, 4.66 ns for 3.1 `PartialEvalF64`, and 3.24/6.92 ns for 4.0
static/dynamic full execution. First-stage-only consumption measured 3.68 ns
for 3.1 partial and 3.04/3.65 ns for 4.0 static/dynamic. Runtime stop after a
selected stage measured 3.01 ns for 3.1 and 4.0 static, and 5.54 ns for 4.0
dynamic. Results are medians from a local run and will vary by machine and load.

## Checked numeric invariants

`V01<T>` represents a single finite `f32` or `f64` value in `[0, 1]`.
`Vs01<S, P>` represents nonempty read-only storage whose elements satisfy the
same range and whose sum satisfies one explicit policy:

* `Exact` accumulates the exact binary rational values in a fixed-width integer
  accumulator.
* `Rounded` performs a left-to-right sum in native precision.
* `Approx` compares the exact sum with one using an explicit absolute tolerance.

Construction validates without changing values. Private fields and read-only
access preserve these invariants for the lifetime of each wrapper.

Static plans defer their `StageStorage<C, O>` constraints until `iter()` and can
therefore be reused across distinct borrow lifetimes. Dynamic plans use a
`ContextFamily` GAT so their erased stages are higher-ranked over the context
input lifetime. `Owned<C>` is the family for ordinary concrete context types.
Dynamic storage remains safe `Box<dyn for<'input> Fn(&mut Context<'input>) -> O>`
storage, with the selected `Local` or `Shared` auto-trait bounds.

## Boundaries

Evaluator execution does not depend on `V01`, `Vs01`, scoring primitives,
business rules, search algorithms, pruning, or concurrency schedulers. The
numeric wrappers do not depend on evaluator storage. Callers may compose them
inside their own stage functions when that relationship is useful.
