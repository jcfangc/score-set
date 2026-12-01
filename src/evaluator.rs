use alloc::{boxed::Box, vec::Vec};
use core::{iter::FusedIterator, marker::PhantomData};

type DynamicStage<'s, C, O> = dyn Fn(&mut C) -> O + Send + Sync + 's;
type DynamicFamilyStage<'s, F, O> =
    dyn for<'a> Fn(&mut <F as ContextFamily>::Context<'a>) -> O + Send + Sync + 's;

/// A family of contexts indexed by the lifetime of data borrowed by an evaluation.
pub trait ContextFamily {
    /// The context type used for input lifetime `'a`.
    type Context<'a>;
}

/// Constructs runtime-configured evaluators.
pub struct EvaluatorBuilder;

impl EvaluatorBuilder {
    /// Starts a dynamic evaluator for one concrete context type.
    ///
    /// Dynamic stage closures must be `Send + Sync`:
    ///
    /// ```compile_fail
    /// use score_set::EvaluatorBuilder;
    /// use std::rc::Rc;
    /// let capture = Rc::new(());
    /// let stage = move |_: &mut ()| assert_eq!(Rc::strong_count(&capture), 1);
    /// let _ = EvaluatorBuilder::new_dynamic::<(), ()>().stage(stage);
    /// ```
    pub fn new_dynamic<'s, C, O>() -> DynamicEvaluatorBuilder<'s, C, O>
    where
        O: 's,
    {
        DynamicEvaluatorBuilder { stages: Vec::new() }
    }

    /// Starts a dynamic evaluator reusable across context input lifetimes.
    pub fn new_dynamic_family<'s, F, O>() -> DynamicFamilyEvaluatorBuilder<'s, F, O>
    where
        F: ContextFamily + 's,
        O: 's,
    {
        DynamicFamilyEvaluatorBuilder { stages: Vec::new() }
    }
}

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

/// A dynamically configured evaluator whose stages are thread-safe.
pub struct DynamicEvaluatorBuilder<'s, C, O> {
    stages: Vec<Box<DynamicStage<'s, C, O>>>,
}

impl<'s, C, O: 's> DynamicEvaluatorBuilder<'s, C, O> {
    /// Adds a stage that may borrow configuration for `'s`.
    pub fn stage<G>(mut self, stage: G) -> Self
    where
        G: Fn(&mut C) -> O + Send + Sync + 's,
    {
        self.stages.push(Box::new(stage));
        self
    }

    /// Builds the reusable runtime-configured evaluator.
    pub fn build(self) -> Evaluator<Vec<Box<DynamicStage<'s, C, O>>>> {
        Evaluator {
            stages: self.stages,
        }
    }
}

/// A dynamically configured evaluator for a family of context lifetimes.
pub struct DynamicFamilyEvaluatorBuilder<'s, F: ContextFamily, O> {
    stages: Vec<Box<DynamicFamilyStage<'s, F, O>>>,
}

impl<'s, F: ContextFamily + 's, O: 's> DynamicFamilyEvaluatorBuilder<'s, F, O> {
    /// Adds a stage that accepts every context lifetime in the family.
    pub fn stage<G>(mut self, stage: G) -> Self
    where
        G: for<'a> Fn(&mut F::Context<'a>) -> O + Send + Sync + 's,
    {
        self.stages.push(Box::new(stage));
        self
    }

    /// Builds the reusable runtime-configured evaluator.
    pub fn build(self) -> Evaluator<DynamicFamilyStages<'s, F, O>> {
        Evaluator {
            stages: DynamicFamilyStages {
                stages: self.stages,
                family: PhantomData,
            },
        }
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

/// The generated wrapper carries a family marker because `F` only appears in
/// the stage trait object and is otherwise erased from the storage field.
#[doc(hidden)]
pub struct DynamicFamilyStages<'s, F: ContextFamily, O> {
    stages: Vec<Box<DynamicFamilyStage<'s, F, O>>>,
    family: PhantomData<fn() -> F>,
}

impl<'s, 'input, F, O> StageStorage<F::Context<'input>, O> for DynamicFamilyStages<'s, F, O>
where
    F: ContextFamily + 's,
    O: 's,
{
    fn len(&self) -> usize {
        self.stages.len()
    }
    #[inline]
    fn call_at(&self, index: usize, context: &mut F::Context<'input>) -> O {
        (self.stages[index])(context)
    }
}
