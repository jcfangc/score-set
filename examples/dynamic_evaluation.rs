use score_set::Evaluator;

fn main() {
    let adjustment = 5;
    let evaluator = Evaluator::new_dynamic::<i64, i64>()
        .stage(move |context: &i64| *context + adjustment)
        .stage(|context: &i64| *context * 2);

    assert_eq!(evaluator.cursor(3).collect::<Vec<_>>(), [8, 6]);
}
