use score_set::{Evaluator, V01, static_evaluator};

struct Candidate {
    partial: f64,
    residual: f64,
    gc: f64,
    tm: f64,
}

fn partial_loss(candidate: &&Candidate) -> f64 {
    candidate.partial
}

fn residual_loss(candidate: &&Candidate) -> f64 {
    candidate.residual
}

#[test]
fn partial_eval_migration_preserves_explicit_partial_plus_residual_aggregation() {
    let candidate = Candidate {
        partial: 0.25,
        residual: 0.5,
        gc: 0.4,
        tm: 0.6,
    };
    let threshold = 1.0;
    let evaluator = static_evaluator!(|ctx: &&Candidate| partial_loss(ctx), |ctx: &&Candidate| {
        residual_loss(ctx)
    },);

    let mut cursor = evaluator.cursor(&candidate);
    let partial = cursor.next().unwrap();
    assert!(partial <= threshold);
    assert_eq!(partial + cursor.next().unwrap(), 0.75);
}

fn gc_score(candidate: &Candidate) -> V01 {
    V01::new(candidate.gc)
}

fn tm_score(candidate: &Candidate) -> V01 {
    V01::new(candidate.tm)
}

#[test]
fn dyn_score_set_migration_accepts_borrowed_context_and_explicit_aggregation() {
    let candidate = Candidate {
        partial: 0.0,
        residual: 0.0,
        gc: 0.4,
        tm: 0.6,
    };
    type Stage = dyn for<'a> Fn(&&'a Candidate) -> f64 + Send + Sync;
    let stages: Vec<Box<Stage>> = vec![
        Box::new(|candidate| gc_score(candidate).value()),
        Box::new(|candidate| tm_score(candidate).value()),
    ];
    let evaluator = Evaluator::from_dynamic(stages);

    assert_eq!(evaluator.cursor(&candidate).sum::<f64>(), 1.0);
}
