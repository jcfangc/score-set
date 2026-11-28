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
    let borrowed = Vs01::<_, Exact>::new(&source[..]);
    assert_eq!(borrowed.values(), &source);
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
