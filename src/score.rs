use crate::V01;

/// Measures an objective value from a Context.
pub trait Measure<C: ?Sized> {
    type Output;

    fn measure(&self, context: &C) -> Self::Output;
}

/// Applies an application's evaluation preference to a measured value.
pub trait Intent {
    type Input;

    fn evaluate(&self, value: Self::Input) -> V01;
}

/// Produces a checked score for a Context.
pub trait Score<C: ?Sized> {
    fn score(&self, context: &C) -> V01;
}

/// Combines an objective measurement with an evaluation intent.
///
/// The `Intent::Input` type must exactly match the measure's output:
///
/// ```compile_fail
/// use score_set::{Intent, Measure, Metric, Score, V01};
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

/// Scales any score by a checked weight in `[0, 1]`.
#[derive(Clone, Copy, Debug)]
pub struct Weighted<S> {
    inner: S,
    weight: V01,
}

impl<S> Weighted<S> {
    /// Creates a weighted score.
    pub const fn new(inner: S, weight: V01) -> Self {
        Self { inner, weight }
    }

    /// Returns the wrapped score by shared reference.
    pub const fn inner(&self) -> &S {
        &self.inner
    }

    /// Returns the validated weight.
    pub const fn weight(&self) -> V01 {
        self.weight
    }
}

impl<C: ?Sized, S: Score<C>> Score<C> for Weighted<S> {
    #[inline]
    fn score(&self, context: &C) -> V01 {
        self.weight.product(self.inner.score(context))
    }
}
