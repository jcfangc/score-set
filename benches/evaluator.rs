use score_set::{EvaluatorBuilder, Local, Owned};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

const ITERATIONS: usize = 1_000_000;
const SAMPLES: usize = 5;
type PrototypeStage = fn(&mut f64) -> f64;

struct BufferContext {
    input: [f64; 64],
    work: Vec<f64>,
}

struct FunctionTable<const N: usize> {
    calls: [PrototypeStage; N],
}

impl<const N: usize> FunctionTable<N> {
    fn new(seed: usize) -> Self {
        Self {
            calls: core::array::from_fn(|index| {
                if (index + seed).is_multiple_of(2) {
                    prototype_increment
                } else {
                    prototype_increment_by_two
                }
            }),
        }
    }

    fn iter(&self, context: f64) -> FunctionTableEvaluation<'_, N> {
        FunctionTableEvaluation {
            plan: self,
            context,
            stage_num: 0,
        }
    }
}

struct FunctionTableEvaluation<'a, const N: usize> {
    plan: &'a FunctionTable<N>,
    context: f64,
    stage_num: usize,
}

impl<const N: usize> Iterator for FunctionTableEvaluation<'_, N> {
    type Item = f64;

    fn next(&mut self) -> Option<Self::Item> {
        let index = self.stage_num;
        if index == N {
            return None;
        }
        self.stage_num += 1;
        Some((self.plan.calls[index])(&mut self.context))
    }
}

fn prototype_increment(context: &mut f64) -> f64 {
    *context += 1.0;
    *context
}

fn prototype_increment_by_two(context: &mut f64) -> f64 {
    *context += 2.0;
    *context
}

struct Leaf(PrototypeStage);
struct Branch<L, R> {
    left: L,
    right: R,
}

trait BalancedStorage {
    const LEN: usize;
    fn call_at(&self, index: usize, context: &mut f64) -> f64;
}

impl BalancedStorage for Leaf {
    const LEN: usize = 1;
    fn call_at(&self, _: usize, context: &mut f64) -> f64 {
        (self.0)(context)
    }
}

impl<L: BalancedStorage, R: BalancedStorage> BalancedStorage for Branch<L, R> {
    const LEN: usize = L::LEN + R::LEN;
    #[inline]
    fn call_at(&self, index: usize, context: &mut f64) -> f64 {
        if index < L::LEN {
            self.left.call_at(index, context)
        } else {
            self.right.call_at(index - L::LEN, context)
        }
    }
}

type Tree2 = Branch<Leaf, Leaf>;
type Tree4 = Branch<Tree2, Tree2>;
type Tree8 = Branch<Tree4, Tree4>;
type Tree16 = Branch<Tree8, Tree8>;
type Tree32 = Branch<Tree16, Tree16>;
type Tree64 = Branch<Tree32, Tree32>;

fn next_prototype_stage(seed: &mut usize) -> PrototypeStage {
    let stage = if (*seed).is_multiple_of(2) {
        prototype_increment
    } else {
        prototype_increment_by_two
    };
    *seed += 1;
    stage
}
fn tree2(seed: &mut usize) -> Tree2 {
    Branch {
        left: Leaf(next_prototype_stage(seed)),
        right: Leaf(next_prototype_stage(seed)),
    }
}
fn tree4(seed: &mut usize) -> Tree4 {
    Branch {
        left: tree2(seed),
        right: tree2(seed),
    }
}
fn tree8(seed: &mut usize) -> Tree8 {
    Branch {
        left: tree4(seed),
        right: tree4(seed),
    }
}
fn tree16(seed: &mut usize) -> Tree16 {
    Branch {
        left: tree8(seed),
        right: tree8(seed),
    }
}
fn tree32(seed: &mut usize) -> Tree32 {
    Branch {
        left: tree16(seed),
        right: tree16(seed),
    }
}
fn tree64(seed: &mut usize) -> Tree64 {
    Branch {
        left: tree32(seed),
        right: tree32(seed),
    }
}

struct BalancedEvaluation<'a, T> {
    plan: &'a T,
    context: f64,
    stage_num: usize,
}

impl<T: BalancedStorage> Iterator for BalancedEvaluation<'_, T> {
    type Item = f64;
    fn next(&mut self) -> Option<Self::Item> {
        if self.stage_num == T::LEN {
            return None;
        }
        let index = self.stage_num;
        self.stage_num += 1;
        Some(self.plan.call_at(index, &mut self.context))
    }
}

fn balanced_iter<T: BalancedStorage>(plan: &T, context: f64) -> BalancedEvaluation<'_, T> {
    BalancedEvaluation {
        plan,
        context,
        stage_num: 0,
    }
}

macro_rules! static_plan {
    ($($stage:tt),+ $(,)?) => {{
        let builder = EvaluatorBuilder::new_static();
        $(let increment = 1.0 + (($stage % 3) as f64);
        let builder = builder.stage(move |context: &mut f64| {
            *context += increment;
            *context
        });)*
        builder.build()
    }};
}

macro_rules! static_plan_with_seed {
    ($seed:expr; $($stage:tt),+ $(,)?) => {{
        let base = $seed;
        let builder = EvaluatorBuilder::new_static();
        $(let increment = base + (($stage % 3) as f64);
        let builder = builder.stage(move |context: &mut f64| {
            *context += increment;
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
    let static_empty = EvaluatorBuilder::new_static().build();
    let static_one = static_plan!(0);
    let dynamic_plan = EvaluatorBuilder::new_dynamic::<Local, Owned<f64>, f64>()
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
    let static_four = static_plan!(0, 1, 2, 3);
    let mut dynamic_builder = EvaluatorBuilder::new_dynamic::<Local, Owned<f64>, f64>();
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
    let buffer_static = EvaluatorBuilder::new_static()
        .stage(|context: &mut BufferContext| {
            context.work.clear();
            context.work.extend_from_slice(&context.input);
            context.work.iter().sum::<f64>()
        })
        .stage(|context: &mut BufferContext| {
            for value in &mut context.work {
                *value *= 2.0;
            }
            context.work.iter().sum::<f64>()
        })
        .build();
    let buffer_dynamic = EvaluatorBuilder::new_dynamic::<Local, Owned<BufferContext>, f64>()
        .stage(|context: &mut BufferContext| {
            context.work.clear();
            context.work.extend_from_slice(&context.input);
            context.work.iter().sum::<f64>()
        })
        .stage(|context: &mut BufferContext| {
            for value in &mut context.work {
                *value *= 2.0;
            }
            context.work.iter().sum::<f64>()
        })
        .build();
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
    report("4.0 static 0", || {
        black_box(static_empty.iter::<f64, f64>(black_box(3_f64)).sum::<f64>())
    });
    report("4.0 static 1", || {
        black_box(static_one.iter(black_box(3_f64)).sum::<f64>())
    });

    report("4.0 dynamic", || {
        black_box(dynamic_plan.iter(black_box(3_f64)).sum::<f64>())
    });

    report("4.0 static 8", || {
        black_box(static_eight.iter(black_box(0_f64)).sum::<f64>())
    });
    report("4.0 static 4", || {
        black_box(static_four.iter(black_box(0_f64)).sum::<f64>())
    });

    let make_buffer_context = || BufferContext {
        input: [1.0; 64],
        work: Vec::with_capacity(64),
    };
    let mut static_buffer_context = Some(make_buffer_context());
    let mut dynamic_buffer_context = Some(make_buffer_context());
    println!(
        "buffer static Evaluation size: {} bytes",
        std::mem::size_of_val(&buffer_static.iter(make_buffer_context()))
    );
    report_sized("static reused buffer", 5_000, || {
        let mut evaluation = buffer_static.iter(static_buffer_context.take().unwrap());
        let mut result = 0.0;
        #[allow(clippy::while_let_on_iterator)]
        while let Some(output) = evaluation.next() {
            result += output;
        }
        static_buffer_context = Some(evaluation.into_context());
        black_box(result)
    });
    report_sized("dynamic reused buffer", 5_000, || {
        let mut evaluation = buffer_dynamic.iter(dynamic_buffer_context.take().unwrap());
        let mut result = 0.0;
        #[allow(clippy::while_let_on_iterator)]
        while let Some(output) = evaluation.next() {
            result += output;
        }
        dynamic_buffer_context = Some(evaluation.into_context());
        black_box(result)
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
    report_sized("dynamic64 runtime stop", 5_000, || {
        let mut evaluation = dynamic_64.iter(black_box(0_f64));
        let mut total = 0.0;
        for _ in 0..black_box(17_usize) {
            let Some(output) = evaluation.next() else {
                break;
            };
            total += output;
        }
        black_box(total)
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
                black_box(evaluation).stage_num() as f64
            });
            report_sized(&format!("{name} one step"), 5_000, || {
                black_box(plan.iter(black_box(0_f64)).next()).unwrap_or_default()
            });
            report_sized(&format!("{name} full"), 5_000, || {
                let mut evaluation = plan.iter(black_box(0_f64));
                let mut total = 0.0;
                while let Some(output) = evaluation.next() {
                    total += output;
                }
                black_box(total)
            });
            report_sized(&format!("{name} runtime stop"), 5_000, || {
                let mut evaluation = plan.iter(black_box(0_f64));
                let mut total = 0.0;
                for _ in 0..black_box(17_usize) {
                    let Some(output) = evaluation.next() else {
                        break;
                    };
                    total += output;
                }
                black_box(total)
            });
        }};
    }
    report_static_size!("static 16", static_16);
    report_static_size!("static 32", static_32);
    report_static_size!("static 64", static_64);
    let mut build_seed = 0_usize;
    report_sized("static64 plan build", 5_000, || {
        build_seed = build_seed.wrapping_add(1);
        let seed = black_box(build_seed as f64);
        let plan = static_plan_with_seed!(seed;
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63,
        );
        black_box(plan);
        0.0
    });
    report_sized("dynamic64 plan build", 5_000, || {
        build_seed = build_seed.wrapping_add(1);
        let seed = black_box(build_seed);
        let mut builder = EvaluatorBuilder::new_dynamic::<Local, Owned<f64>, f64>();
        for stage_index in 0..64 {
            let increment = ((seed + stage_index) % 3 + 1) as f64;
            builder = builder.stage(move |context: &mut f64| {
                *context += increment;
                *context
            });
        }
        black_box(builder.build());
        0.0
    });

    let table16 = FunctionTable::<16>::new(3);
    let table32 = FunctionTable::<32>::new(3);
    let table64 = FunctionTable::<64>::new(3);
    let mut tree_seed = 3;
    let balanced16 = tree16(&mut tree_seed);
    let balanced32 = tree32(&mut tree_seed);
    let balanced64 = tree64(&mut tree_seed);
    report_sized("fn table 64 build", 5_000, || {
        build_seed = build_seed.wrapping_add(1);
        black_box(FunctionTable::<64>::new(black_box(build_seed)));
        0.0
    });
    report_sized("balanced tree 64 build", 5_000, || {
        build_seed = build_seed.wrapping_add(1);
        black_box(tree64(&mut build_seed));
        0.0
    });
    macro_rules! report_prototype {
        ($name:literal, $plan:ident, $count:literal) => {{
            let plan = &$plan;
            let name = $name;
            let evaluation = plan.iter(0.0);
            println!(
                "{name:24} Evaluation size: {} bytes",
                std::mem::size_of_val(&evaluation)
            );
            report_sized(&format!("{name} full"), 5_000, || {
                black_box(plan.iter(black_box(0.0)).sum::<f64>())
            });
            report_sized(&format!("{name} runtime stop"), 5_000, || {
                let mut evaluation = plan.iter(black_box(0.0));
                let mut total = 0.0;
                for _ in 0..black_box(17.min($count)) {
                    let Some(output) = evaluation.next() else {
                        break;
                    };
                    total += output;
                }
                black_box(total)
            });
        }};
    }
    macro_rules! report_balanced {
        ($name:literal, $plan:ident) => {{
            let plan = &$plan;
            let name = $name;
            let evaluation = balanced_iter(plan, 0.0);
            println!(
                "{name:24} Evaluation size: {} bytes",
                std::mem::size_of_val(&evaluation)
            );
            report_sized(&format!("{name} full"), 5_000, || {
                black_box(balanced_iter(plan, black_box(0.0)).sum::<f64>())
            });
            report_sized(&format!("{name} runtime stop"), 5_000, || {
                let mut evaluation = balanced_iter(plan, black_box(0.0));
                let mut total = 0.0;
                for _ in 0..black_box(17_usize) {
                    let Some(output) = evaluation.next() else {
                        break;
                    };
                    total += output;
                }
                black_box(total)
            });
        }};
    }
    report_prototype!("fn table 16", table16, 16);
    report_prototype!("fn table 32", table32, 32);
    report_prototype!("fn table 64", table64, 64);
    report_balanced!("balanced tree 16", balanced16);
    report_balanced!("balanced tree 32", balanced32);
    report_balanced!("balanced tree 64", balanced64);
}
