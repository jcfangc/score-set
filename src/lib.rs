//! Reusable, progressive evaluation plans and checked numeric invariants.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod evaluator;
mod v01;
mod vs01;

pub use evaluator::{
    ContextFamily, DynamicEvaluatorBuilder, DynamicLocalFamilyEvaluatorBuilder,
    DynamicSharedFamilyEvaluatorBuilder, Evaluation, Evaluator, EvaluatorBuilder,
};
pub use v01::{V01, V01Error};
pub use vs01::{Approx, Exact, Rounded, Vs01, Vs01Error};
