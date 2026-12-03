# Changelog

## 5.0.0

### Breaking changes

- Added `Measure`, `Intent`, and `Score`, with `Metric` and `Weighted` score
  combinators. Applications provide all concrete measurement and intent logic.
- Changed static and dynamic stages from `Fn(&mut Context) -> Output` to
  `Fn(&Context) -> Output`.
- Renamed `Evaluation` to `EvaluatorCursor` and `Evaluator::iter` to
  `Evaluator::cursor`; removed mutable Context access from the cursor.
- Kept stage outputs independent and unconstrained; no score aggregation or
  control-flow meaning is assigned by the evaluator.
- Kept `V01` and `Vs01` on their 4.0 `f64` validation contracts.

### Migration

See [MIGRATION.md](MIGRATION.md) for the 4.x to 5.0 migration guide.

## 4.0.0

### Breaking changes

- Added `static_evaluator!` for on-demand generation of heterogeneous static
  stage storage, with no fixed stage-count ceiling.
- Moved dynamic construction onto `Evaluator::new_dynamic`; dynamic stages
  require `Send + Sync` and are added directly to the evaluator.
- Removed all evaluator builders and `ContextFamily`; dynamic plans now accept
  one concrete Context type and lifetime.
- Replaced generic `V01<T>` with transparent `V01(f64)` and generic
  `Vs01<T, P>` policies with `Vs01 { values: Vec<f64>, tolerance: f64 }`.
- Removed `UnitValue`, `Exact`, `Rounded`, `Approx`, the exact integer sum
  accumulator, and policy accessors. `Vs01` now uses explicit-tolerance,
  left-to-right ordinary `f64` summation.
- Removed `PartialEvalF32/F64`, `EvalF32/F64`, `Measure`, map, weighted,
  normalized evaluator, and dynamic score-set APIs.
- Added the `score-set-macros` procedural macro crate. The main crate remains
  `no_std + alloc`; macro parsing dependencies are compile-time dependencies.

### Migration

```rust
let evaluator = static_evaluator!(
    |context: &mut Context| first_stage(context),
    |context: &mut Context| second_stage(context),
);

let dynamic = Evaluator::new_dynamic::<Context, Output>()
    .stage(first_stage)
    .stage(second_stage);
```

Use `V01::try_new(value)` and `Vs01::try_new(values, tolerance)`. See
[MIGRATION.md](MIGRATION.md) for the full migration guide and changed numeric
contract.
