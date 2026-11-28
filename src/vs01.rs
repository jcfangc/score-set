use crate::v01::UnitValue;
use alloc::{boxed::Box, vec::Vec};

/// Validation error for [`Vs01`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Vs01Error {
    /// The collection contains no values.
    Empty,
    /// At least one element is not finite or is outside `[0, 1]`.
    ElementOutOfRange,
    /// The collection does not satisfy its selected sum invariant.
    SumMismatch,
    /// The approximate tolerance is negative or non-finite.
    InvalidTolerance,
    /// The fixed-width exact accumulator could not represent the sum.
    AccumulatorOverflow,
}

/// Require the exact sum of the represented binary floating-point values to be one.
pub struct Exact;
/// Require left-to-right, native-precision floating-point summation to equal one.
pub struct Rounded;
/// Require the exact sum to be within a caller-supplied absolute tolerance of one.
pub struct Approx {
    tolerance: f64,
}

impl Approx {
    /// Returns the absolute tolerance used to validate the collection.
    pub fn tolerance(&self) -> f64 {
        self.tolerance
    }
}

mod storage_sealed {
    pub trait Sealed {}
    impl<T> Sealed for alloc::vec::Vec<T> {}
    impl<T, const N: usize> Sealed for [T; N] {}
    impl<T> Sealed for alloc::boxed::Box<[T]> {}
    impl<T> Sealed for &[T] {}
}

/// Read-only contiguous storage accepted by [`Vs01`]. This trait is sealed.
#[doc(hidden)]
pub trait ValueStorage: storage_sealed::Sealed {
    /// The stored floating-point type.
    type Item: UnitValue;
    /// Returns the immutable elements.
    fn values(&self) -> &[Self::Item];
}

impl<T: UnitValue> ValueStorage for Vec<T> {
    type Item = T;
    fn values(&self) -> &[T] {
        self
    }
}
impl<T: UnitValue, const N: usize> ValueStorage for [T; N] {
    type Item = T;
    fn values(&self) -> &[T] {
        self
    }
}
impl<T: UnitValue> ValueStorage for Box<[T]> {
    type Item = T;
    fn values(&self) -> &[T] {
        self
    }
}
impl<T: UnitValue> ValueStorage for &[T] {
    type Item = T;
    fn values(&self) -> &[T] {
        self
    }
}

/// A validated nonempty collection whose elements lie in `[0, 1]` and whose
/// sum satisfies policy `P`.
pub struct Vs01<S, P> {
    values: S,
    policy: P,
}

impl<S: ValueStorage, P> Vs01<S, P> {
    /// Returns the immutable validated values.
    pub fn values(&self) -> &[S::Item] {
        self.values.values()
    }

    /// Returns the number of values.
    pub fn len(&self) -> usize {
        self.values.values().len()
    }

    /// Returns whether this set is empty. Valid `Vs01` values are never empty.
    pub const fn is_empty(&self) -> bool {
        false
    }

    /// Returns the validated storage by value.
    pub fn into_inner(self) -> S {
        self.values
    }

    /// Returns the policy value, which carries configuration for `Approx`.
    pub fn policy(&self) -> &P {
        &self.policy
    }
}

impl<S: ValueStorage> Vs01<S, Exact> {
    /// Validates values, panicking if they are empty or do not sum exactly to one.
    pub fn new(values: S) -> Self {
        Self::try_new(values).expect("values must be nonempty, in [0, 1], and sum exactly to one")
    }

    /// Validates values using exact binary-rational summation.
    pub fn try_new(values: S) -> Result<Self, Vs01Error> {
        validate_elements(values.values())?;
        let mut sum = ExactSum::new();
        for value in values.values() {
            sum.add(value.as_f64())
                .ok_or(Vs01Error::AccumulatorOverflow)?;
        }
        if !sum.equals_one() {
            return Err(Vs01Error::SumMismatch);
        }
        Ok(Self {
            values,
            policy: Exact,
        })
    }
}

impl<S: ValueStorage> Vs01<S, Rounded> {
    /// Validates values, panicking if they are empty, out of range, or do not
    /// sum to one using left-to-right native-precision arithmetic.
    pub fn new(values: S) -> Self {
        Self::try_new(values)
            .expect("values must be nonempty, in [0, 1], and sum to one using rounded summation")
    }

    /// Validates values using a left-to-right sum in the element's native precision.
    pub fn try_new(values: S) -> Result<Self, Vs01Error> {
        validate_elements(values.values())?;
        let mut iter = values.values().iter().copied();
        let mut sum = iter.next().ok_or(Vs01Error::Empty)?;
        for value in iter {
            sum = sum.add_native(value);
        }
        if !sum.native_is_one() {
            return Err(Vs01Error::SumMismatch);
        }
        Ok(Self {
            values,
            policy: Rounded,
        })
    }
}

impl<S: ValueStorage> Vs01<S, Approx> {
    /// Validates values, panicking if they are empty, out of range, or outside
    /// the supplied exact-sum tolerance.
    pub fn new(values: S, tolerance: f64) -> Self {
        Self::try_new(values, tolerance)
            .expect("values must be nonempty, in [0, 1], and within the exact-sum tolerance")
    }

    /// Validates values against an exact-sum absolute tolerance.
    pub fn try_new(values: S, tolerance: f64) -> Result<Self, Vs01Error> {
        if !tolerance.is_finite() || tolerance < 0.0 {
            return Err(Vs01Error::InvalidTolerance);
        }
        validate_elements(values.values())?;
        let mut sum = ExactSum::new();
        for value in values.values() {
            sum.add(value.as_f64())
                .ok_or(Vs01Error::AccumulatorOverflow)?;
        }
        if !sum
            .within_one(tolerance)
            .ok_or(Vs01Error::AccumulatorOverflow)?
        {
            return Err(Vs01Error::SumMismatch);
        }
        Ok(Self {
            values,
            policy: Approx { tolerance },
        })
    }
}

fn validate_elements<T: UnitValue>(values: &[T]) -> Result<(), Vs01Error> {
    if values.is_empty() {
        return Err(Vs01Error::Empty);
    }
    if values.iter().copied().all(UnitValue::in_unit_interval) {
        Ok(())
    } else {
        Err(Vs01Error::ElementOutOfRange)
    }
}

#[derive(Clone, Copy)]
struct ExactSum([u64; 18]);

impl ExactSum {
    const fn new() -> Self {
        Self([0; 18])
    }

    fn add(&mut self, value: f64) -> Option<()> {
        let bits = value.to_bits();
        let exponent = ((bits >> 52) & 0x7ff) as usize;
        let fraction = bits & ((1_u64 << 52) - 1);
        let (significand, shift) = if exponent == 0 {
            (fraction, 0)
        } else {
            ((1_u64 << 52) | fraction, exponent - 1)
        };
        if significand == 0 {
            return Some(());
        }
        let word = shift / 64;
        let offset = shift % 64;
        let expanded = (significand as u128) << offset;
        self.add_word(word, expanded as u64)?;
        self.add_word(word + 1, (expanded >> 64) as u64)?;
        Some(())
    }

    fn add_word(&mut self, mut index: usize, mut value: u64) -> Option<()> {
        while value != 0 {
            let limb = self.0.get_mut(index)?;
            let (sum, carry) = limb.overflowing_add(value);
            *limb = sum;
            value = u64::from(carry);
            index += 1;
        }
        Some(())
    }

    fn equals_one(&self) -> bool {
        self.0
            .iter()
            .enumerate()
            .all(|(index, limb)| *limb == if index == 16 { 1_u64 << 50 } else { 0 })
    }

    fn within_one(&self, tolerance: f64) -> Option<bool> {
        if tolerance >= usize::MAX as f64 {
            return Some(true);
        }
        let mut one = Self::new();
        one.add(1.0)?;
        let mut tolerance_sum = Self::new();
        tolerance_sum.add(tolerance)?;
        let (large, small) = if self.cmp(&one).is_ge() {
            (self, &one)
        } else {
            (&one, self)
        };
        let difference = large.subtract(small)?;
        Some(difference.cmp(&tolerance_sum).is_le())
    }

    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        for index in (0..self.0.len()).rev() {
            match self.0[index].cmp(&other.0[index]) {
                core::cmp::Ordering::Equal => {}
                ordering => return ordering,
            }
        }
        core::cmp::Ordering::Equal
    }

    fn subtract(&self, other: &Self) -> Option<Self> {
        let mut result = Self::new();
        let mut borrow = false;
        for index in 0..self.0.len() {
            let (value, first_borrow) = self.0[index].overflowing_sub(other.0[index]);
            let (value, second_borrow) = value.overflowing_sub(u64::from(borrow));
            result.0[index] = value;
            borrow = first_borrow || second_borrow;
        }
        (!borrow).then_some(result)
    }
}
