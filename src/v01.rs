/// Error returned when a value is not finite or outside the closed interval `[0, 1]`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct V01Error;

/// A value validated to lie in `[0, 1]`.
///
/// The field cannot be initialized or modified directly:
///
/// ```compile_fail
/// use score_set::V01;
/// let _invalid = V01(2.0);
/// ```
///
/// ```compile_fail
/// use score_set::V01;
/// let mut value = V01::new(0.5);
/// value.0 = 2.0;
/// ```
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
#[repr(transparent)]
pub struct V01(f64);

impl V01 {
    /// Validates `value`, panicking if its `f64` representation is invalid.
    pub fn new(value: impl Into<f64>) -> Self {
        Self::try_new(value).expect("value must be finite and in [0, 1]")
    }

    /// Converts and validates `value` without changing its `f64` representation.
    pub fn try_new(value: impl Into<f64>) -> Result<Self, V01Error> {
        let value = value.into();
        (value.is_finite() && (0.0..=1.0).contains(&value))
            .then_some(Self(value))
            .ok_or(V01Error)
    }

    /// Returns the validated value.
    pub const fn value(&self) -> f64 {
        self.0
    }

    /// Returns the validated value.
    ///
    /// Prefer [`value`](Self::value) for symmetry with `Vs01::values`.
    #[deprecated(since = "5.1.0", note = "use `value()` instead")]
    pub const fn get(&self) -> f64 {
        self.0
    }

    /// Consumes the wrapper and returns the validated value.
    pub const fn into_inner(self) -> f64 {
        self.0
    }

    /// Multiplies two validated unit values, which are closed under `*`.
    pub(crate) const fn product(self, rhs: Self) -> Self {
        Self(self.0 * rhs.0)
    }
}

impl From<V01> for f64 {
    fn from(value: V01) -> Self {
        value.0
    }
}
