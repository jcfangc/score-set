/// Error returned when a value is not finite or outside the closed interval `[0, 1]`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct V01Error;

mod sealed {
    pub trait Sealed {}
    impl Sealed for f32 {}
    impl Sealed for f64 {}
}

/// Floating-point values supported by [`V01`]. This trait is sealed.
#[doc(hidden)]
pub trait UnitValue: sealed::Sealed + Copy {
    fn in_unit_interval(self) -> bool;
    fn as_f64(self) -> f64;
    fn add_native(self, rhs: Self) -> Self;
    fn native_is_one(self) -> bool;
}

impl UnitValue for f32 {
    fn in_unit_interval(self) -> bool {
        self.is_finite() && (0.0..=1.0).contains(&self)
    }
    fn as_f64(self) -> f64 {
        self as f64
    }
    fn add_native(self, rhs: Self) -> Self {
        self + rhs
    }
    fn native_is_one(self) -> bool {
        self == 1.0
    }
}

impl UnitValue for f64 {
    fn in_unit_interval(self) -> bool {
        self.is_finite() && (0.0..=1.0).contains(&self)
    }
    fn as_f64(self) -> f64 {
        self
    }
    fn add_native(self, rhs: Self) -> Self {
        self + rhs
    }
    fn native_is_one(self) -> bool {
        self == 1.0
    }
}

/// A value validated to lie in `[0, 1]`.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
#[repr(transparent)]
pub struct V01<T>(T);

impl<T: UnitValue> V01<T> {
    /// Validates `value`, panicking if it is not finite or outside `[0, 1]`.
    pub fn new(value: T) -> Self {
        Self::try_new(value).expect("value must be finite and in [0, 1]")
    }

    /// Validates `value` without changing it.
    pub fn try_new(value: T) -> Result<Self, V01Error> {
        value
            .in_unit_interval()
            .then_some(Self(value))
            .ok_or(V01Error)
    }

    /// Returns the validated value.
    pub fn get(&self) -> T {
        self.0
    }

    /// Consumes the wrapper and returns the validated value.
    pub fn into_inner(self) -> T {
        self.0
    }
}
