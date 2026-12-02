use score_set::Evaluator;

fn main() {
    let adjustment = 5;
    let evaluator = Evaluator::new_dynamic::<i64, i64>()
        .stage(move |context: &mut i64| {
            *context += adjustment;
            *context
        })
        .stage(|context: &mut i64| {
            *context *= 2;
            *context
        });

    assert_eq!(evaluator.iter(3).collect::<Vec<_>>(), [8, 16]);
}
