use score_set::Evaluator;

struct BorrowedText<'a> {
    text: &'a str,
}

fn main() {
    let text = String::from("input borrowed by the Context");
    let evaluator = Evaluator::new_dynamic::<BorrowedText<'_>, usize>()
        .stage(|context: &mut BorrowedText<'_>| context.text.len());

    assert_eq!(
        evaluator.iter(BorrowedText { text: &text }).next(),
        Some(text.len())
    );
}
