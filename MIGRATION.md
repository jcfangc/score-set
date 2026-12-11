# Migrating to 5.0, 6.0, and 7.0

## From 6.x to 7.0: import traits from `score_set::traits`

Replace `use score_set::{Intent, Measure, Score};` with:

```rust
use score_set::traits::{Intent, Measure, Score};
```

If you refer to the stage dispatch protocol directly, use
`score_set::traits::StageStorage`. Concrete types such as `Metric`,
`Weighted`, and `Evaluator`, and the `static_evaluator!` macro, remain
available at the crate root. Evaluator construction and cursor behavior
are unchanged.

Version 5 restores typed score composition and changes evaluator stages to
receive Context through a shared reference. This is a breaking API release;
interior mutability remains possible in user-defined Context types.

## From 3.1 directly to 5.0

The 5.0 score layer keeps the useful composition boundary from 3.1, but returns
`V01` instead of a witnessed raw `f64`:

| 3.1 API | 5.0 API |
| --- | --- |
| `Measure<C>` | `Measure<C>` (arbitrary associated `Output`) |
| `Map01F64` | `Intent` (returns `V01`) |
| `EvalF64` | `Score<C>` (returns `V01`) |
| `NormalizedEval64<M, G>` | `Metric<M, I>` |
| `Weighted64<S>` / `weight64` | `Weighted<S>` / `V01::new(weight)` |
| `Witnessed<f64, V01>` | `V01` |
| `metric64(measure, map, weight)` | `Weighted::new(Metric::new(measure, intent), weight)` |

For example, a 3.1 `metric64` pipeline becomes:

```rust
use score_set::traits::{Intent, Measure, Score};
use score_set::{Metric, V01, Weighted};

struct Length;
impl Measure<str> for Length {
    type Output = usize;
    fn measure(&self, text: &str) -> usize { text.len() }
}

struct PreferShort;
impl Intent for PreferShort {
    type Input = usize;
    fn evaluate(&self, length: usize) -> V01 {
        V01::new(1.0 / (1.0 + length as f64))
    }
}

let score = Weighted::new(
    Metric::new(Length, PreferShort),
    V01::new(0.5),
);
let value = score.score("example");
```

### `PartialEvalF64`

There is no direct `PartialEvalF64` replacement. Represent its partial loss
and residual loss as ordered stages with a common output type, then let the
caller aggregate them explicitly:

```rust
let evaluator = score_set::static_evaluator!(
    |ctx: &&Candidate| partial_loss(ctx),
    |ctx: &&Candidate| residual_loss(ctx),
);
let mut cursor = evaluator.cursor(&candidate);
let partial = cursor.next().unwrap();
if partial <= threshold {
    let total = partial + cursor.next().unwrap();
    consume(total);
}
```

The evaluator only guarantees order and lazy execution. It does not identify a
partial loss, residual loss, bound, or valid pruning condition. Preserve the
3.1 algorithm's incumbent comparison and proof that early termination is
sound in application code. The example assumes a minimization problem, a
nonnegative residual, and that equality continues evaluation; adapt the
condition to the application's actual proof. In 5.0, later stages receive the
same Context through a shared reference; one stage's output is not implicitly
passed to another stage.

### `DynScoreSet64`

Use a dynamic evaluator when runtime configuration selects the stages, then
aggregate explicitly with standard Iterator methods:

```rust
type Stage = dyn for<'a> Fn(&&'a Candidate) -> f64 + Send + Sync;
let stages: Vec<Box<Stage>> = vec![
    Box::new(|candidate| gc_score(candidate).value()),
    Box::new(|candidate| tm_score(candidate).value()),
];
let evaluator = score_set::Evaluator::from_dynamic(stages);
let total = evaluator.cursor(&candidate).sum::<f64>();
```

This does not automatically preserve any normalization, weighting, or
pruning semantics previously supplied by a `DynScoreSet64` helper. Add those
rules explicitly at the call site or in application-owned `Score` types.

## Restore reusable score composition

Implement `Measure<C>` for an objective observation and `Intent` for the
application's mapping from that observation to `V01`, then combine them with
`Metric`:

```rust
struct Length;
impl score_set::traits::Measure<String> for Length {
    type Output = usize;
    fn measure(&self, context: &String) -> usize { context.len() }
}

struct Preference;
impl score_set::traits::Intent for Preference {
    type Input = usize;
    fn evaluate(&self, value: usize) -> score_set::V01 {
        score_set::V01::new((value as f64 / 100.0).min(1.0))
    }
}

let metric = score_set::Metric::new(Length, Preference);
let weighted = score_set::Weighted::new(metric, score_set::V01::new(0.5));
let score = score_set::traits::Score::score(&weighted, &String::from("example"));
```

## From 5.x to 6.0: prepare dynamic stages before constructing the evaluator

Replace `Evaluator::new_dynamic::<C, O>().stage(...)` with an explicitly typed
`Vec<Box<dyn Fn(&C) -> O + Send + Sync>>`, then pass it to
`Evaluator::from_dynamic(stages)`. For a borrowed Context whose inner input
lifetime varies per cursor, make the stage trait object higher-ranked:

```rust
struct BorrowedContext<'a> { input: &'a str }
type Stage = dyn for<'a> Fn(&BorrowedContext<'a>) -> usize + Send + Sync;
let stages: Vec<Box<Stage>> = vec![Box::new(|context| context.input.len())];
let evaluator = score_set::Evaluator::from_dynamic(stages);
```

The caller now owns stage boxing, ordering, and runtime assembly. The evaluator
continues to share the stage plan and lazily run one stage per iterator step.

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
