use crate::{V01, traits::Score};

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
