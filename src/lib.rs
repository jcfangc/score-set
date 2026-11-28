//! Reusable, progressive evaluation plans and checked numeric invariants.
#![no_std]

extern crate alloc;

#[allow(private_bounds, private_interfaces)]
mod evaluator;
mod v01;
mod vs01;

pub use evaluator::{
    DynamicBuilderStart, DynamicEvaluatorBuilder, Evaluation, Evaluator, EvaluatorBuilder, Local,
    Shared, StaticEvaluatorBuilder,
};
pub use v01::{V01, V01Error};
pub use vs01::{Approx, Exact, Rounded, Vs01, Vs01Error};
