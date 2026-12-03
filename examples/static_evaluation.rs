use std::cell::Cell;

use score_set::static_evaluator;

#[derive(Default)]
struct Context {
    input: i64,
    scratch: Cell<i64>,
}

fn main() {
    let evaluator = static_evaluator!((
        |context: &Context| {
            let value = context.input + 3;
            context.scratch.set(value);
            value
        },
        |context: &Context| context.scratch.get() * 2,
    ));

    let outputs = evaluator
        .cursor(Context {
            input: 4,
            scratch: Cell::new(0),
        })
        .collect::<Vec<_>>();
    assert_eq!(outputs, [7, 14]);
}
