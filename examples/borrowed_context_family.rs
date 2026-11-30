use score_set::{ContextFamily, EvaluatorBuilder};

struct BorrowedText<'a> {
    text: &'a str,
}

impl ContextFamily for BorrowedText<'static> {
    type Context<'a> = BorrowedText<'a>;
}

fn main() {
    let evaluator = EvaluatorBuilder::new_dynamic_local_family::<BorrowedText<'static>, usize>()
        .stage(|context: &mut BorrowedText<'_>| context.text.len())
        .build();

    {
        let first = String::from("first input");
        assert_eq!(
            evaluator.iter(BorrowedText { text: &first }).last(),
            Some(first.len())
        );
    }

    {
        let second = String::from("a separate input lifetime");
        assert_eq!(
            evaluator.iter(BorrowedText { text: &second }).last(),
            Some(second.len())
        );
    }
}
