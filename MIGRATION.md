# Migrating from 3.x to 4.0

Version 4 is a full API break. The crate no longer defines a score or partial
score execution model. Move application semantics into stage functions and
consume their outputs with standard Iterator operations.

## Replace partial evaluation

Old code implemented `PartialEvalF32` or `PartialEvalF64` with fixed `partial`
and `residual` methods. Build an ordered plan instead:

```rust
let evaluator = EvaluatorBuilder::new_static()
    .stage(|context: &mut Context| compute_initial(context))
    .stage(|context: &mut Context| compute_remaining(context))
    .build();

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

The evaluator does not define `partial + residual`, and stage outputs do not
control whether later stages run. A consumer may stop the iterator at any
point.

## Replace score-set evaluation

The old `EvalF32/F64`, `DynScoreSet32/64`, normalized evaluators, and weighted
wrappers encoded output type and aggregation rules. Compose the corresponding
measurements and math directly in one or more stage closures. If outputs should
be summed, use `.sum()` or `.fold()` at the call site. If runtime configuration
chooses heterogeneous stages, use `EvaluatorBuilder::new_dynamic::<Local, Owned<C>, O>()`
with the context family and output types fixed up front; this builder type
stays stable for zero or more stages. For borrowed context types that vary by
input lifetime, implement `ContextFamily` and use it in place of `Owned<C>`.
Static plans infer Context and Output at each `iter()` call. Choose `Shared`
only when its `Send + Sync` stage bounds are appropriate.

## Replace witnessed normalized values

Use `V01::try_new(value)` for fallible validation or `V01::new(value)` for
validation with panic on failure. The value is preserved exactly; neither
constructor clamps or normalizes it.

Use `Vs01::<_, Exact>::new(values)` for an exact binary-value sum of one,
`Vs01::<_, Rounded>::new(values)` or `try_new` for native left-to-right floating-point
sum semantics, or `Vs01::<_, Approx>::new(values, tolerance)` or `try_new` for an
explicit absolute tolerance. Select the policy based on the application's
mathematical contract.
