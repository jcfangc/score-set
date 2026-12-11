//! Public traits implemented by evaluation stages and score components.

use crate::V01;

/// Measures an objective value from a Context.
pub trait Measure<C: ?Sized> {
    /// The objective value produced by the measurement.
    type Output;

    /// Measures the supplied Context.
    fn measure(&self, context: &C) -> Self::Output;
}

/// Applies an application's evaluation preference to a measured value.
pub trait Intent {
    /// The measurement value accepted by this evaluation intent.
    type Input;

    /// Maps a measurement to a validated unit-interval score.
    fn evaluate(&self, value: Self::Input) -> V01;
}

/// Produces a checked score for a Context.
pub trait Score<C: ?Sized> {
    /// Scores the supplied Context.
    fn score(&self, context: &C) -> V01;
}

/// Dispatch contract used by [`crate::Evaluator`] to invoke ordered stages.
///
/// Implementations must keep `len()` stable while an evaluator cursor borrows
/// the storage and accept every index smaller than that length. The
/// [`static_evaluator!`](crate::static_evaluator) macro generates this
/// implementation for its stage tuple.
#[allow(clippy::len_without_is_empty)]
pub trait StageStorage<C, O> {
    /// Returns the number of stages. This value must remain stable while a cursor borrows the storage.
    fn len(&self) -> usize;

    /// Runs the stage at `index`, where `index < self.len()`.
    fn call_at(&self, index: usize, context: &C) -> O;
}
