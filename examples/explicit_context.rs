use score_set::static_evaluator;

#[derive(Debug, PartialEq)]
struct Context {
    value: i32,
}

fn main() {
    let evaluator = static_evaluator!((
        |context: &mut Context| {
            context.value += 1;
            context.value
        },
        |context: &mut Context| {
            context.value *= 10;
            context.value
        },
    ));

    let mut evaluation = evaluator.iter(Context { value: 0 });
    assert_eq!(evaluation.next(), Some(1));
    evaluation.context_mut().value += 2;
    assert_eq!(evaluation.next(), Some(30));
    assert_eq!(evaluation.into_context(), Context { value: 30 });
}
