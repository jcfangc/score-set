use score::static_evaluator;

fn main() {
    let plan = static_evaluator!(|context: &usize| *context + 1,);
    assert_eq!(plan.cursor(4).next(), Some(5));
}
