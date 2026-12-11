use score_set::traits::{Intent, Measure, Score};
use score_set::{Metric, V01, Weighted};
use std::cell::Cell;

struct PortionedValue {
    numerator: usize,
    denominator: usize,
}

struct Proportion;
impl Measure<str> for Proportion {
    type Output = PortionedValue;

    fn measure(&self, context: &str) -> Self::Output {
        PortionedValue {
            numerator: context
                .bytes()
                .filter(|byte| byte.is_ascii_lowercase())
                .count(),
            denominator: context.len().max(1),
        }
    }
}

struct LowercasePreference;
impl Intent for LowercasePreference {
    type Input = PortionedValue;

    fn evaluate(&self, value: Self::Input) -> V01 {
        V01::new(value.numerator as f64 / value.denominator as f64)
    }
}

#[test]
fn metric_type_checks_the_measurement_intent_boundary() {
    let metric = Metric::new(Proportion, LowercasePreference);
    assert_eq!(core::mem::size_of_val(metric.measure()), 0);
    assert_eq!(core::mem::size_of_val(metric.intent()), 0);
    assert_eq!(metric.score("abc").value(), 1.0);
    assert!((metric.score("Abc!").value() - 0.5).abs() < f64::EPSILON);
}

struct FixedScore(V01);
impl<C: ?Sized> Score<C> for FixedScore {
    fn score(&self, _: &C) -> V01 {
        self.0
    }
}

#[test]
fn weighted_wraps_any_score_and_preserves_the_unit_interval() {
    let inner = FixedScore(V01::new(0.8));
    let weighted = Weighted::new(inner, V01::new(0.25));
    assert_eq!(weighted.inner().0.value(), 0.8);
    assert_eq!(weighted.weight().value(), 0.25);
    assert_eq!(weighted.score("ignored").value(), 0.2);
    assert!((0.0..=1.0).contains(&weighted.score("ignored").value()));
}

#[test]
fn weighted_handles_unit_endpoints_and_floating_point_edges() {
    let smallest_subnormal = f64::from_bits(1);
    let next_below_one = f64::from_bits(1.0_f64.to_bits() - 1);

    for (weight, score) in [
        (0.0, 0.0),
        (0.0, 1.0),
        (1.0, 0.0),
        (1.0, 1.0),
        (-0.0, 1.0),
        (1.0, smallest_subnormal),
        (smallest_subnormal, 0.5),
        (next_below_one, next_below_one),
    ] {
        let value = Weighted::new(FixedScore(V01::new(score)), V01::new(weight))
            .score(&())
            .value();
        assert_eq!(value.to_bits(), (weight * score).to_bits());
        assert!((0.0..=1.0).contains(&value));
    }
}

#[test]
fn weighted_is_closed_over_deterministic_random_unit_values() {
    let mut random = 0x9e37_79b9_7f4a_7c15_u64;
    for _ in 0..2048 {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let weight = ((random >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64));

        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let score = ((random >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64));

        let result = Weighted::new(FixedScore(V01::new(score)), V01::new(weight))
            .score(&())
            .value();
        assert_eq!(result.to_bits(), (weight * score).to_bits());
        assert!((0.0..=1.0).contains(&result));
    }
}

#[test]
fn nested_weighted_composition_scales_recursively() {
    let score = Weighted::new(
        Weighted::new(FixedScore(V01::new(0.8)), V01::new(0.5)),
        V01::new(0.25),
    );
    assert_eq!(score.score(&()).value(), 0.1);
}

struct OwnedMeasurement(String);

struct CountedMeasure {
    calls: std::rc::Rc<Cell<usize>>,
}

impl Measure<()> for CountedMeasure {
    type Output = OwnedMeasurement;

    fn measure(&self, _: &()) -> Self::Output {
        self.calls.set(self.calls.get() + 1);
        OwnedMeasurement(String::from("moved result"))
    }
}

struct CountedIntent {
    calls: std::rc::Rc<Cell<usize>>,
}

impl Intent for CountedIntent {
    type Input = OwnedMeasurement;

    fn evaluate(&self, value: Self::Input) -> V01 {
        self.calls.set(self.calls.get() + 1);
        V01::new(value.0.len() as f64 / 20.0)
    }
}

#[test]
fn non_copy_measurement_output_moves_once_into_non_send_sync_intent() {
    let measure_calls = std::rc::Rc::new(Cell::new(0));
    let intent_calls = std::rc::Rc::new(Cell::new(0));
    let metric = Metric::new(
        CountedMeasure {
            calls: std::rc::Rc::clone(&measure_calls),
        },
        CountedIntent {
            calls: std::rc::Rc::clone(&intent_calls),
        },
    );

    assert_eq!(metric.score(&()).value(), 0.6);
    assert_eq!(measure_calls.get(), 1);
    assert_eq!(intent_calls.get(), 1);
}

#[test]
fn metric_and_weighted_scores_are_valid_stage_outputs() {
    let metric = Weighted::new(Metric::new(Proportion, LowercasePreference), V01::new(0.5));
    let evaluator = score_set::static_evaluator!(|text: &String| metric.score(text));
    assert_eq!(
        evaluator
            .cursor(String::from("lower"))
            .next()
            .map(f64::from),
        Some(0.5)
    );
}
