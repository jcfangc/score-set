use score_set::{EvaluatorBuilder, Local};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

const ITERATIONS: usize = 1_000_000;
const SAMPLES: usize = 5;

trait LegacyPartial: Send + Sync {
    fn partial(&self, context: &i64) -> i64;
    fn residual(&self, context: &i64) -> i64;
}

struct LegacyTwoStage;
impl LegacyPartial for LegacyTwoStage {
    fn partial(&self, context: &i64) -> i64 {
        context + 1
    }

    fn residual(&self, context: &i64) -> i64 {
        (context + 1) * 2
    }
}

fn report(name: &str, mut run: impl FnMut() -> i64) {
    for _ in 0..(ITERATIONS / 10) {
        black_box(run());
    }

    let mut samples = Vec::<Duration>::with_capacity(SAMPLES);
    let mut checksum = 0_i64;
    for _ in 0..SAMPLES {
        let start = Instant::now();
        for _ in 0..ITERATIONS {
            checksum = checksum.wrapping_add(black_box(run()));
        }
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    let median = samples[SAMPLES / 2];
    println!(
        "{name:20} {:>8.2} ns/eval median (checksum {})",
        median.as_nanos() as f64 / ITERATIONS as f64,
        black_box(checksum)
    );
}

fn main() {
    let static_plan = EvaluatorBuilder::new_static()
        .stage(|context: &mut i64| {
            *context += 1;
            *context
        })
        .stage(|context: &mut i64| {
            *context *= 2;
            *context
        })
        .build();
    let dynamic_plan = EvaluatorBuilder::new_dynamic::<Local>()
        .stage(|context: &mut i64| {
            *context += 1;
            *context
        })
        .stage(|context: &mut i64| {
            *context *= 2;
            *context
        })
        .build();
    let static_eight = EvaluatorBuilder::new_static()
        .stage(|context: &mut i64| {
            *context += 1;
            *context
        })
        .stage(|context: &mut i64| {
            *context += 1;
            *context
        })
        .stage(|context: &mut i64| {
            *context += 1;
            *context
        })
        .stage(|context: &mut i64| {
            *context += 1;
            *context
        })
        .stage(|context: &mut i64| {
            *context += 1;
            *context
        })
        .stage(|context: &mut i64| {
            *context += 1;
            *context
        })
        .stage(|context: &mut i64| {
            *context += 1;
            *context
        })
        .stage(|context: &mut i64| {
            *context += 1;
            *context
        })
        .build();
    let mut dynamic_builder =
        EvaluatorBuilder::new_dynamic::<Local>().stage(|context: &mut i64| {
            *context += 1;
            *context
        });
    for _ in 1..64 {
        dynamic_builder = dynamic_builder.stage(|context: &mut i64| {
            *context += 1;
            *context
        });
    }
    let dynamic_64 = dynamic_builder.build();
    let legacy: Box<dyn LegacyPartial> = Box::new(LegacyTwoStage);

    report("direct calls", || {
        let mut context = black_box(3_i64);
        context += 1;
        let first = context;
        context *= 2;
        black_box(first + context)
    });

    report("3.1 partial trait", || {
        let context = black_box(3_i64);
        let evaluator = black_box(&*legacy);
        let partial = evaluator.partial(&context);
        let residual = evaluator.residual(&context);
        black_box(partial + residual)
    });

    report("4.0 static", || {
        black_box(static_plan.iter(black_box(3_i64)).sum::<i64>())
    });

    report("4.0 dynamic", || {
        black_box(dynamic_plan.iter(black_box(3_i64)).sum::<i64>())
    });

    report("4.0 static 8", || {
        black_box(static_eight.iter(black_box(0_i64)).sum::<i64>())
    });

    report("dynamic 64 / take 0", || {
        black_box(dynamic_64.iter(black_box(0_i64)).take(0).sum::<i64>())
    });
    report("dynamic 64 / take 1", || {
        black_box(dynamic_64.iter(black_box(0_i64)).take(1).sum::<i64>())
    });
    report("dynamic 64 / take 8", || {
        black_box(dynamic_64.iter(black_box(0_i64)).take(8).sum::<i64>())
    });
    report("dynamic 64 / take all", || {
        black_box(dynamic_64.iter(black_box(0_i64)).sum::<i64>())
    });
}
