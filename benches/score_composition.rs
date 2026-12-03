use score_set::{Intent, Measure, Metric, Score, V01, Weighted};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

const ITERATIONS: usize = 2_000_000;
const SAMPLES: usize = 9;

struct Value;

impl Measure<u64> for Value {
    type Output = u64;

    fn measure(&self, context: &u64) -> Self::Output {
        *context
    }
}

struct Preference;

impl Intent for Preference {
    type Input = u64;

    fn evaluate(&self, value: Self::Input) -> V01 {
        V01::new(1.0 / (1.0 + value as f64))
    }
}

struct FixedScore;

impl Score<()> for FixedScore {
    fn score(&self, _: &()) -> V01 {
        V01::new(0.8)
    }
}

fn report(name: &str, mut run: impl FnMut() -> f64) {
    for _ in 0..(ITERATIONS / 10) {
        black_box(run());
    }

    let mut samples = Vec::<Duration>::with_capacity(SAMPLES);
    let mut checksum = 0.0;
    for _ in 0..SAMPLES {
        let start = Instant::now();
        for _ in 0..ITERATIONS {
            checksum += black_box(run());
        }
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    println!(
        "{name:24} {:.2} ns/op checksum={}",
        samples[SAMPLES / 2].as_nanos() as f64 / ITERATIONS as f64,
        black_box(checksum)
    );
}

fn main() {
    let measure_then_intent = Metric::new(Value, Preference);
    let weighted_metric = Weighted::new(measure_then_intent, V01::new(0.5));
    let weighted_fixed = Weighted::new(FixedScore, V01::new(0.25));
    let score = V01::new(0.8);
    let weight = V01::new(0.25);

    report("metric + weighted", || {
        black_box(weighted_metric.score(&black_box(3_u64)).get())
    });
    report("weighted fixed score", || {
        black_box(weighted_fixed.score(&black_box(())).get())
    });
    report("checked V01 product", || {
        black_box(V01::new(weight.get() * score.get()).get())
    });
    report("raw f64 product", || black_box(weight.get() * score.get()));
}
