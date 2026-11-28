#!/usr/bin/env bash
set -euo pipefail

repo_root=$(git rev-parse --show-toplevel)
score_set_bench_tmp=$(mktemp -d)
trap 'rm -rf "$score_set_bench_tmp"' EXIT

mkdir -p "$score_set_bench_tmp/legacy" "$score_set_bench_tmp/src"
git -C "$repo_root" archive v3.1.0 | tar -x -C "$score_set_bench_tmp/legacy"

cat > "$score_set_bench_tmp/Cargo.toml" <<'EOF'
[package]
name = "score-set-v31-benchmark"
version = "0.1.0"
edition = "2024"

[dependencies]
score-set-v31 = { package = "score-set", path = "legacy" }
EOF

cat > "$score_set_bench_tmp/src/main.rs" <<'EOF'
use score_set_v31::traits::PartialEvalF64;
use std::{hint::black_box, time::{Duration, Instant}};

struct TwoStage;
impl PartialEvalF64<i64> for TwoStage {
    fn partial(&self, context: &i64) -> f64 { (context + 1) as f64 }
    fn residual(&self, context: &i64) -> f64 { ((context + 1) * 2) as f64 }
}

fn main() {
    const ITERATIONS: usize = 1_000_000;
    const SAMPLES: usize = 5;
    let evaluator: Box<dyn PartialEvalF64<i64>> = Box::new(TwoStage);
    let mut samples = Vec::<Duration>::with_capacity(SAMPLES);
    let mut checksum = 0.0;
    for _ in 0..SAMPLES {
        let start = Instant::now();
        for _ in 0..ITERATIONS {
            let context = black_box(3_i64);
            checksum += evaluator.partial(&context) + evaluator.residual(&context);
        }
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    println!(
        "score-set 3.1.0 PartialEvalF64: {:.2} ns/eval median (checksum {})",
        samples[SAMPLES / 2].as_nanos() as f64 / ITERATIONS as f64,
        black_box(checksum),
    );
}
EOF

cargo run --release --offline --manifest-path "$score_set_bench_tmp/Cargo.toml"
