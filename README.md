# score-set

`score-set` provides reusable progressive evaluators and checked floating-point
invariants. An evaluator stores an ordered plan of stages. Each evaluation owns
its context and runs stages lazily through the standard `Iterator` interface.
The crate is `no_std` and uses `alloc` for dynamic stage storage.

## Installation

```toml
[dependencies]
score-set = "4.0.0"
```

## Static evaluator

Static builders retain concrete closure types, make no framework heap
allocations, and work with non-`Clone` contexts and outputs.

```rust
use score_set::EvaluatorBuilder;

struct Context {
    value: i32,
}

let evaluator = EvaluatorBuilder::new_static()
    .stage(|ctx: &mut Context| {
        ctx.value += 2;
        ctx.value
    })
    .stage(|ctx: &mut Context| {
        ctx.value *= 3;
        ctx.value
    })
    .build();

let mut evaluation = evaluator.iter(Context { value: 1 });
assert_eq!(evaluation.next(), Some(3));
assert_eq!(evaluation.context().value, 3);
assert_eq!(evaluation.next(), Some(9));
assert_eq!(evaluation.next(), None);
let context = evaluation.into_context();
assert_eq!(context.value, 9);
```

The same `Evaluator` can create independent evaluations. Stage outputs are
returned as-is; use ordinary iterator methods such as `map`, `fold`, `take`,
`collect`, or `last` to consume them.

## Dynamic evaluator

Dynamic builders accept heterogeneous closures selected at runtime and allocate
when stages are added. Evaluation creation and stage advancement do not allocate.
`Local` permits thread-local closures; `Shared` requires each stage to be
`Send + Sync`.

```rust
use score_set::{EvaluatorBuilder, Local, Owned};

let offset = 4;
let evaluator = EvaluatorBuilder::new_dynamic::<Local, Owned<i32>, i32>()
    .stage(move |value: &mut i32| {
        *value += offset;
        *value
    })
    .stage(|value: &mut i32| {
        *value *= 2;
        *value
    })
    .build();

let outputs: Vec<_> = evaluator.iter(1).collect();
assert_eq!(outputs, [5, 10]);
```

Dynamic stages may borrow their configuration. Use `Owned<C>` for a concrete
context type. To reuse a dynamic evaluator with borrowed contexts from distinct
lifetimes, implement `ContextFamily` with a lifetime-indexed associated context
type, then use that family as the builder's context parameter. Static plans
infer their context and output types at each `iter()` call. `Shared` adds only
the thread-safety bounds required for sharing the evaluator; contexts and
outputs do not need to be `Send` or `Sync` unless the caller moves the
evaluation between threads.

See [`examples/borrowed_context_family.rs`](examples/borrowed_context_family.rs)
for a dynamic evaluator reused with disjoint borrowed input lifetimes.

## Checked values

`V01<T>` validates one `f32` or `f64` value without clamping or changing it:

```rust
use score_set::V01;

let weight = V01::try_new(0.75_f64)?;
assert_eq!(weight.get(), 0.75);
# Ok::<(), score_set::V01Error>(())
```

`Vs01<S, P>` validates a nonempty collection whose elements are in `[0, 1]`
and whose sum follows one explicit policy:

- `Exact`: exact sum of the represented binary floating-point values is one.
- `Rounded`: left-to-right sum in the element's native precision is one.
- `Approx`: exact sum is within a caller-provided absolute tolerance of one.

```rust
use score_set::{Exact, Vs01};

let weights = Vs01::<_, Exact>::new([0.25_f64, 0.75]);
assert_eq!(weights.values(), &[0.25, 0.75]);
```

Supported storage includes arrays, `Vec`, boxed slices, and immutable slices.
The validated wrapper does not expose mutable access to its elements.

## Version 4

Version 4 is a breaking redesign. The old `Measure`, map, weighted evaluator,
dynamic score-set, and `PartialEvalF32/F64` execution APIs were removed. See
[CHANGELOG.md](CHANGELOG.md) and [MIGRATION.md](MIGRATION.md) for the migration
details.

The evaluator does not interpret outputs or impose scoring, monotonicity,
normalization, search, pruning, or scheduling semantics.
