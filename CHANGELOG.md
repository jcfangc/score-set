# Changelog

## 4.0.0

### Breaking changes

- Replaced `PartialEvalF32/F64` with tuple-constructed `Evaluator` plans,
  runtime `EvaluatorBuilder` constructors, and lazy `Evaluation` iterators.
- Removed `EvalF32/F64`, `Measure`, `Map01F32/F64`, `NormalizedEval32/64`,
  `Weighted32/64`, `DynScoreSet32/64`, and the `metric32/64` and `weight32/64`
  helpers. These APIs coupled execution to fixed numeric scoring semantics.
- Replaced `Witnessed<T, V01>` with validated `V01<T>` values.
- Added `Vs01<T, P>` for explicitly validated collection sum invariants.
- Removed the `witnessed` dependency.
- Raised the crate version to 4.0.0.

### Migration

Replace a two-stage partial evaluator with a statically typed closure tuple:

```rust
let evaluator = Evaluator::new_static((
    |context: &mut Context| first_stage(context),
    |context: &mut Context| second_stage(context),
));

for output in evaluator.iter(context) {
    consume(output);
}
```

Move any shared intermediate data into `Context`. The evaluator does not add
stage outputs together; use `fold`, `sum`, or a caller-defined reducer when
aggregation is part of the application contract.

Replace witnessed range values with `V01::try_new(value)` or
`V01::new(value)`. Replace normalized weight collections with `Vs01` and choose
`Exact`, `Rounded`, or `Approx` explicitly.
