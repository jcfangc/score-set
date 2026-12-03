use score_set::{Intent, Measure, Metric, Score, V01, Weighted};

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
    assert_eq!(metric.score("abc").get(), 1.0);
    assert!((metric.score("Abc!").get() - 0.5).abs() < f64::EPSILON);
}

struct FixedScore(V01);
impl Score<str> for FixedScore {
    fn score(&self, _: &str) -> V01 {
        self.0
    }
}

#[test]
fn weighted_wraps_any_score_and_preserves_the_unit_interval() {
    let inner = FixedScore(V01::new(0.8));
    let weighted = Weighted::new(inner, V01::new(0.25));
    assert_eq!(weighted.score("ignored").get(), 0.2);
    assert!((0.0..=1.0).contains(&weighted.score("ignored").get()));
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
