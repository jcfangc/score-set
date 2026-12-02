# score-set

`score-set` provides reusable progressive evaluators and checked floating-point
invariants. Evaluations own their contexts, share an ordered plan, and execute
stages lazily through the standard `Iterator` interface. The library is
`no_std + alloc`.

## Static evaluator

`static_evaluator!` accepts heterogeneous stage expressions, retains their
concrete closure types, and performs no framework heap allocation. The plan can
be reused with non-`Clone` contexts and across distinct input borrow lifetimes.

```rust
use score_set::static_evaluator;

struct Context { value: i32 }

let evaluator = static_evaluator!(
    |ctx: &mut Context| { ctx.value += 2; ctx.value },
    |ctx: &mut Context| { ctx.value *= 3; ctx.value },
);

let mut evaluation = evaluator.iter(Context { value: 1 });
assert_eq!(evaluation.next(), Some(3));
assert_eq!(evaluation.context().value, 3);
assert_eq!(evaluation.next(), Some(9));
assert_eq!(evaluation.next(), None);
assert_eq!(evaluation.into_context().value, 9);
```

Each stage expression is evaluated once. The macro supports empty plans,
trailing commas, and any number of stages. Stage outputs are returned as-is;
use standard iterator methods such as `map`, `fold`, `take`, `collect`, or
`last` to consume them.

## Dynamic evaluator

Dynamic evaluators accept heterogeneous closures selected at runtime and
require each stage to implement `Fn + Send + Sync`. Allocation occurs as
stages are added; evaluation creation and advancement do not allocate. Context
and Output do not need `Send`, `Sync`, `Clone`, or `'static` unless the caller's
own usage requires it.

```rust
use score_set::Evaluator;

let offset = 4;
let evaluator = Evaluator::new_dynamic::<i32, i32>()
    .stage(move |value: &mut i32| { *value += offset; *value })
    .stage(|value: &mut i32| { *value *= 2; *value });

assert_eq!(evaluator.iter(1).collect::<Vec<_>>(), [5, 10]);
```

Dynamic stages may borrow configuration, and a dynamic evaluator may use a
Context containing borrowed data. The Context type and its borrow lifetime are
fixed when that evaluator is created; reconstruct it when the input lifetime
changes. For one static plan reused across distinct input lifetimes, use a
static evaluator. See [`examples/borrowed_context.rs`](examples/borrowed_context.rs).

## Checked values

`V01` stores an `f64` validated to be finite and in `[0, 1]`:

```rust
use score_set::V01;

let weight = V01::try_new(0.75_f32)?;
assert_eq!(weight.get(), 0.75);
# Ok::<(), score_set::V01Error>(())
```

`Vs01` converts any finite iterator of `Into<f64>` items into private `Vec<f64>`
storage. It requires a nonempty collection, each value in `[0, 1]`, and a
left-to-right ordinary `f64` sum within the explicit absolute tolerance:

```rust
use score_set::Vs01;

let weights = Vs01::new([0.2_f64, 0.3, 0.5], 1e-12);
assert_eq!(weights.values(), &[0.2, 0.3, 0.5]);
```

The input is validated without normalization, clamping, or mutation. A zero
tolerance requires the computed floating-point sum to equal `1.0` exactly.

## Version 4

Version 4 is a breaking redesign. The old `Measure`, weighted evaluator,
dynamic score-set, and `PartialEvalF32/F64` execution APIs were removed. See
[CHANGELOG.md](CHANGELOG.md) and [MIGRATION.md](MIGRATION.md).

For maintainers, [RELEASING.md](RELEASING.md) documents the publication order
for the macro and main crates.

The evaluator does not interpret outputs or impose scoring, monotonicity,
normalization, search, pruning, or scheduling semantics.
