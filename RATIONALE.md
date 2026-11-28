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

The static cursor currently walks a nested type-level sequence. Its cursor size
and initialization work are linear in the stage count, while full-consumption
scheduling work is quadratic in the worst case. Release measurements on the
included benchmark showed 16/32/64-stage full runs at about 134/374/1351 ns
per evaluation on the recorded environment. Dynamic storage is linear in the
number of stages and measured about 275 ns for a 64-stage full run. Avoiding
this static-path tradeoff while retaining arbitrary heterogeneous closures,
zero allocation, and no indirect dispatch needs a different representation;
the current implementation does not claim linear static scheduling.

`scripts/bench-v3.1.sh` extracts the actual `v3.1.0` tag into a temporary
directory and benchmarks its `PartialEvalF64` implementation with the same
two-part computation. On the recorded environment, the medians were 2.32 ns
for 3.1 `PartialEvalF64`, 3.86 ns for a 4.0 static two-stage evaluator, and
13.01 ns for a 4.0 dynamic two-stage evaluator. These numbers are local
measurements, not performance guarantees.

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

Evaluator context types are fixed in the resulting plan. Consequently, a plan
cannot currently be reused across distinct non-overlapping lifetimes when the
context type itself contains a borrow. Dynamic storage uses safe `Box<dyn Fn>`
trait objects; separating stage capture lifetimes from context and output types
without imposing extra lifetime bounds is not available with this direct
trait-object signature. The static builder has the same fixed-context limitation
because `Evaluator` records its context type at build time.

## Boundaries

Evaluator execution does not depend on `V01`, `Vs01`, scoring primitives,
business rules, search algorithms, pruning, or concurrency schedulers. The
numeric wrappers do not depend on evaluator storage. Callers may compose them
inside their own stage functions when that relationship is useful.
