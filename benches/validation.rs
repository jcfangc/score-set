use score_set::{V01, Vs01};
use std::{hint::black_box, time::Instant};

const ITERATIONS: usize = 300_000;
const SAMPLES: usize = 5;

fn report(name: &str, mut validate: impl FnMut()) {
    for _ in 0..(ITERATIONS / 10) {
        validate();
    }
    let mut samples = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        for _ in 0..ITERATIONS {
            validate();
        }
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    println!(
        "{name:24} {:>8.2} ns/check median",
        samples[SAMPLES / 2].as_nanos() as f64 / ITERATIONS as f64
    );
}

fn main() {
    let values = [0.125_f64; 8];
    report("V01 f64", || {
        black_box(V01::try_new(black_box(0.5_f64)).unwrap());
    });
    report("Vs01 fused array", || {
        black_box(Vs01::try_new(black_box(values), 1e-12).unwrap());
    });
    report("Vs01 Vec input", || {
        let input = Vec::from(black_box(values));
        black_box(Vs01::try_new(input, 1e-12).unwrap());
    });
    report("collect then validate", || {
        let materialized: Vec<f64> = black_box(values).into_iter().collect();
        let mut sum = 0.0_f64;
        let valid = !materialized.is_empty()
            && materialized.iter().copied().all(|value| {
                let in_range = V01::try_new(value).is_ok();
                sum += value;
                in_range
            });
        black_box((materialized, valid && (sum - 1.0).abs() <= 1e-12));
    });
}
