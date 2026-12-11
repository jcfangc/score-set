use crate::traits::StageStorage;
use core::{iter::FusedIterator, marker::PhantomData};

/// One independent lazy evaluation with constant-size framework state.
pub struct EvaluatorCursor<'a, S, C, O> {
    stages: &'a S,
    context: C,
    stage_num: usize,
    marker: PhantomData<fn() -> O>,
}

impl<'a, S, C, O> EvaluatorCursor<'a, S, C, O> {
    pub(super) fn new(stages: &'a S, context: C) -> Self {
        Self {
            stages,
            context,
            stage_num: 0,
            marker: PhantomData,
        }
    }

    /// Returns the next stage index, or the stage count when exhausted.
    pub fn stage_num(&self) -> usize {
        self.stage_num
    }

    /// Returns this cursor's Context through a shared reference.
    ///
    /// The shared reference follows Rust's borrowing rules but does not
    /// prevent interior mutability in `C`.
    pub fn context(&self) -> &C {
        &self.context
    }

    /// Consumes the cursor and returns its Context.
    pub fn into_context(self) -> C {
        self.context
    }
}

impl<S, C, O> Iterator for EvaluatorCursor<'_, S, C, O>
where
    S: StageStorage<C, O>,
{
    type Item = O;

    #[inline]
    fn next(&mut self) -> Option<O> {
        let index = self.stage_num;
        if index >= self.stages.len() {
            return None;
        }
        self.stage_num += 1;
        Some(self.stages.call_at(index, &self.context))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.stages.len() - self.stage_num;
        (remaining, Some(remaining))
    }
}

impl<S, C, O> ExactSizeIterator for EvaluatorCursor<'_, S, C, O> where S: StageStorage<C, O> {}
impl<S, C, O> FusedIterator for EvaluatorCursor<'_, S, C, O> where S: StageStorage<C, O> {}
