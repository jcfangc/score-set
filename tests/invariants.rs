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
    assert_eq!(V01::new(0.5_f32).get(), 0.5);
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

    for i in 1..1000 {
        let first = (i as f64) / 2000.0;
        let second = 1.0 - first;
        let set = Vs01::try_new([first, second], f64::EPSILON).unwrap();
        assert_eq!(set.values(), &[first, second]);
        assert!(set.values().iter().all(|value| (0.0..=1.0).contains(value)));
    }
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
