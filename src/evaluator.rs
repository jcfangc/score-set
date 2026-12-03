use alloc::{boxed::Box, vec::Vec};
use core::{iter::FusedIterator, marker::PhantomData};

type DynamicStage<'s, C, O> = dyn Fn(&C) -> O + Send + Sync + 's;

/// A reusable evaluation plan. Each cursor borrows the shared stage storage.
pub struct Evaluator<S> {
    stages: S,
}

impl<S> Evaluator<S> {
    /// Starts a lazy cursor over `context`.
    pub fn cursor<C, O>(&self, context: C) -> EvaluatorCursor<'_, S, C, O>
    where
        S: StageStorage<C, O>,
    {
        EvaluatorCursor {
            stages: &self.stages,
            context,
            stage_num: 0,
            marker: PhantomData,
        }
    }
}

/// Constructs the storage value emitted by `static_evaluator!`.
#[doc(hidden)]
pub fn from_static<S>(stages: S) -> Evaluator<S> {
    Evaluator { stages }
}

impl Evaluator<()> {
    /// Creates an empty dynamically dispatched evaluator.
    ///
    /// Stages require `Send + Sync`, but Context and Output do not:
    ///
    /// ```compile_fail
    /// use score_set::Evaluator;
    /// use std::rc::Rc;
    /// let capture = Rc::new(());
    /// let stage = move |_: &()| assert_eq!(Rc::strong_count(&capture), 1);
    /// let _ = Evaluator::new_dynamic::<(), ()>().stage(stage);
    /// ```
    pub fn new_dynamic<'s, C, O>() -> Evaluator<Vec<Box<DynamicStage<'s, C, O>>>>
    where
        O: 's,
    {
        Evaluator { stages: Vec::new() }
    }
}

impl<'s, C, O: 's> Evaluator<Vec<Box<DynamicStage<'s, C, O>>>> {
    /// Adds a dynamic stage, consuming and returning this evaluator.
    ///
    /// The evaluator cannot be extended while an `EvaluatorCursor` borrows it:
    ///
    /// ```compile_fail
    /// use score_set::Evaluator;
    /// let evaluator = Evaluator::new_dynamic::<usize, usize>()
    ///     .stage(|context: &usize| *context);
    /// let cursor = evaluator.cursor(0);
    /// let _evaluator = evaluator.stage(|context: &usize| *context + 1);
    /// drop(cursor);
    /// ```
    pub fn stage<G>(mut self, stage: G) -> Self
    where
        G: Fn(&C) -> O + Send + Sync + 's,
    {
        self.stages.push(Box::new(stage));
        self
    }
}

/// One independent lazy evaluation with constant-size framework state.
pub struct EvaluatorCursor<'a, S, C, O> {
    stages: &'a S,
    context: C,
    stage_num: usize,
    marker: PhantomData<fn() -> O>,
}

impl<S, C, O> EvaluatorCursor<'_, S, C, O> {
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

/// Internal dispatch contract used by the evaluator and generated static plans.
///
/// Implementations must keep `len()` stable for the lifetime of a cursor and
/// accept every index smaller than that length. This hidden contract allows
/// generated code in downstream crates to participate in dispatch.
#[doc(hidden)]
#[allow(clippy::len_without_is_empty)]
pub trait StageStorage<C, O> {
    fn len(&self) -> usize;
    fn call_at(&self, index: usize, context: &C) -> O;
}

impl<C, O> StageStorage<C, O> for () {
    fn len(&self) -> usize {
        0
    }

    fn call_at(&self, _: usize, _: &C) -> O {
        unreachable!("empty evaluator has no stages")
    }
}

impl<C, O> StageStorage<C, O> for Vec<Box<dyn Fn(&C) -> O + Send + Sync + '_>> {
    fn len(&self) -> usize {
        Vec::len(self)
    }

    #[inline]
    fn call_at(&self, index: usize, context: &C) -> O {
        (self[index])(context)
    }
}
