use score_set::Evaluator;

#[derive(Default)]
struct Context {
    input: i64,
    scratch: i64,
}

fn main() {
    let evaluator = Evaluator::new_static((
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
