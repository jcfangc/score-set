# Changelog

## 4.0.0

### Breaking changes

- Added `static_evaluator!` for on-demand generation of heterogeneous static
  stage storage, with no fixed stage-count ceiling.
- Unified dynamic construction under `new_dynamic` and `new_dynamic_family`;
  all dynamic stages now require `Send + Sync`.
- Removed Local/Shared-specific builders and dynamic mode types.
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

let dynamic = EvaluatorBuilder::new_dynamic::<Context, Output>()
    .stage(first_stage)
    .stage(second_stage)
    .build();
```

Use `V01::try_new(value)` and `Vs01::try_new(values, tolerance)`. See
[MIGRATION.md](MIGRATION.md) for the full migration guide and changed numeric
contract.
