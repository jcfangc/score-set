#!/usr/bin/env bash
set -euo pipefail

repo_root=$(git rev-parse --show-toplevel)
score_set_bench_tmp=$(mktemp -d)
trap 'rm -rf "$score_set_bench_tmp"' EXIT

mkdir -p "$score_set_bench_tmp/legacy" "$score_set_bench_tmp/src"
git -C "$repo_root" archive v3.1.0 | tar -x -C "$score_set_bench_tmp/legacy"

cat > "$score_set_bench_tmp/Cargo.toml" <<EOF
[package]
name = "score-set-v31-benchmark"
version = "0.1.0"
edition = "2024"

[dependencies]
score-set-v31 = { package = "score-set", path = "legacy" }
score-set-v4 = { package = "score-set", path = "$repo_root" }
EOF

cat > "$score_set_bench_tmp/src/main.rs" <<'EOF'
use score_set_v31::traits::PartialEvalF64;
use score_set_v4::{EvaluatorBuilder, Local, Owned};
use std::{hint::black_box, time::{Duration, Instant}};

const ITERATIONS: usize = 1_000_000;
const SAMPLES: usize = 5;

struct TwoStage;
impl PartialEvalF64<f64> for TwoStage {
    fn partial(&self, context: &f64) -> f64 { context + 1.0 }
    fn residual(&self, context: &f64) -> f64 { (context + 1.0) * 2.0 }
}

fn main() {
    fn report(name: &str, mut run: impl FnMut() -> f64) {
        for _ in 0..100_000 { black_box(run()); }
        let mut samples = Vec::<Duration>::with_capacity(SAMPLES);
        let mut checksum = 0.0;
        for _ in 0..SAMPLES {
            let start = Instant::now();
            for _ in 0..ITERATIONS { checksum += black_box(run()); }
            samples.push(start.elapsed());
        }
        samples.sort_unstable();
        println!("{name:28} {:.2} ns/candidate median (checksum {})",
            samples[SAMPLES / 2].as_nanos() as f64 / ITERATIONS as f64,
            black_box(checksum));
    }

    let v3: Box<dyn PartialEvalF64<f64>> = Box::new(TwoStage);
    let static_plan = EvaluatorBuilder::new_static()
        .stage(|context: &mut f64| { *context += 1.0; *context })
        .stage(|context: &mut f64| { *context *= 2.0; *context })
        .build();
    let dynamic_plan = EvaluatorBuilder::new_dynamic::<Local, Owned<f64>, f64>()
        .stage(|context: &mut f64| { *context += 1.0; *context })
        .stage(|context: &mut f64| { *context *= 2.0; *context })
        .build();

    report("handwritten direct", || {
        let input = black_box(3.0_f64);
        let partial = input + 1.0;
        let residual = (input + 1.0) * 2.0;
        black_box(partial + residual)
    });
    report("handwritten progressive", || {
        let mut context = black_box(3.0_f64);
        let mut stage = 0;
        let mut total = 0.0;
        let stop_after = black_box(2_usize);
        while stage < stop_after {
            match stage {
                0 => { context += 1.0; total += context; }
                1 => { context *= 2.0; total += context; }
                _ => break,
            }
            stage += 1;
        }
        black_box(total)
    });
    report("score-set 3.1 PartialEvalF64", || {
        let input = black_box(3.0_f64);
        black_box(v3.partial(&input) + v3.residual(&input))
    });
    report("score-set 3.1 partial only", || {
        black_box(v3.partial(&black_box(3.0_f64)))
    });
    report("score-set 4.0 Static", || {
        black_box(static_plan.iter(black_box(3.0_f64)).sum::<f64>())
    });
    report("score-set 4.0 Static next only", || {
        black_box(static_plan.iter(black_box(3.0_f64)).next().unwrap_or_default())
    });
    report("score-set 4.0 Dynamic", || {
        black_box(dynamic_plan.iter(black_box(3.0_f64)).sum::<f64>())
    });
    report("score-set 4.0 Dynamic next only", || {
        black_box(dynamic_plan.iter(black_box(3.0_f64)).next().unwrap_or_default())
    });
    report("score-set 3.1 runtime partial", || {
        let input = black_box(3.0_f64);
        let stop_after = black_box(1_usize);
        let mut total = 0.0;
        if stop_after > 0 { total += v3.partial(&input); }
        black_box(total)
    });
    report("score-set 4.0 runtime static", || {
        let mut evaluation = static_plan.iter(black_box(3.0_f64));
        let mut total = 0.0;
        for _ in 0..black_box(1_usize) {
            let Some(output) = evaluation.next() else { break };
            total += output;
        }
        black_box(total)
    });
    report("score-set 4.0 runtime dynamic", || {
        let mut evaluation = dynamic_plan.iter(black_box(3.0_f64));
        let mut total = 0.0;
        for _ in 0..black_box(1_usize) {
            let Some(output) = evaluation.next() else { break };
            total += output;
        }
        black_box(total)
    });
}
EOF

cargo run --release --offline --manifest-path "$score_set_bench_tmp/Cargo.toml"
