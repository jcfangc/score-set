use score_set::static_evaluator;

#[derive(Default)]
struct Context {
    input: i64,
    scratch: i64,
}

fn main() {
    let evaluator = static_evaluator!((
        |context: &mut Context| {
            context.scratch = context.input + 3;
            context.scratch
        },
        |context: &mut Context| {
            context.scratch *= 2;
            context.scratch
        },
    ));

    let outputs = evaluator
        .iter(Context {
            input: 4,
            scratch: 0,
        })
        .collect::<Vec<_>>();
    assert_eq!(outputs, [7, 14]);
}
