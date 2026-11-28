use score_set::EvaluatorBuilder;

#[derive(Default)]
struct Context {
    input: i64,
    scratch: i64,
}

fn main() {
    let evaluator = EvaluatorBuilder::new_static()
        .stage(|context: &mut Context| {
            context.scratch = context.input + 3;
            context.scratch
        })
        .stage(|context: &mut Context| {
            context.scratch *= 2;
            context.scratch
        })
        .build();

    let outputs = evaluator
        .iter(Context {
            input: 4,
            scratch: 0,
        })
        .collect::<Vec<_>>();
    assert_eq!(outputs, [7, 14]);
}
