use score_set::{EvaluatorBuilder, Local};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

const ITERATIONS: usize = 1_000_000;
const SAMPLES: usize = 5;

macro_rules! static_plan {
    ($($stage:tt),+ $(,)?) => {{
        let builder = EvaluatorBuilder::new_static();
        $(let _ = $stage;
        let builder = builder.stage(|context: &mut f64| {
                *context += 1.0;
                *context
            });)*
        builder.build()
    }};
}

fn report(name: &str, mut run: impl FnMut() -> f64) {
    for _ in 0..(ITERATIONS / 10) {
        black_box(run());
    }

    let mut samples = Vec::<Duration>::with_capacity(SAMPLES);
    let mut checksum = 0.0_f64;
    for _ in 0..SAMPLES {
        let start = Instant::now();
        for _ in 0..ITERATIONS {
            checksum += black_box(run());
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

fn report_sized(name: &str, iterations: usize, mut run: impl FnMut() -> f64) {
    for _ in 0..(iterations / 10) {
        black_box(run());
    }

    let mut samples = Vec::<Duration>::with_capacity(SAMPLES);
    let mut checksum = 0.0_f64;
    for _ in 0..SAMPLES {
        let start = Instant::now();
        for _ in 0..iterations {
            checksum += black_box(run());
        }
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    println!(
        "{name:20} {:>8.2} ns/op median (checksum {})",
        samples[SAMPLES / 2].as_nanos() as f64 / iterations as f64,
        black_box(checksum)
    );
}

fn main() {
    let static_plan = EvaluatorBuilder::new_static()
        .stage(|context: &mut f64| {
            *context += 1.0;
            *context
        })
        .stage(|context: &mut f64| {
            *context *= 2.0;
            *context
        })
        .build();
    let dynamic_plan = EvaluatorBuilder::new_dynamic::<Local, f64, f64>()
        .stage(|context: &mut f64| {
            *context += 1.0;
            *context
        })
        .stage(|context: &mut f64| {
            *context *= 2.0;
            *context
        })
        .build();
    let static_eight = EvaluatorBuilder::new_static()
        .stage(|context: &mut f64| {
            *context += 1.0;
            *context
        })
        .stage(|context: &mut f64| {
            *context += 1.0;
            *context
        })
        .stage(|context: &mut f64| {
            *context += 1.0;
            *context
        })
        .stage(|context: &mut f64| {
            *context += 1.0;
            *context
        })
        .stage(|context: &mut f64| {
            *context += 1.0;
            *context
        })
        .stage(|context: &mut f64| {
            *context += 1.0;
            *context
        })
        .stage(|context: &mut f64| {
            *context += 1.0;
            *context
        })
        .stage(|context: &mut f64| {
            *context += 1.0;
            *context
        })
        .build();
    let mut dynamic_builder = EvaluatorBuilder::new_dynamic::<Local, f64, f64>();
    for _ in 0..64 {
        dynamic_builder = dynamic_builder.stage(|context: &mut f64| {
            *context += 1.0;
            *context
        });
    }
    let dynamic_64 = dynamic_builder.build();
    let static_16 = static_plan!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
    let static_32 = static_plan!(
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        25, 26, 27, 28, 29, 30, 31,
    );
    let static_64 = static_plan!(
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
        48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63,
    );
    report("direct calls", || {
        let mut context = black_box(3_f64);
        context += 1.0;
        let first = context;
        context *= 2.0;
        black_box(first + context)
    });

    report("4.0 static", || {
        black_box(static_plan.iter(black_box(3_f64)).sum::<f64>())
    });

    report("4.0 dynamic", || {
        black_box(dynamic_plan.iter(black_box(3_f64)).sum::<f64>())
    });

    report("4.0 static 8", || {
        black_box(static_eight.iter(black_box(0_f64)).sum::<f64>())
    });

    report("dynamic 64 / take 0", || {
        black_box(dynamic_64.iter(black_box(0_f64)).take(0).sum::<f64>())
    });
    report("dynamic 64 / take 1", || {
        black_box(dynamic_64.iter(black_box(0_f64)).take(1).sum::<f64>())
    });
    report("dynamic 64 / take 8", || {
        black_box(dynamic_64.iter(black_box(0_f64)).take(8).sum::<f64>())
    });
    report("dynamic 64 / take all", || {
        black_box(dynamic_64.iter(black_box(0_f64)).sum::<f64>())
    });

    macro_rules! report_static_size {
        ($name:literal, $plan:ident) => {{
            let plan = &$plan;
            let name = $name;
            println!(
                "{name:20} Evaluation size: {} bytes",
                std::mem::size_of_val(&plan.iter(0.0))
            );
            report_sized(&format!("{name} init"), 5_000, || {
                let evaluation = plan.iter(black_box(0_f64));
                *black_box(evaluation.context())
            });
            report_sized(&format!("{name} one step"), 5_000, || {
                black_box(plan.iter(black_box(0_f64)).next()).unwrap_or_default()
            });
            report_sized(&format!("{name} full"), 5_000, || {
                black_box(plan.iter(black_box(0_f64)).sum::<f64>())
            });
        }};
    }
    report_static_size!("static 16", static_16);
    report_static_size!("static 32", static_32);
    report_static_size!("static 64", static_64);
}
