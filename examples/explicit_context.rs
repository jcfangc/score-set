use std::cell::Cell;

use score_set::static_evaluator;

struct Context {
    input: i32,
    scratch: Cell<i32>,
}

fn main() {
    let evaluator = static_evaluator!((
        |context: &Context| {
            let value = context.input + 1;
            context.scratch.set(value);
            value
        },
        |context: &Context| context.scratch.get() * 10,
    ));

    let mut cursor = evaluator.cursor(Context {
        input: 0,
        scratch: Cell::new(0),
    });
    assert_eq!(cursor.next(), Some(1));
    assert_eq!(cursor.context().scratch.get(), 1);
    cursor.context().scratch.set(3);
    assert_eq!(cursor.next(), Some(30));
    assert_eq!(cursor.into_context().scratch.get(), 3);
}
