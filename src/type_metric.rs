use crate::{
    V01,
    traits::{Intent, Measure, Score},
};

/// Combines an objective measurement with an evaluation intent.
///
/// The `Intent::Input` type must exactly match the measure's output:
///
/// ```compile_fail
/// use score_set::traits::{Intent, Measure, Score};
/// use score_set::{Metric, V01};
/// struct MeasureNumber;
/// impl Measure<()> for MeasureNumber {
///     type Output = usize;
///     fn measure(&self, _: &()) -> usize { 1 }
/// }
/// struct PreferText;
/// impl Intent for PreferText {
///     type Input = String;
///     fn evaluate(&self, _: String) -> V01 { V01::new(1.0) }
/// }
/// fn needs_score<S: Score<()>>(_: S) {}
/// needs_score(Metric::new(MeasureNumber, PreferText));
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Metric<M, I> {
    measure: M,
    intent: I,
}

impl<M, I> Metric<M, I> {
    /// Creates a metric from a measurement and its matching intent.
    pub const fn new(measure: M, intent: I) -> Self {
        Self { measure, intent }
    }

    /// Returns the measurement by shared reference.
    pub const fn measure(&self) -> &M {
        &self.measure
    }

    /// Returns the intent by shared reference.
    pub const fn intent(&self) -> &I {
        &self.intent
    }
}

impl<C: ?Sized, M, I> Score<C> for Metric<M, I>
where
    M: Measure<C>,
    I: Intent<Input = M::Output>,
{
    #[inline]
    fn score(&self, context: &C) -> V01 {
        self.intent.evaluate(self.measure.measure(context))
    }
}
