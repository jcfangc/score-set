use score_set::{Approx, Exact, Rounded, V01, V01Error, Vs01, Vs01Error};

#[test]
fn v01_validates_f32_and_f64_without_changing_values() {
    assert_eq!(std::mem::size_of::<V01<f64>>(), std::mem::size_of::<f64>());
    assert_eq!(
        std::mem::align_of::<V01<f64>>(),
        std::mem::align_of::<f64>()
    );
    assert_eq!(V01::try_new(0.0_f32).unwrap().into_inner(), 0.0);
    assert_eq!(V01::new(1.0_f64).get(), 1.0);
    assert_eq!(V01::new(-0.0_f64).get().to_bits(), (-0.0_f64).to_bits());

    for value in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -f64::EPSILON,
        1.0 + f64::EPSILON,
    ] {
        assert_eq!(V01::try_new(value), Err(V01Error));
    }
}

#[test]
fn exact_sum_uses_the_exact_binary_values() {
    let set = Vs01::<_, Exact>::try_new([0.25_f64, 0.75]).unwrap();
    assert_eq!(set.values(), &[0.25, 0.75]);
    assert_eq!(set.len(), 2);

    assert!(matches!(
        Vs01::<_, Exact>::try_new([0.1_f64, 0.2, 0.7]),
        Err(Vs01Error::SumMismatch)
    ));
    assert!(matches!(
        Vs01::<_, Exact>::try_new([0.1_f64, 0.9]),
        Err(Vs01Error::SumMismatch)
    ));
}

#[test]
fn rounded_sum_is_left_to_right_in_native_precision() {
    assert_eq!(
        Vs01::<_, Rounded>::new([0.25_f64, 0.75]).values(),
        &[0.25, 0.75]
    );
    let rounded = Vs01::<_, Rounded>::try_new([0.1_f32, 0.2, 0.7]).unwrap();
    assert_eq!(rounded.values(), &[0.1, 0.2, 0.7]);
    assert!(matches!(
        Vs01::<_, Exact>::try_new([1.0_f64, f64::from_bits(1)]),
        Err(Vs01Error::SumMismatch)
    ));
    assert!(Vs01::<_, Rounded>::try_new([1.0_f64, f64::from_bits(1)]).is_ok());
    assert_eq!(
        Vs01::<_, Rounded>::try_new([0.1_f64, 0.9])
            .unwrap()
            .values(),
        &[0.1, 0.9]
    );
}

#[test]
fn approximate_sum_checks_exact_total_against_explicit_tolerance() {
    assert_eq!(
        Vs01::<_, Approx>::new([0.25_f64, 0.75], 0.0)
            .policy()
            .tolerance(),
        0.0
    );
    let values = [0.1_f64, 0.2, 0.7];
    let checked = Vs01::<_, Approx>::try_new(values, 1e-15).unwrap();
    assert_eq!(checked.policy().tolerance(), 1e-15);
    assert!(matches!(
        Vs01::<_, Approx>::try_new(values, 0.0),
        Err(Vs01Error::SumMismatch)
    ));
    assert!(matches!(
        Vs01::<_, Approx>::try_new(values, f64::NAN),
        Err(Vs01Error::InvalidTolerance)
    ));
    assert!(matches!(
        Vs01::<_, Approx>::try_new(values, -1.0),
        Err(Vs01Error::InvalidTolerance)
    ));
    assert!(Vs01::<_, Approx>::try_new(values, usize::MAX as f64).is_ok());

    let below_half = f64::from_bits(0.5_f64.to_bits() - 1);
    let boundary = 0.5 - below_half;
    assert!(Vs01::<_, Approx>::try_new([0.5_f64, below_half], boundary).is_ok());
    assert!(matches!(
        Vs01::<_, Approx>::try_new(
            [0.5_f64, below_half],
            f64::from_bits(boundary.to_bits() - 1)
        ),
        Err(Vs01Error::SumMismatch)
    ));
}

#[test]
fn vs01_rejects_empty_and_invalid_elements_for_every_policy() {
    assert!(matches!(
        Vs01::<_, Exact>::try_new([] as [f64; 0]),
        Err(Vs01Error::Empty)
    ));
    assert!(matches!(
        Vs01::<_, Rounded>::try_new([0.5_f64, f64::NAN]),
        Err(Vs01Error::ElementOutOfRange)
    ));
    assert!(matches!(
        Vs01::<_, Approx>::try_new([1.5_f64, -0.5], 1.0),
        Err(Vs01Error::ElementOutOfRange)
    ));
    assert_eq!(
        Vs01::<_, Exact>::new([-0.0_f64, 1.0]).values()[0].to_bits(),
        (-0.0_f64).to_bits()
    );
}

#[test]
fn vs01_accepts_owned_and_read_only_borrowed_storage() {
    let owned = Vs01::<_, Exact>::new(vec![0.25_f64, 0.75]);
    assert_eq!(owned.values(), &[0.25, 0.75]);

    let source = [0.25_f32, 0.75];
    let borrowed = Vs01::<_, Exact>::new(source.iter().copied());
    assert_eq!(borrowed.values(), &source);
}

#[test]
fn vs01_accepts_arbitrary_finite_iterators_and_owns_the_materialized_values() {
    let values = (0..2).map(|index| if index == 0 { 0.25_f64 } else { 0.75 });
    let set = Vs01::<f64, Exact>::try_new(values).unwrap();
    assert_eq!(set.values(), &[0.25, 0.75]);
    let owned = set.into_inner();
    assert_eq!(owned, [0.25, 0.75]);
}

#[test]
fn exact_policy_accepts_generated_dyadic_partitions_and_rejects_a_positive_ulp() {
    let denominator = (1_u64 << 32) as f64;
    let mut seed = 0x9e37_79b9_u64;
    for _ in 0..256 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let numerator = (seed as u32 as u64).max(1);
        let complement = (1_u64 << 32) - numerator;
        let values = [
            numerator as f64 / denominator,
            complement as f64 / denominator,
        ];
        // Independent integer-rational oracle: both values share denominator 2^32.
        assert_eq!(numerator + complement, 1_u64 << 32);
        assert!(Vs01::<_, Exact>::try_new(values).is_ok());

        let perturbed = [values[0], values[1], f64::from_bits(1)];
        assert!(matches!(
            Vs01::<_, Exact>::try_new(perturbed),
            Err(Vs01Error::SumMismatch)
        ));
    }
}

#[test]
fn exact_and_approx_policies_match_an_independent_unbounded_integer_oracle() {
    let mut seed = 0x8f31_0da4_c72b_569e_u64;
    let tolerances = [0.0, f64::from_bits(1), f64::EPSILON, 1e-8, 0.25];

    for exponent in 1..=53 {
        let small = 2.0_f64.powi(-exponent);
        let partition = [small, 1.0 - small];
        let oracle_sum = BigUnsigned::from_f64(partition[0]);
        let mut oracle_sum = oracle_sum;
        oracle_sum.add_assign(&BigUnsigned::from_f64(partition[1]));
        assert_eq!(oracle_sum, BigUnsigned::from_f64(1.0));
        assert!(Vs01::<_, Exact>::try_new(partition).is_ok());
    }

    for case in 0..512 {
        let count = 1 + (case % 7);
        let mut values = Vec::with_capacity(count);
        for _ in 0..count {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let exponent = (seed >> 53) % 1023;
            let fraction = seed & ((1_u64 << 52) - 1);
            let bits = (exponent << 52) | fraction;
            values.push(f64::from_bits(bits));
        }
        // Include subnormal values and values that place terms in distant limbs.
        if case % 4 == 0 {
            values[0] = f64::from_bits(1);
        }
        if case % 8 == 0 {
            values[0] = 0.5;
            values.push(f64::from_bits(0x1));
            values.push(f64::from_bits(1022_u64 << 52));
        }

        let mut exact_sum = BigUnsigned::zero();
        for value in &values {
            exact_sum.add_assign(&BigUnsigned::from_f64(*value));
        }
        let one = BigUnsigned::from_f64(1.0);
        assert_eq!(
            Vs01::<_, Exact>::try_new(values.iter().copied()).is_ok(),
            exact_sum == one,
            "exact policy disagreement in generated case {case}"
        );

        let difference = exact_sum.abs_difference(&one);
        for tolerance in tolerances {
            let within_tolerance = difference <= BigUnsigned::from_f64(tolerance);
            assert_eq!(
                Vs01::<_, Approx>::try_new(values.iter().copied(), tolerance).is_ok(),
                within_tolerance,
                "approx policy disagreement in generated case {case} with tolerance {tolerance}"
            );
        }
    }
}

/// Test-only arbitrary-width integer in units of the f64 minimum subnormal.
/// This intentionally uses a growable limb vector rather than the production
/// fixed-width accumulator.
#[derive(Clone, Debug, Eq, PartialEq)]
struct BigUnsigned(Vec<u64>);

impl BigUnsigned {
    fn zero() -> Self {
        Self(Vec::new())
    }

    fn from_f64(value: f64) -> Self {
        let bits = value.to_bits();
        let exponent = ((bits >> 52) & 0x7ff) as usize;
        let fraction = bits & ((1_u64 << 52) - 1);
        let (significand, shift) = if exponent == 0 {
            (fraction, 0)
        } else {
            ((1_u64 << 52) | fraction, exponent - 1)
        };
        let mut result = Self::zero();
        result.add_shifted(significand, shift);
        result
    }

    fn add_shifted(&mut self, significand: u64, shift: usize) {
        let word = shift / 64;
        let offset = shift % 64;
        let expanded = (significand as u128) << offset;
        self.add_word(word, expanded as u64);
        self.add_word(word + 1, (expanded >> 64) as u64);
    }

    fn add_word(&mut self, mut index: usize, mut value: u64) {
        while value != 0 {
            while self.0.len() <= index {
                self.0.push(0);
            }
            let (sum, carry) = self.0[index].overflowing_add(value);
            self.0[index] = sum;
            value = u64::from(carry);
            index += 1;
        }
    }

    fn add_assign(&mut self, other: &Self) {
        for (index, word) in other.0.iter().copied().enumerate() {
            self.add_word(index, word);
        }
    }

    fn abs_difference(&self, other: &Self) -> Self {
        let (larger, smaller) = if self >= other {
            (self, other)
        } else {
            (other, self)
        };
        let mut result = Vec::with_capacity(larger.0.len().max(smaller.0.len()));
        let mut borrow = false;
        for index in 0..larger.0.len().max(smaller.0.len()) {
            let left = larger.0.get(index).copied().unwrap_or(0);
            let right = smaller.0.get(index).copied().unwrap_or(0);
            let (partial, borrow_a) = left.overflowing_sub(right);
            let (difference, borrow_b) = partial.overflowing_sub(u64::from(borrow));
            result.push(difference);
            borrow = borrow_a || borrow_b;
        }
        debug_assert!(!borrow);
        while result.last() == Some(&0) {
            result.pop();
        }
        Self(result)
    }
}

impl Ord for BigUnsigned {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let left_len = self
            .0
            .iter()
            .rposition(|word| *word != 0)
            .map_or(0, |i| i + 1);
        let right_len = other
            .0
            .iter()
            .rposition(|word| *word != 0)
            .map_or(0, |i| i + 1);
        left_len.cmp(&right_len).then_with(|| {
            (0..left_len)
                .rev()
                .map(|i| self.0[i])
                .cmp((0..right_len).rev().map(|i| other.0[i]))
        })
    }
}

impl PartialOrd for BigUnsigned {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
