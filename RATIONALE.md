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

`Evaluator` stores the plan. `Evaluator::iter(context)` creates a new
`Evaluation` that owns the context and its own cursor. Each call to `next`
executes at most one stage. The iterator is lazy, fused, and exact-sized.

The evaluator does not aggregate outputs, treat `None` or `Err` as control
signals, or infer any mathematical properties. A consumer can pause between
stages, inspect or modify context, and use the standard Iterator methods to
reduce outputs. Dropping an evaluation leaves remaining stages unexecuted.

Static storage keeps concrete closure types in a type-level sequence. Dynamic
storage erases heterogeneous closure types during construction. Both use the
same iterator contract. Dynamic stage storage owns one erased closure allocation
per stage; evaluation setup and advancement allocate nothing.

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

## Boundaries

Evaluator execution does not depend on `V01`, `Vs01`, scoring primitives,
business rules, search algorithms, pruning, or concurrency schedulers. The
numeric wrappers do not depend on evaluator storage. Callers may compose them
inside their own stage functions when that relationship is useful.
