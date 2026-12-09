use score_set::{V01, V01Error, Vs01, Vs01Error};

#[test]
fn v01_is_transparent_and_validates_converted_f64_values() {
    assert_eq!(std::mem::size_of::<V01>(), std::mem::size_of::<f64>());
    assert_eq!(std::mem::align_of::<V01>(), std::mem::align_of::<f64>());
    for value in [0.0_f64, -0.0, f64::from_bits(1), 0.5, 1.0] {
        assert_eq!(
            V01::try_new(value).unwrap().into_inner().to_bits(),
            value.to_bits()
        );
    }
    for value in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -f64::MIN_POSITIVE,
        1.000_000_000_000_000_2,
    ] {
        assert_eq!(V01::try_new(value), Err(V01Error));
    }
    assert_eq!(V01::new(0.5_f32).value(), 0.5);
    assert_eq!(V01::new(0.5_f32).value(), 0.5);
    let converted: f64 = V01::new(1.0).into();
    assert_eq!(converted, 1.0);
}

struct Custom(f32);
impl From<Custom> for f64 {
    fn from(value: Custom) -> Self {
        value.0 as f64
    }
}

#[test]
fn vs01_accepts_converting_and_borrowed_iterators_without_changing_values() {
    let items = [Custom(0.25), Custom(0.75)];
    let set = Vs01::try_new(items, 0.0).unwrap();
    assert_eq!(set.values(), &[0.25, 0.75]);
    assert_eq!(set.tolerance(), 0.0);
    assert_eq!(set.len(), 2);
    assert!(!set.is_empty());

    let source = [0.2_f64, 0.3, 0.5];
    let borrowed = Vs01::new(source.iter().copied(), 1e-15);
    assert_eq!(borrowed.values(), source);
    assert_eq!(borrowed.into_inner(), source);
}

#[test]
fn vs01_checks_nonempty_range_sum_and_tolerance_contracts() {
    assert!(matches!(
        Vs01::try_new([] as [f64; 0], 0.0),
        Err(Vs01Error::Empty)
    ));
    assert!(matches!(
        Vs01::try_new([0.5], 0.49),
        Err(Vs01Error::SumMismatch)
    ));
    assert!(matches!(
        Vs01::try_new([1.5, -0.5], 1.0),
        Err(Vs01Error::ElementOutOfRange)
    ));
    assert!(matches!(
        Vs01::try_new([f64::NAN, 1.0], 1.0),
        Err(Vs01Error::ElementOutOfRange)
    ));
    assert!(Vs01::try_new([1.0, f64::from_bits(1)], 0.0).is_ok());
    assert!(matches!(
        Vs01::try_new([0.75, 0.5], 0.0),
        Err(Vs01Error::SumMismatch)
    ));
    assert!(matches!(
        Vs01::try_new([0.4, 0.6], f64::NAN),
        Err(Vs01Error::InvalidTolerance)
    ));
    assert!(matches!(
        Vs01::try_new([0.4, 0.6], f64::INFINITY),
        Err(Vs01Error::InvalidTolerance)
    ));
    assert!(matches!(
        Vs01::try_new([0.4, 0.6], -f64::EPSILON),
        Err(Vs01Error::InvalidTolerance)
    ));

    let below_one = f64::from_bits(1.0_f64.to_bits() - 1);
    let delta = 1.0 - below_one;
    assert!(Vs01::try_new([0.5, below_one - 0.5], delta).is_ok());
    assert!(matches!(
        Vs01::try_new([0.5, below_one - 0.5], 0.0),
        Err(Vs01Error::SumMismatch)
    ));
}

#[test]
fn vs01_uses_left_to_right_f64_sum_and_never_exposes_mutation() {
    let accepted = Vs01::new([0.1_f64, 0.2, 0.7], 1e-15);
    assert_eq!(accepted.values(), &[0.1, 0.2, 0.7]);
    assert_eq!(accepted.into_iter().collect::<Vec<_>>(), [0.1, 0.2, 0.7]);

    let half_ulp = f64::EPSILON / 2.0;
    assert!(Vs01::try_new([1.0, half_ulp, half_ulp], 0.0).is_ok());
    assert!(matches!(
        Vs01::try_new([half_ulp, half_ulp, 1.0], 0.0),
        Err(Vs01Error::SumMismatch)
    ));
}

struct CountedValue<'a> {
    value: f64,
    conversions: &'a std::cell::Cell<usize>,
}

impl From<CountedValue<'_>> for f64 {
    fn from(value: CountedValue<'_>) -> Self {
        value.conversions.set(value.conversions.get() + 1);
        value.value
    }
}

#[test]
fn vs01_validates_in_one_pass_and_short_circuits() {
    use std::cell::Cell;

    let reads = Cell::new(0);
    let conversions = Cell::new(0);
    let invalid_tolerance_input = std::iter::from_fn(|| {
        reads.set(reads.get() + 1);
        Some(CountedValue {
            value: 1.0,
            conversions: &conversions,
        })
    });
    assert!(matches!(
        Vs01::try_new(invalid_tolerance_input, f64::NAN),
        Err(Vs01Error::InvalidTolerance)
    ));
    assert_eq!((reads.get(), conversions.get()), (0, 0));

    reads.set(0);
    let first_invalid = std::iter::from_fn(|| {
        let index = reads.get();
        reads.set(index + 1);
        assert_eq!(
            index, 0,
            "the iterator must stop after the first invalid value"
        );
        Some(CountedValue {
            value: -1.0,
            conversions: &conversions,
        })
    });
    assert!(matches!(
        Vs01::try_new(first_invalid, 0.0),
        Err(Vs01Error::ElementOutOfRange)
    ));
    assert_eq!((reads.get(), conversions.get()), (1, 1));

    reads.set(0);
    conversions.set(0);
    let middle_invalid = std::iter::from_fn(|| {
        let index = reads.get();
        reads.set(index + 1);
        match index {
            0 => Some(CountedValue {
                value: 0.25,
                conversions: &conversions,
            }),
            1 => Some(CountedValue {
                value: 0.5,
                conversions: &conversions,
            }),
            2 => Some(CountedValue {
                value: 1.5,
                conversions: &conversions,
            }),
            _ => panic!("iteration continued after the invalid middle element"),
        }
    });
    assert!(matches!(
        Vs01::try_new(middle_invalid, 0.0),
        Err(Vs01Error::ElementOutOfRange)
    ));
    assert_eq!((reads.get(), conversions.get()), (3, 3));

    reads.set(0);
    conversions.set(0);
    let values = [0.25, 0.25, 0.5];
    let unknown_length = std::iter::from_fn(|| {
        let index = reads.get();
        reads.set(index + 1);
        values.get(index).copied().map(|value| CountedValue {
            value,
            conversions: &conversions,
        })
    });
    let set = Vs01::try_new(unknown_length, 0.0).unwrap();
    assert_eq!(set.values(), values);
    assert_eq!((reads.get(), conversions.get()), (4, 3));
}

#[test]
fn vs01_random_multidimensional_distributions_preserve_converted_bits() {
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn unit(&mut self) -> f64 {
            ((self.next() >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64))
        }
    }

    let mut rng = Rng(0xd1b5_4a32_d192_ed03);
    assert!(Vs01::try_new([1.0], 0.0).is_ok());
    assert!(Vs01::try_new([0.0, 1.0, 0.0], 0.0).is_ok());
    assert!(matches!(
        Vs01::try_new([0.0, 0.0, 0.0], 0.99),
        Err(Vs01Error::SumMismatch)
    ));
    for dimension in [1, 2, 3, 8, 63, 64, 65, 128] {
        for _ in 0..16 {
            let mut values = (0..dimension)
                .map(|_| rng.unit() + f64::from_bits(1))
                .collect::<Vec<_>>();
            let total = values.iter().sum::<f64>();
            for value in &mut values {
                *value /= total;
            }
            let set = Vs01::try_new(values.iter().copied(), 1e-12).unwrap();
            assert_eq!(
                set.values().iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                values.iter().map(|x| x.to_bits()).collect::<Vec<_>>()
            );
            assert!(set.values().iter().all(|value| (0.0..=1.0).contains(value)));

            let unnormalized = values.iter().map(|value| value * 0.5).collect::<Vec<_>>();
            let sum = unnormalized.iter().sum::<f64>();
            let exact_tolerance = (sum - 1.0).abs();
            assert!(Vs01::try_new(unnormalized.iter().copied(), exact_tolerance).is_ok());
            if exact_tolerance > 0.0 {
                let stricter = f64::from_bits(exact_tolerance.to_bits() - 1);
                assert!(matches!(
                    Vs01::try_new(unnormalized.iter().copied(), stricter),
                    Err(Vs01Error::SumMismatch)
                ));
            }

            if dimension > 1 {
                let mut invalid = values.clone();
                invalid[dimension / 2] = match rng.next() % 3 {
                    0 => f64::NAN,
                    1 => f64::INFINITY,
                    _ => -f64::from_bits(1),
                };
                assert!(matches!(
                    Vs01::try_new(invalid, 1.0),
                    Err(Vs01Error::ElementOutOfRange)
                ));
            }
        }
    }

    let tiny = f64::from_bits(1);
    let set = Vs01::try_new([1.0, tiny], tiny).unwrap();
    assert_eq!(set.values()[1].to_bits(), tiny.to_bits());
    assert!(Vs01::try_new([1.0, tiny], 0.0).is_ok());
}

#[test]
fn vs01_caps_initial_reservation_without_limiting_collection_length() {
    let oversized_hint = std::iter::repeat_n(-1.0_f64, usize::MAX);
    assert!(matches!(
        Vs01::try_new(oversized_hint, 0.0),
        Err(Vs01Error::ElementOutOfRange)
    ));

    let high_dimension = std::iter::repeat_n(1.0_f64 / 128.0, 128);
    let set = Vs01::try_new(high_dimension, 0.0).unwrap();
    assert_eq!(set.len(), 128);
    assert_eq!(set.values().iter().sum::<f64>(), 1.0);
}
