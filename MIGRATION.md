# Migrating from 3.x to 4.0

Version 4 is a full API break. The crate no longer defines a score or partial
score execution model. Put application semantics into stage functions and
consume outputs with standard Iterator operations.

## Replace partial evaluation

Build a progressive plan with the `static_evaluator!` macro:

```rust
let evaluator = static_evaluator!(
    |context: &mut Context| compute_initial(context),
    |context: &mut Context| compute_remaining(context),
);

let mut evaluation = evaluator.iter(context);
if let Some(initial) = evaluation.next() {
    if should_continue(initial) {
        if let Some(remaining) = evaluation.next() {
            consume(remaining);
        }
    }
}
let context = evaluation.into_context();
```

The evaluator does not define `partial + residual`; a consumer can stop at any
point. Move shared intermediate data into Context.

## Replace score-set evaluation

The old `EvalF32/F64`, `DynScoreSet32/64`, normalized evaluators, and weighted
wrappers encoded output type and aggregation rules. Compose measurements and
math directly in stage closures. If outputs should be summed, use `.sum()` or
`.fold()` at the call site. For stages selected at runtime, use
`EvaluatorBuilder::new_dynamic::<C, O>()`; all dynamic stages require
`Send + Sync`. To reuse a dynamic plan across borrowed Context lifetimes,
implement `ContextFamily` for a representative such as `Context<'static>` and
use `new_dynamic_family::<Family, O>()`. The representative is compile-time
type information; actual inputs may borrow short-lived data.

## Replace witnessed normalized values

Use `V01::try_new(value)` for fallible validation or `V01::new(value)` for
validation with panic on failure. The input is converted to `f64`; that
converted value is preserved without clamping or normalization.

Use `Vs01::new(values, tolerance)` or `try_new` for a nonempty sequence of
values that convert to `f64`, each lie in `[0, 1]`, and whose ordinary
left-to-right `f64` sum is within the explicit absolute tolerance of one.
Inputs are materialized into private `Vec<f64>` storage. No exact rational sum
or native `f32` sum is promised.
