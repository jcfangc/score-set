use score::static_evaluator;

fn main() {
    let plan = static_evaluator!(|context: &mut usize| *context + 1,);
    assert_eq!(plan.iter(4).next(), Some(5));
}
