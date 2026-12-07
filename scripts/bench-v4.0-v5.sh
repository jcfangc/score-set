#!/usr/bin/env bash
set -euo pipefail

repo_root=$(git rev-parse --show-toplevel)
score_set_bench_tmp=$(mktemp -d)
trap 'rm -rf "$score_set_bench_tmp"' EXIT

mkdir -p "$score_set_bench_tmp/v4" "$score_set_bench_tmp/src"
git -C "$repo_root" archive v4.0.0 \
  | tar -x -C "$score_set_bench_tmp/v4"

cat > "$score_set_bench_tmp/Cargo.toml" <<EOF_MANIFEST
[package]
name = "score-set-v4-v5-benchmark"
version = "0.1.0"
edition = "2024"

[dependencies]
score-set-v4 = { package = "score-set", path = "v4" }
score-set-v5 = { package = "score-set", path = "$repo_root" }
EOF_MANIFEST

cat > "$score_set_bench_tmp/src/main.rs" <<'EOF_RUST'
use std::{hint::black_box, time::{Duration, Instant}};

const ITERATIONS: usize = 2_000_000;
const SAMPLES: usize = 9;

macro_rules! stages4 {
    ($($stage:tt),* $(,)?) => {
        score_set_v4::static_evaluator!(($(|context: &mut f64| *context + ($stage as f64),)*))
    };
}
macro_rules! stages5 {
    ($($stage:tt),* $(,)?) => {
        score_set_v5::static_evaluator!($(|context: &f64| *context + ($stage as f64),)*)
    };
}
fn report(name: &str, mut run: impl FnMut() -> f64) {
    for _ in 0..(ITERATIONS / 10) { black_box(run()); }
    let mut samples = Vec::<Duration>::with_capacity(SAMPLES);
    let mut checksum = 0.0;
    for _ in 0..SAMPLES {
        let start = Instant::now();
        for _ in 0..ITERATIONS { checksum += black_box(run()); }
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    println!("{name:20} {:.2} ns/eval checksum={}",
        samples[SAMPLES / 2].as_nanos() as f64 / ITERATIONS as f64,
        black_box(checksum));
}
fn dynamic4(count: usize) -> score_set_v4::Evaluator<std::vec::Vec<std::boxed::Box<dyn Fn(&mut f64) -> f64 + Send + Sync>>> {
    let mut plan = score_set_v4::Evaluator::new_dynamic::<f64, f64>();
    for stage in 0..count {
        plan = plan.stage(move |context: &mut f64| *context + stage as f64);
    }
    plan
}
fn dynamic5(count: usize) -> score_set_v5::Evaluator<std::vec::Vec<std::boxed::Box<dyn Fn(&f64) -> f64 + Send + Sync>>> {
    let mut plan = score_set_v5::Evaluator::new_dynamic::<f64, f64>();
    for stage in 0..count {
        plan = plan.stage(move |context: &f64| *context + stage as f64);
    }
    plan
}
macro_rules! compare {
    ($count:literal; $($stage:tt),+ $(,)?) => {{
        let v4 = stages4!($($stage),+);
        let v5 = stages5!($($stage),+);
        let v4_size = std::mem::size_of_val(&v4.iter(black_box(3.0_f64)));
        let v5_size = std::mem::size_of_val(&v5.cursor(black_box(3.0_f64)));
        println!("N={} cursor sizes: 4.0={} B, 5.0={} B", $count, v4_size, v5_size);
        report(concat!("4.0 / ", stringify!($count)), ||
            black_box(v4.iter(black_box(3.0_f64)).sum::<f64>()));
        report(concat!("5.0 / ", stringify!($count)), ||
            black_box(v5.cursor(black_box(3.0_f64)).sum::<f64>()));
        report(concat!("4.0 early / ", stringify!($count)), ||
            black_box(v4.iter(black_box(3.0_f64)).take(black_box(3)).sum::<f64>()));
        report(concat!("5.0 early / ", stringify!($count)), ||
            black_box(v5.cursor(black_box(3.0_f64)).take(black_box(3)).sum::<f64>()));
        let dynamic_v4 = dynamic4($count);
        let dynamic_v5 = dynamic5($count);
        let dynamic_v4_size = std::mem::size_of_val(&dynamic_v4.iter(black_box(3.0_f64)));
        let dynamic_v5_size = std::mem::size_of_val(&dynamic_v5.cursor(black_box(3.0_f64)));
        println!("N={} dynamic cursor sizes: 4.0={} B, 5.0={} B", $count, dynamic_v4_size, dynamic_v5_size);
        report(concat!("4.0 dyn / ", stringify!($count)), ||
            black_box(dynamic_v4.iter(black_box(3.0_f64)).sum::<f64>()));
        report(concat!("5.0 dyn / ", stringify!($count)), ||
            black_box(dynamic_v5.cursor(black_box(3.0_f64)).sum::<f64>()));
        report(concat!("4.0 dyn early / ", stringify!($count)), ||
            black_box(dynamic_v4.iter(black_box(3.0_f64)).take(black_box(3)).sum::<f64>()));
        report(concat!("5.0 dyn early / ", stringify!($count)), ||
            black_box(dynamic_v5.cursor(black_box(3.0_f64)).take(black_box(3)).sum::<f64>()));
    }};
}
fn main() {
    compare!(8; 0, 1, 2, 3, 4, 5, 6, 7);
    compare!(16; 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
    compare!(32; 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
        16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31);
    compare!(64; 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
        16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31,
        32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
        48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63);
}
EOF_RUST

cargo run --release --manifest-path "$score_set_bench_tmp/Cargo.toml"
