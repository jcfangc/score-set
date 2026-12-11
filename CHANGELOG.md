# Changelog

## 7.0.0

### Breaking changes

- Moved `Measure`, `Intent`, and `Score` from the crate root to
  `score_set::traits`. The module also exposes `StageStorage`, which the
  static evaluator macro implements.

### Changed

- Organized the source by type ownership and added a boring-linter
  pre-commit check.

## 6.0.0

### Breaking changes

- Replaced `Evaluator::new_dynamic` and `.stage()` with
  `Evaluator::from_dynamic(Vec<Box<F>>)`. Callers now prepare and order the
  boxed stages; HRTB stage objects can serve borrowed Contexts with varying
  input lifetimes.

## 5.1.0

### Added

- Added read-only `Metric::measure()` / `Metric::intent()` and
  `Weighted::inner()` / `Weighted::weight()` accessors.
- Added `V01::value()` as the singular counterpart to `Vs01::values()` and
  deprecated `V01::get()` with a migration note.

### Fixed
- Corrected 3.1-to-5.0 migration examples for borrowed Context types and added
  executable integration coverage for the partial/residual and dynamic cases.
- Hardened the score-composition microbenchmark against constant folding.
- Clarified that stages receive Context through a shared reference, which does
  not rule out interior mutability.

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

See [MIGRATION.md](MIGRATION.md) for migration guidance from 3.1 and 4.x.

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
