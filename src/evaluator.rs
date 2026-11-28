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
    pub fn new_dynamic<M>() -> DynamicBuilderStart<M>
    where
        M: DynamicMode,
    {
        DynamicBuilderStart(PhantomData)
    }
}

/// Marker selecting a dynamically dispatched evaluator that is local to a thread.
pub struct Local;

/// Marker selecting a dynamically dispatched evaluator whose stages are thread-safe.
pub struct Shared;

mod mode_sealed {
    pub trait Sealed {}
    impl Sealed for super::Local {}
    impl Sealed for super::Shared {}
}

/// Thread-safety policy for dynamic stage storage.
#[doc(hidden)]
pub trait DynamicMode: mode_sealed::Sealed {}
impl DynamicMode for Local {}
impl DynamicMode for Shared {}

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
    M: DynamicMode,
{
    stages: Vec<DynStage<O>>,
    marker: DynamicStageMarker<'s, C, O, M>,
}

/// An untyped starting point for selecting a dynamic evaluator mode.
pub struct DynamicBuilderStart<M>(PhantomData<M>);

impl<M: DynamicMode> DynamicBuilderStart<M> {
    /// Builds an empty evaluator when the context and output types are supplied.
    pub fn build<C, O>(self) -> Evaluator<DynamicStages<'static, O, M>, C, O> {
        Evaluator {
            stages: DynamicStages {
                stages: Vec::new(),
                marker: PhantomData,
            },
            marker: PhantomData,
        }
    }
}

impl DynamicBuilderStart<Local> {
    /// Adds the first local stage and infers the evaluator input and output types.
    pub fn stage<'s, C, O, F>(self, stage: F) -> DynamicEvaluatorBuilder<'s, Local, C, O>
    where
        F: Fn(&mut C) -> O + 's,
    {
        DynamicEvaluatorBuilder {
            stages: alloc::vec![DynStage::<O>::new::<C, F>(stage)],
            marker: PhantomData,
        }
    }
}

impl DynamicBuilderStart<Shared> {
    /// Adds the first thread-safe stage and infers the evaluator input and output types.
    pub fn stage<'s, C, O, F>(self, stage: F) -> DynamicEvaluatorBuilder<'s, Shared, C, O>
    where
        F: Fn(&mut C) -> O + Send + Sync + 's,
    {
        DynamicEvaluatorBuilder {
            stages: alloc::vec![DynStage::<O>::new::<C, F>(stage)],
            marker: PhantomData,
        }
    }
}

impl<'s, C, O> DynamicEvaluatorBuilder<'s, Local, C, O> {
    /// Adds a local stage. The closure may borrow data for `'s`.
    pub fn stage<F>(mut self, stage: F) -> Self
    where
        F: Fn(&mut C) -> O + 's,
    {
        self.stages.push(DynStage::<O>::new::<C, F>(stage));
        self
    }

    /// Builds a reusable dynamic evaluator plan.
    pub fn build(self) -> Evaluator<DynamicStages<'s, O, Local>, C, O> {
        Evaluator {
            stages: DynamicStages {
                stages: self.stages,
                marker: PhantomData,
            },
            marker: PhantomData,
        }
    }
}

impl<'s, C, O> DynamicEvaluatorBuilder<'s, Shared, C, O> {
    /// Adds a thread-safe dynamic stage. The closure may borrow data for `'s`.
    pub fn stage<F>(mut self, stage: F) -> Self
    where
        F: Fn(&mut C) -> O + Send + Sync + 's,
    {
        self.stages.push(DynStage::<O>::new::<C, F>(stage));
        self
    }

    /// Builds a reusable dynamic evaluator plan.
    pub fn build(self) -> Evaluator<DynamicStages<'s, O, Shared>, C, O> {
        Evaluator {
            stages: DynamicStages {
                stages: self.stages,
                marker: PhantomData,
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
        let result = self.cursor.next(&mut self.context);
        if result.is_some() {
            self.stage_num += 1;
        }
        result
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
    fn next(&mut self, context: &mut C) -> Option<O>;
}

#[doc(hidden)]
pub struct Nil;
#[doc(hidden)]
pub struct Cons<H, T>(H, T);

#[doc(hidden)]
pub struct EmptyCursor<O>(PhantomData<fn() -> O>);
impl<C, O> StageCursor<C, O> for EmptyCursor<O> {
    fn next(&mut self, _: &mut C) -> Option<O> {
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
    fn next(&mut self, context: &mut C) -> Option<O> {
        self.stage.take().map(|stage| stage(context))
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
    fn next(&mut self, context: &mut C) -> Option<O> {
        if !self.first_finished {
            if let Some(value) = self.first.next(context) {
                return Some(value);
            }
            self.first_finished = true;
        }
        self.second.next(context)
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

struct DynStage<O> {
    data: *mut (),
    call: unsafe fn(*mut (), *mut ()) -> O,
    drop_data: unsafe fn(*mut ()),
}

impl<O> DynStage<O> {
    fn new<C, F>(stage: F) -> Self
    where
        F: Fn(&mut C) -> O,
    {
        unsafe fn call<F, C, O>(data: *mut (), context: *mut ()) -> O
        where
            F: Fn(&mut C) -> O,
        {
            // `data` points to the Box<F> allocated in `new` and is retained
            // until `drop_data` destroys that allocation. The context and
            // pointer originates from a correctly typed mutable reference.
            let context = unsafe { &mut *context.cast::<C>() };
            unsafe { (&*data.cast::<F>())(context) }
        }

        unsafe fn drop_data<F>(data: *mut ()) {
            // This is the unique pointer produced by Box::into_raw in `new`.
            unsafe { drop(Box::from_raw(data.cast::<F>())) };
        }

        Self {
            data: Box::into_raw(Box::new(stage)).cast(),
            call: call::<F, C, O>,
            drop_data: drop_data::<F>,
        }
    }

    unsafe fn call<C>(&self, context: &mut C) -> O {
        // The stage allocation remains live for the lifetime of this entry.
        unsafe { (self.call)(self.data, (context as *mut C).cast()) }
    }
}

impl<O> Drop for DynStage<O> {
    fn drop(&mut self) {
        // `data` is dropped exactly once by its matching monomorphized function.
        unsafe { (self.drop_data)(self.data) }
    }
}

#[doc(hidden)]
pub struct DynamicStages<'s, O, M: DynamicMode> {
    stages: Vec<DynStage<O>>,
    marker: PhantomData<(&'s (), M)>,
}

// Shared storage is built only by `DynamicEvaluatorBuilder<Shared>`, whose
// stage method requires every erased closure to be both Send and Sync.
unsafe impl<'s, O> Send for DynamicStages<'s, O, Shared> {}
unsafe impl<'s, O> Sync for DynamicStages<'s, O, Shared> {}

#[doc(hidden)]
pub struct DynamicCursor<'a, 's, C, O, M: DynamicMode> {
    stages: &'a [DynStage<O>],
    marker: DynamicStageMarker<'s, C, O, M>,
    index: usize,
}

// A Shared cursor only holds immutable references to stages created from
// `Send + Sync` closures, so moving its cursor between threads is safe.
unsafe impl<'a, 's, C, O> Send for DynamicCursor<'a, 's, C, O, Shared> {}

impl<C, O, M: DynamicMode> StageCursor<C, O> for DynamicCursor<'_, '_, C, O, M> {
    fn next(&mut self, context: &mut C) -> Option<O> {
        let stage = self.stages.get(self.index)?;
        self.index += 1;
        Some(unsafe { stage.call::<C>(context) })
    }
}

impl<'s, C, O, M: DynamicMode> StageStorage<C, O> for DynamicStages<'s, O, M> {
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
    impl<'s, O, M: super::DynamicMode> Sealed for super::DynamicStages<'s, O, M> {}
}
