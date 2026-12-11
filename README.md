# score-set

`score-set` provides composable measurements and checked scores alongside a
lazy progressive evaluator. A `Measure` describes an observation, an `Intent`
maps that observation to a checked preference, and a `Score` composes them.
Stages receive a shared reference to Context and return independent outputs.
Context may still use interior mutability, so this API does not promise pure
stage functions.
The library is `no_std + alloc`.
Public traits are grouped under `score_set::traits`.

## Compose a score

The library defines no domain-specific measurement or preference function;
applications provide those implementations:

```rust
use score_set::traits::{Intent, Measure, Score};
use score_set::{Metric, V01, Weighted};

struct TextLength;
impl Measure<String> for TextLength {
    type Output = usize;
    fn measure(&self, text: &String) -> usize { text.len() }
}

struct PreferShortText;
impl Intent for PreferShortText {
    type Input = usize;
    fn evaluate(&self, length: usize) -> V01 {
        V01::new(1.0 / (1.0 + length as f64))
    }
}

let shortness = Metric::new(TextLength, PreferShortText);
let weighted = Weighted::new(shortness, V01::new(0.5));
assert!(weighted.score(&String::from("hello")).value() > 0.0);
```

The association `Intent<Input = Measure::Output>` is checked at compile time.
`Weighted` can wrap any `Score`; it scales one value but does not aggregate or
normalize multiple scores.

## Static evaluator

`static_evaluator!` accepts heterogeneous stage expressions, retains their
concrete closure types, and performs no framework heap allocation. Each stage
receives the same Context through a shared reference. The plan can be reused
across distinct input borrow lifetimes. A shared reference does not prevent
interior mutability such as `Cell` or `RefCell`.

```rust
use score_set::static_evaluator;

struct Context { value: i32 }
let evaluator = static_evaluator!(
    |ctx: &Context| ctx.value + 2,
    |ctx: &Context| ctx.value * 3,
);

let mut cursor = evaluator.cursor(Context { value: 1 });
assert_eq!(cursor.next(), Some(3));
assert_eq!(cursor.stage_num(), 1);
assert_eq!(cursor.next(), Some(3));
assert_eq!(cursor.next(), None);
assert_eq!(cursor.into_context().value, 1);
```

Stage expressions are evaluated once. Empty plans, trailing commas, and
arbitrary stage counts are supported. Outputs are returned as-is; use standard
Iterator methods such as `map`, `fold`, `take`, `collect`, or `last`.

## Dynamic evaluator

Dynamic evaluators accept heterogeneous closures selected at runtime and
require each stage to implement `Fn + Send + Sync`. The caller boxes and orders
stages in a container before constructing the evaluator; cursor creation and
advancement do not allocate. Context and
Output do not need `Send`, `Sync`, `Clone`, or `'static` unless the caller's
own usage requires it.

```rust
use score_set::Evaluator;

let offset = 4;
let stages: Vec<Box<dyn Fn(&i32) -> i32 + Send + Sync>> = vec![
    Box::new(move |value: &i32| *value + offset),
    Box::new(|value: &i32| *value * 2),
];
let evaluator = Evaluator::from_dynamic(stages);

assert_eq!(evaluator.cursor(1).collect::<Vec<_>>(), [5, 2]);
```

Need per-evaluation scratch state? Put it in the Context and use interior
mutability such as `Cell` or `RefCell` where appropriate. The evaluator itself
does not manage mutable workspaces or schedule concurrent tasks.

## Checked values

`V01` stores an `f64` validated to be finite and in `[0, 1]`:

```rust
use score_set::V01;

let weight = V01::try_new(0.75_f32)?;
assert_eq!(weight.value(), 0.75);
# Ok::<(), score_set::V01Error>(())
```

`Vs01` materializes values converted to `f64` in a private `Vec`. It requires a
nonempty sequence, every value in `[0, 1]`, and an ordinary left-to-right
floating-point sum within the explicit absolute tolerance of one. It does not
normalize or modify the input.

## Version 5

Version 5 restores reusable measurement and score composition while changing
progressive stages to receive `&Context`. See [CHANGELOG.md](CHANGELOG.md) and
[MIGRATION.md](MIGRATION.md) for the breaking changes.
