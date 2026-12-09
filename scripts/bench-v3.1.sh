#!/usr/bin/env bash
set -euo pipefail

repo_root=$(git rev-parse --show-toplevel)
score_set_bench_tmp=$(mktemp -d)
trap 'rm -rf "$score_set_bench_tmp"' EXIT

mkdir -p "$score_set_bench_tmp/v3" "$score_set_bench_tmp/src"
git -C "$repo_root" archive v3.1.0 | tar -x -C "$score_set_bench_tmp/v3"

cat > "$score_set_bench_tmp/Cargo.toml" <<EOF_MANIFEST
[package]
name = "score-set-score-composition-benchmark"
version = "0.1.0"
edition = "2024"

[dependencies]
score-set-v31 = { package = "score-set", path = "v3" }
score-set-v5 = { package = "score-set", path = "$repo_root" }
witnessed = "0.8.0"
EOF_MANIFEST

cat > "$score_set_bench_tmp/src/main.rs" <<'EOF_RUST'
use std::{hint::black_box, time::{Duration, Instant}};
use witnessed::WitnessExt;
use score_set_v31::traits::EvalF64;
use score_set_v5::{Intent, Measure, Metric, Score, V01, Weighted};

struct Measurement;
impl Measure<u64> for Measurement {
    type Output = u64;
    fn measure(&self, value: &u64) -> u64 { *value }
}
struct Preference;
impl Intent for Preference {
    type Input = u64;
    fn evaluate(&self, value: u64) -> V01 { V01::new(1.0 / (1.0 + value as f64)) }
}
struct Measurement3;
impl score_set_v31::traits::Measure<u64> for Measurement3 {
    type Output = u64;
    fn measure(&self, value: &u64) -> u64 { *value }
}
struct Preference3;
impl score_set_v31::traits::Map01F64 for Preference3 {
    type Input = u64;
    fn map(&self, value: u64) -> witnessed::Witnessed<f64, score_set_v31::traits::V01> {
        (1.0 / (1.0 + value as f64))
            .witness()
            .by(score_set_v31::traits::prove_v01_f64)
            .unwrap()
    }
}

fn report(name: &str, mut f: impl FnMut() -> f64) {
    const ITERATIONS: usize = 2_000_000;
    const SAMPLES: usize = 9;
    for _ in 0..200_000 { black_box(f()); }
    let mut samples = Vec::<Duration>::with_capacity(SAMPLES);
    let mut checksum = 0.0;
    for _ in 0..SAMPLES {
        let start = Instant::now();
        for _ in 0..ITERATIONS { checksum += black_box(f()); }
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    println!("{name:20} {:.2} ns/op checksum={}",
        samples[SAMPLES / 2].as_nanos() as f64 / ITERATIONS as f64,
        black_box(checksum));
}

fn main() {
    let old = score_set_v31::metric64(
        Measurement3,
        Preference3,
        score_set_v31::weight64(0.5).unwrap(),
    );
    let new = Weighted::new(Metric::new(Measurement, Preference), V01::new(0.5));
    report("score-set 3.1", || black_box(old.eval(&black_box(3_u64))));
    report("score-set 5.1", || black_box(new.score(&black_box(3_u64)).value()));
}
EOF_RUST

cargo run --release --manifest-path "$score_set_bench_tmp/Cargo.toml"
