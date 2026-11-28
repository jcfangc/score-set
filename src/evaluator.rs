use alloc::{boxed::Box, vec::Vec};
use core::{iter::FusedIterator, marker::PhantomData};

type BorrowedOutputMarker<'a, O> = PhantomData<(&'a (), fn() -> O)>;
type DynamicStageMarker<'s, C, O, M> = PhantomData<(&'s (), fn(&mut C) -> O, M)>;

/// Entry point for static and runtime-configured evaluator construction.
pub struct EvaluatorBuilder;

impl EvaluatorBuilder {
    /// Starts a no-allocation, statically composed evaluator builder.
    pub fn new_static() -> StaticEvaluatorBuilder<Nil> {
        StaticEvaluatorBuilder { stages: Nil }
    }

    /// Starts a runtime-configured evaluator builder.
    ///
    /// The context and output types are fixed up front so the builder remains
    /// the same type when zero or more stages are appended.
    pub fn new_dynamic<'s, M, C, O>() -> DynamicEvaluatorBuilder<'s, M, C, O>
    where
        M: DynamicMode<C, O>,
        C: 's,
        O: 's,
    {
        DynamicEvaluatorBuilder {
            stages: Vec::new(),
            marker: PhantomData,
        }
    }
}

/// Marker selecting a dynamically dispatched evaluator that is local to a thread.
///
/// A local evaluator does not acquire `Send` through type erasure:
///
/// ```compile_fail
/// use score_set::{EvaluatorBuilder, Local};
/// let evaluator = EvaluatorBuilder::new_dynamic::<Local, (), ()>()
///     .stage(|_: &mut ()| ())
///     .build();
/// fn assert_send<T: Send>(_: T) {}
/// assert_send(evaluator);
/// ```
pub struct Local;

/// Marker selecting a dynamically dispatched evaluator whose stages are thread-safe.
///
/// A `Shared` stage must be both `Send` and `Sync`:
///
/// ```compile_fail
/// use score_set::{EvaluatorBuilder, Shared};
/// use std::rc::Rc;
/// let capture = Rc::new(());
/// let _ = EvaluatorBuilder::new_dynamic::<Shared, (), ()>()
///     .stage(move |_: &mut ()| drop(capture));
/// ```
pub struct Shared;

mod mode_sealed {
    pub trait Sealed {}
    impl Sealed for super::Local {}
    impl Sealed for super::Shared {}
}

/// Thread-safety policy for dynamic stage storage.
#[doc(hidden)]
pub trait DynamicMode<C, O>: mode_sealed::Sealed {
    type Stage<'s>: Fn(&mut C) -> O + 's + ?Sized
    where
        C: 's,
        O: 's;
}
impl<C, O> DynamicMode<C, O> for Local {
    type Stage<'s>
        = dyn Fn(&mut C) -> O + 's
    where
        C: 's,
        O: 's;
}
impl<C, O> DynamicMode<C, O> for Shared {
    type Stage<'s>
        = dyn Fn(&mut C) -> O + Send + Sync + 's
    where
        C: 's,
        O: 's;
}

/// A builder that stores heterogeneous stages in their concrete types.
pub struct StaticEvaluatorBuilder<S> {
    stages: S,
}

impl<S> StaticEvaluatorBuilder<S> {
    /// Adds a stage after all stages already in the builder.
    pub fn stage<C, O, F>(self, stage: F) -> StaticEvaluatorBuilder<Cons<F, S>>
    where
        F: Fn(&mut C) -> O,
        S: StageStorage<C, O>,
    {
        StaticEvaluatorBuilder {
            stages: Cons(stage, self.stages),
        }
    }

    /// Builds a reusable evaluator plan.
    pub fn build<C, O>(self) -> Evaluator<S, C, O>
    where
        S: StageStorage<C, O>,
    {
        Evaluator {
            stages: self.stages,
            marker: PhantomData,
        }
    }
}

/// A builder that stores runtime-selected heterogeneous stages.
pub struct DynamicEvaluatorBuilder<'s, M, C, O>
where
    M: DynamicMode<C, O>,
    C: 's,
    O: 's,
{
    stages: Vec<Box<M::Stage<'s>>>,
    marker: DynamicStageMarker<'s, C, O, M>,
}

impl<'s, C: 's, O: 's> DynamicEvaluatorBuilder<'s, Local, C, O> {
    /// Adds a local stage. The closure may borrow data for `'s`.
    pub fn stage<F>(mut self, stage: F) -> Self
    where
        F: Fn(&mut C) -> O + 's,
    {
        self.stages.push(Box::new(stage));
        self
    }

    /// Builds a reusable dynamic evaluator plan.
    pub fn build(self) -> Evaluator<DynamicStages<'s, C, O, Local>, C, O> {
        Evaluator {
            stages: DynamicStages {
                stages: self.stages,
            },
            marker: PhantomData,
        }
    }
}

impl<'s, C: 's, O: 's> DynamicEvaluatorBuilder<'s, Shared, C, O> {
    /// Adds a thread-safe dynamic stage. The closure may borrow data for `'s`.
    pub fn stage<F>(mut self, stage: F) -> Self
    where
        F: Fn(&mut C) -> O + Send + Sync + 's,
    {
        self.stages.push(Box::new(stage));
        self
    }

    /// Builds a reusable dynamic evaluator plan.
    pub fn build(self) -> Evaluator<DynamicStages<'s, C, O, Shared>, C, O> {
        Evaluator {
            stages: DynamicStages {
                stages: self.stages,
            },
            marker: PhantomData,
        }
    }
}

/// A reusable evaluator plan. Each call to [`Evaluator::iter`] creates an
/// independent execution state and owns the supplied context.
pub struct Evaluator<S, C, O> {
    stages: S,
    marker: PhantomData<fn(&mut C) -> O>,
}

impl<S, C, O> Evaluator<S, C, O>
where
    S: StageStorage<C, O>,
{
    /// Starts a lazy evaluation over `context`.
    pub fn iter(&self, context: C) -> Evaluation<'_, C, O, S::Cursor<'_>> {
        let total = self.stages.stage_count();
        Evaluation {
            cursor: self.stages.cursor(),
            context,
            stage_num: 0,
            total,
            marker: PhantomData,
        }
    }
}

/// One independent, incrementally consumed evaluation.
///
/// A stage panic may leave its context partially modified. The iterator does
/// not promise that continuing after catching such a panic is meaningful.
pub struct Evaluation<'a, C, O, I> {
    cursor: I,
    context: C,
    stage_num: usize,
    total: usize,
    marker: BorrowedOutputMarker<'a, O>,
}

impl<C, O, I> Evaluation<'_, C, O, I> {
    /// Returns the index of the next stage, or the total stage count when exhausted.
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

impl<C, O, I> Iterator for Evaluation<'_, C, O, I>
where
    I: StageCursor<C, O>,
{
    type Item = O;

    fn next(&mut self) -> Option<Self::Item> {
        self.cursor.next(&mut self.context, &mut self.stage_num)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.total - self.stage_num;
        (remaining, Some(remaining))
    }
}

impl<C, O, I> ExactSizeIterator for Evaluation<'_, C, O, I> where I: StageCursor<C, O> {}
impl<C, O, I> FusedIterator for Evaluation<'_, C, O, I> where I: StageCursor<C, O> {}

#[doc(hidden)]
pub trait StageStorage<C, O>: storage_sealed::Sealed {
    type Cursor<'a>: StageCursor<C, O>
    where
        Self: 'a;

    fn cursor(&self) -> Self::Cursor<'_>;
    fn stage_count(&self) -> usize;
}

#[doc(hidden)]
pub trait StageCursor<C, O> {
    fn next(&mut self, context: &mut C, stage_num: &mut usize) -> Option<O>;
}

#[doc(hidden)]
pub struct Nil;
#[doc(hidden)]
pub struct Cons<H, T>(H, T);

#[doc(hidden)]
pub struct EmptyCursor<O>(PhantomData<fn() -> O>);
impl<C, O> StageCursor<C, O> for EmptyCursor<O> {
    fn next(&mut self, _: &mut C, _: &mut usize) -> Option<O> {
        None
    }
}

#[doc(hidden)]
pub struct OnceCursor<'a, F> {
    stage: Option<&'a F>,
}
impl<C, O, F> StageCursor<C, O> for OnceCursor<'_, F>
where
    F: Fn(&mut C) -> O,
{
    fn next(&mut self, context: &mut C, stage_num: &mut usize) -> Option<O> {
        let stage = self.stage.take()?;
        *stage_num += 1;
        Some(stage(context))
    }
}

#[doc(hidden)]
pub struct SequenceCursor<A, B> {
    first: A,
    second: B,
    first_finished: bool,
}
impl<C, O, A, B> StageCursor<C, O> for SequenceCursor<A, B>
where
    A: StageCursor<C, O>,
    B: StageCursor<C, O>,
{
    fn next(&mut self, context: &mut C, stage_num: &mut usize) -> Option<O> {
        if !self.first_finished {
            if let Some(value) = self.first.next(context, stage_num) {
                return Some(value);
            }
            self.first_finished = true;
        }
        self.second.next(context, stage_num)
    }
}

impl<C, O> StageStorage<C, O> for Nil {
    type Cursor<'a> = EmptyCursor<O>;
    fn cursor(&self) -> Self::Cursor<'_> {
        EmptyCursor(PhantomData)
    }
    fn stage_count(&self) -> usize {
        0
    }
}

impl<C, O, H, T> StageStorage<C, O> for Cons<H, T>
where
    H: Fn(&mut C) -> O,
    T: StageStorage<C, O>,
{
    type Cursor<'a>
        = SequenceCursor<T::Cursor<'a>, OnceCursor<'a, H>>
    where
        Self: 'a;
    fn cursor(&self) -> Self::Cursor<'_> {
        SequenceCursor {
            first: self.1.cursor(),
            second: OnceCursor {
                stage: Some(&self.0),
            },
            first_finished: false,
        }
    }
    fn stage_count(&self) -> usize {
        1 + self.1.stage_count()
    }
}

#[doc(hidden)]
pub struct DynamicStages<'s, C, O, M: DynamicMode<C, O>>
where
    C: 's,
    O: 's,
{
    stages: Vec<Box<M::Stage<'s>>>,
}

#[doc(hidden)]
pub struct DynamicCursor<'a, 's, C, O, M: DynamicMode<C, O>>
where
    C: 's,
    O: 's,
{
    stages: &'a [Box<M::Stage<'s>>],
    marker: DynamicStageMarker<'s, C, O, M>,
    index: usize,
}

impl<'s, C: 's, O: 's, M: DynamicMode<C, O>> StageCursor<C, O> for DynamicCursor<'_, 's, C, O, M> {
    fn next(&mut self, context: &mut C, stage_num: &mut usize) -> Option<O> {
        let stage = self.stages.get(self.index)?;
        self.index += 1;
        *stage_num += 1;
        Some(stage(context))
    }
}

impl<'s, C: 's, O: 's, M: DynamicMode<C, O>> StageStorage<C, O> for DynamicStages<'s, C, O, M> {
    type Cursor<'a>
        = DynamicCursor<'a, 's, C, O, M>
    where
        Self: 'a;
    fn cursor(&self) -> Self::Cursor<'_> {
        DynamicCursor {
            stages: &self.stages,
            index: 0,
            marker: PhantomData,
        }
    }
    fn stage_count(&self) -> usize {
        self.stages.len()
    }
}

mod storage_sealed {
    pub trait Sealed {}
    impl Sealed for super::Nil {}
    impl<H, T> Sealed for super::Cons<H, T> {}
    impl<'s, C: 's, O: 's, M: super::DynamicMode<C, O>> Sealed for super::DynamicStages<'s, C, O, M> {}
}
