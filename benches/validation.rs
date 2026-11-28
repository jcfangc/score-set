use score_set::{Approx, Exact, Rounded, V01, Vs01};
use std::{hint::black_box, time::Instant};

const ITERATIONS: usize = 1_000_000;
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
        "{name:20} {:>8.2} ns/check median",
        samples[SAMPLES / 2].as_nanos() as f64 / ITERATIONS as f64
    );
}

fn main() {
    let values = [0.125_f64; 8];
    report("V01 f64", || {
        black_box(V01::try_new(black_box(0.5_f64)).unwrap());
    });
    report("Vs01 exact", || {
        black_box(Vs01::<_, Exact>::try_new(black_box(values)).unwrap());
    });
    report("Vs01 rounded", || {
        black_box(Vs01::<_, Rounded>::try_new(black_box(values)).unwrap());
    });
    report("Vs01 approx", || {
        black_box(Vs01::<_, Approx>::try_new(black_box(values), 1e-12).unwrap());
    });
}
