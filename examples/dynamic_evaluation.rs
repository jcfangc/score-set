use score_set::{EvaluatorBuilder, Owned, Shared};

fn main() {
    let adjustment = 5;
    let evaluator = EvaluatorBuilder::new_dynamic::<Shared, Owned<i64>, i64>()
        .stage(move |context: &mut i64| {
            *context += adjustment;
            *context
        })
        .stage(|context: &mut i64| {
            *context *= 2;
            *context
        })
        .build();

    assert_eq!(evaluator.iter(3).collect::<Vec<_>>(), [8, 16]);
}
