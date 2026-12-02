use alloc::{boxed::Box, vec::Vec};
use core::{iter::FusedIterator, marker::PhantomData};

type DynamicStage<'s, C, O> = dyn Fn(&mut C) -> O + Send + Sync + 's;

/// A reusable evaluator plan. Each evaluation borrows the shared stage storage.
pub struct Evaluator<S> {
    stages: S,
}

impl<S> Evaluator<S> {
    /// Creates a statically dispatched evaluator. Prefer the `static_evaluator!`
    /// macro for heterogeneous stages.
    #[doc(hidden)]
    pub fn new_static(stages: S) -> Self {
        Self { stages }
    }

    /// Starts a lazy evaluation over `context`.
    pub fn iter<C, O>(&self, context: C) -> Evaluation<'_, S, C, O>
    where
        S: StageStorage<C, O>,
    {
        Evaluation {
            stages: &self.stages,
            context,
            stage_num: 0,
            marker: PhantomData,
        }
    }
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
    /// let stage = move |_: &mut ()| assert_eq!(Rc::strong_count(&capture), 1);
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
    /// The evaluator cannot be extended while an Evaluation borrows it:
    ///
    /// ```compile_fail
    /// use score_set::Evaluator;
    /// let evaluator = Evaluator::new_dynamic::<usize, usize>()
    ///     .stage(|context: &mut usize| *context);
    /// let evaluation = evaluator.iter(0);
    /// let _evaluator = evaluator.stage(|context: &mut usize| *context + 1);
    /// drop(evaluation);
    /// ```
    pub fn stage<G>(mut self, stage: G) -> Self
    where
        G: Fn(&mut C) -> O + Send + Sync + 's,
    {
        self.stages.push(Box::new(stage));
        self
    }
}

/// One independent evaluation with constant-size framework state.
pub struct Evaluation<'a, S, C, O> {
    stages: &'a S,
    context: C,
    stage_num: usize,
    marker: PhantomData<fn() -> O>,
}

impl<S, C, O> Evaluation<'_, S, C, O> {
    /// Returns the next stage index, or the stage count when exhausted.
    pub fn stage_num(&self) -> usize {
        self.stage_num
    }
    /// Returns the context for this evaluation.
    pub fn context(&self) -> &C {
        &self.context
    }
    /// Returns mutable access to the context between stage executions.
    pub fn context_mut(&mut self) -> &mut C {
        &mut self.context
    }
    /// Consumes the evaluation and returns its context.
    pub fn into_context(self) -> C {
        self.context
    }
}

impl<S, C, O> Iterator for Evaluation<'_, S, C, O>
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
        Some(self.stages.call_at(index, &mut self.context))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.stages.len() - self.stage_num;
        (remaining, Some(remaining))
    }
}

impl<S, C, O> ExactSizeIterator for Evaluation<'_, S, C, O> where S: StageStorage<C, O> {}
impl<S, C, O> FusedIterator for Evaluation<'_, S, C, O> where S: StageStorage<C, O> {}

/// Internal dispatch contract used by the evaluator and generated static plans.
///
/// Implementations must keep `len()` stable for the lifetime of an `Evaluation`
/// and must accept every index smaller than that length. This hidden contract
/// exists so generated code in downstream crates can participate in dispatch.
#[doc(hidden)]
#[allow(clippy::len_without_is_empty)]
pub trait StageStorage<C, O> {
    fn len(&self) -> usize;
    fn call_at(&self, index: usize, context: &mut C) -> O;
}

impl<C, O> StageStorage<C, O> for () {
    fn len(&self) -> usize {
        0
    }
    fn call_at(&self, _: usize, _: &mut C) -> O {
        unreachable!("empty evaluator has no stages")
    }
}

impl<C, O> StageStorage<C, O> for Vec<Box<dyn Fn(&mut C) -> O + Send + Sync + '_>> {
    fn len(&self) -> usize {
        Vec::len(self)
    }
    #[inline]
    fn call_at(&self, index: usize, context: &mut C) -> O {
        (self[index])(context)
    }
}
