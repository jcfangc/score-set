//! Reusable, progressive evaluation plans and checked numeric invariants.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod evaluator;
mod v01;
mod vs01;

pub use evaluator::{
    ContextFamily, DynamicEvaluatorBuilder, DynamicFamilyEvaluatorBuilder, Evaluation, Evaluator,
    EvaluatorBuilder,
};
pub use v01::{V01, V01Error};
pub use vs01::{Vs01, Vs01Error};

#[doc(hidden)]
pub mod __private {
    pub use crate::evaluator::StageStorage;
}

#[doc(hidden)]
pub use score_set_macros::static_evaluator as __static_evaluator;

/// Builds a statically dispatched evaluator from heterogeneous stage expressions.
///
/// Each expression is evaluated once. An empty invocation creates an empty plan.
/// The stages in one plan must accept the same Context and return the same
/// Output type:
///
/// ```compile_fail
/// use score_set::static_evaluator;
/// let plan = static_evaluator!(|value: &mut usize| *value, |value: &mut String| value.len());
/// let _ = plan.iter(1_usize).next();
/// ```
///
/// ```compile_fail
/// use score_set::static_evaluator;
/// let plan = static_evaluator!(|_: &mut ()| 1_usize, |_: &mut ()| String::new());
/// let _ = plan.iter(()).next();
/// ```
#[macro_export]
macro_rules! static_evaluator {
    (($($stage:expr),* $(,)?)) => {
        $crate::__static_evaluator!($crate; $($stage),*)
    };
    ($($stage:expr),* $(,)?) => {
        $crate::__static_evaluator!($crate; $($stage),*)
    };
}
