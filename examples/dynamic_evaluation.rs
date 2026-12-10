use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use score_set::Evaluator;

extern crate alloc;

fn main() {
    let adjustment = 5;
    type Stage = dyn Fn(&i64) -> i64 + Send + Sync;
    let stages: Vec<Box<Stage>> = vec![
        Box::new(move |context: &i64| *context + adjustment),
        Box::new(|context: &i64| *context * 2),
    ];
    let evaluator = Evaluator::from_dynamic(stages);

    assert_eq!(evaluator.cursor(3).collect::<Vec<_>>(), [8, 6]);
}
