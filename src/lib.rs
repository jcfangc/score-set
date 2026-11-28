//! Reusable, progressive evaluation plans and checked numeric invariants.
#![no_std]

extern crate alloc;

mod evaluator;
mod v01;
mod vs01;

pub use evaluator::{
    DynamicEvaluatorBuilder, Evaluation, Evaluator, EvaluatorBuilder, Local, Shared,
    StaticEvaluatorBuilder,
};
pub use v01::{V01, V01Error};
pub use vs01::{Approx, Exact, Rounded, Vs01, Vs01Error};
