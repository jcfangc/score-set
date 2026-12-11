//! Reusable progressive evaluators, composable scores, and checked numeric invariants.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod evaluator;
mod score;
mod v01;
mod vs01;

pub use evaluator::{Evaluator, EvaluatorCursor};
pub use score::{Intent, Measure, Metric, Score, Weighted};
pub use v01::{V01, V01Error};
pub use vs01::{Vs01, Vs01Error};

#[doc(hidden)]
/// Evaluator implementation details required by generated static plans.
/// This is not a stable user API.
pub mod __evaluator_support {
    pub use crate::evaluator::StageStorage;
}

#[doc(hidden)]
/// Proc-macro entry points; not a stable user API.
pub mod __macro_support {
    pub use score_set_macros::static_evaluator;
}

/// Builds a statically dispatched evaluator from heterogeneous stage expressions.
///
/// Each expression is evaluated once. An empty invocation creates an empty plan.
/// The stages in one plan must accept the same Context and return the same
/// Output type:
///
/// ```compile_fail
/// use score_set::static_evaluator;
/// let plan = static_evaluator!(|value: &usize| *value, |value: &String| value.len());
/// let _ = plan.cursor(1_usize).next();
/// ```
///
/// ```compile_fail
/// use score_set::static_evaluator;
/// let plan = static_evaluator!(|_: &()| 1_usize, |_: &()| String::new());
/// let _ = plan.cursor(()).next();
/// ```
///
/// Stage outputs cannot borrow the Context owned by the cursor and outlive it:
///
/// ```compile_fail
/// use score_set::static_evaluator;
/// let plan = static_evaluator!(|context: &String| context.as_str());
/// let escaped = plan.cursor(String::from("temporary context")).next().unwrap();
/// println!("{escaped}");
/// ```
#[macro_export]
macro_rules! static_evaluator {
    (($($stage:expr),* $(,)?)) => {
        $crate::__macro_support::static_evaluator!($crate; $($stage),*)
    };
    ($($stage:expr),* $(,)?) => {
        $crate::__macro_support::static_evaluator!($crate; $($stage),*)
    };
}
