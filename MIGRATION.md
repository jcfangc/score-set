# Migrating from 4.x to 5.0

Version 5 restores typed score composition and changes evaluator stages to
receive an immutable Context. This is a breaking API release.

## Restore reusable score composition

Implement `Measure<C>` for an objective observation and `Intent` for the
application's mapping from that observation to `V01`, then combine them with
`Metric`:

```rust
struct Length;
impl score_set::Measure<String> for Length {
    type Output = usize;
    fn measure(&self, context: &String) -> usize { context.len() }
}

struct Preference;
impl score_set::Intent for Preference {
    type Input = usize;
    fn evaluate(&self, value: usize) -> score_set::V01 {
        score_set::V01::new((value as f64 / 100.0).min(1.0))
    }
}

let metric = score_set::Metric::new(Length, Preference);
let weighted = score_set::Weighted::new(metric, score_set::V01::new(0.5));
let score = score_set::Score::score(&weighted, &String::from("example"));
```

The `Intent::Input = Measure::Output` equality is checked at compile time.
Implementations of measurements and evaluation preferences remain application
specific. `Weighted` scales one score and does not combine multiple scores.

## Make stages read Context

Change stage signatures from `Fn(&mut C) -> O` to `Fn(&C) -> O`. The evaluator
passes the same Context to every stage and does not carry intermediate stage
state forward automatically. If a stage needs to reuse scratch memory, place it
inside the Context and use an appropriate interior-mutability type such as
`Cell` or `RefCell`.

```rust
let evaluator = static_evaluator!(
    |context: &Context| measure_initial(context),
    |context: &Context| measure_refined(context),
);
let mut cursor = evaluator.cursor(context);
if let Some(first) = cursor.next() {
    consume(first);
}
let context = cursor.into_context();
```

`Evaluation` is renamed to `EvaluatorCursor`, and `Evaluator::iter(context)` is
renamed to `Evaluator::cursor(context)`. `context_mut()` is removed; `context()`
continues to provide shared access and `into_context()` returns the owned
Context. The cursor still implements standard `Iterator`, `ExactSizeIterator`,
and `FusedIterator`.

## Keep outputs explicit

Outputs remain a single unconstrained type per evaluator. They are returned to
the caller and are not stored in the cursor or passed to the next stage. Use
Iterator adapters to aggregate or transform outputs. `Option`, `Result`, and
`V01` have no special evaluator control-flow semantics.

## Numeric invariants

`V01` and `Vs01` keep their 4.0 contracts: finite `f64` values in `[0, 1]`, and
nonempty value sequences validated using ordinary left-to-right `f64` summation
with an explicit tolerance. No clamping, normalization, or exact rational sum
is performed.
