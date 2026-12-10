use alloc::{boxed::Box, vec};
use score_set::Evaluator;

extern crate alloc;

struct BorrowedText<'a> {
    text: &'a str,
}

fn main() {
    let text = String::from("input borrowed by the Context");
    type Stage = dyn for<'a> Fn(&BorrowedText<'a>) -> usize + Send + Sync;
    let stages: alloc::vec::Vec<Box<Stage>> =
        vec![Box::new(|context: &BorrowedText<'_>| context.text.len())];
    let evaluator = Evaluator::from_dynamic(stages);

    assert_eq!(
        evaluator.cursor(BorrowedText { text: &text }).next(),
        Some(text.len())
    );
}
