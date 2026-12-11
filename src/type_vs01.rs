use alloc::vec::Vec;

use crate::V01;

/// Validation error for [`Vs01`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Vs01Error {
    /// The collection contains no values.
    Empty,
    /// At least one element is not finite or is outside `[0, 1]`.
    ElementOutOfRange,
    /// The left-to-right `f64` sum is outside the requested tolerance of one.
    SumMismatch,
    /// The tolerance is negative or non-finite.
    InvalidTolerance,
}

/// A validated, materialized nonempty sequence in `[0, 1]` whose ordinary
/// left-to-right `f64` sum is within `tolerance` of one.
///
/// The stored values are immutable through the public API:
///
/// ```compile_fail
/// use score_set::Vs01;
/// let mut values = Vs01::new([0.25, 0.75], 0.0);
/// values.values[0] = 1.0;
/// ```
///
/// ```compile_fail
/// use score_set::Vs01;
/// let mut values = Vs01::new([0.25, 0.75], 0.0);
/// values.values_mut()[0] = 1.0;
/// ```
pub struct Vs01 {
    values: Vec<f64>,
    tolerance: f64,
}

impl Vs01 {
    /// Validates and materializes values, panicking on invalid input.
    pub fn new<I>(values: I, tolerance: f64) -> Self
    where
        I: IntoIterator,
        I::Item: Into<f64>,
    {
        Self::try_new(values, tolerance)
            .expect("values must be nonempty, in [0, 1], and sum to one within tolerance")
    }

    /// Converts, validates, and materializes values in one pass.
    pub fn try_new<I>(values: I, tolerance: f64) -> Result<Self, Vs01Error>
    where
        I: IntoIterator,
        I::Item: Into<f64>,
    {
        if !tolerance.is_finite() || tolerance < 0.0 {
            return Err(Vs01Error::InvalidTolerance);
        }

        let iter = values.into_iter();
        let mut materialized = Vec::with_capacity(iter.size_hint().0.min(64));
        let mut sum = 0.0_f64;
        for item in iter {
            let value = item.into();
            if !V01::try_new(value).is_ok() {
                return Err(Vs01Error::ElementOutOfRange);
            }
            sum += value;
            materialized.push(value);
        }

        if materialized.is_empty() {
            return Err(Vs01Error::Empty);
        }
        if !(sum - 1.0).abs().is_finite() || (sum - 1.0).abs() > tolerance {
            return Err(Vs01Error::SumMismatch);
        }

        Ok(Self {
            values: materialized,
            tolerance,
        })
    }

    /// Returns the immutable validated values.
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    /// Returns the number of values.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Returns whether this set is empty. A valid `Vs01` is never empty.
    pub const fn is_empty(&self) -> bool {
        false
    }

    /// Returns the tolerance used to validate the sequence.
    pub const fn tolerance(&self) -> f64 {
        self.tolerance
    }

    /// Consumes the wrapper and returns its values.
    pub fn into_inner(self) -> Vec<f64> {
        self.values
    }
}

impl IntoIterator for Vs01 {
    type Item = f64;
    type IntoIter = alloc::vec::IntoIter<f64>;
    fn into_iter(self) -> Self::IntoIter {
        self.values.into_iter()
    }
}

impl<'a> IntoIterator for &'a Vs01 {
    type Item = &'a f64;
    type IntoIter = core::slice::Iter<'a, f64>;
    fn into_iter(self) -> Self::IntoIter {
        self.values.iter()
    }
}
