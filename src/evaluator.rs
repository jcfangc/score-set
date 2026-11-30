use alloc::{boxed::Box, vec::Vec};
use core::{iter::FusedIterator, marker::PhantomData};

type LocalStage<'s, C, O> = dyn Fn(&mut C) -> O + 's;
type SharedStage<'s, C, O> = dyn Fn(&mut C) -> O + Send + Sync + 's;
type LocalFamilyStage<'s, F, O> = dyn for<'a> Fn(&mut <F as ContextFamily>::Context<'a>) -> O + 's;
type SharedFamilyStage<'s, F, O> =
    dyn for<'a> Fn(&mut <F as ContextFamily>::Context<'a>) -> O + Send + Sync + 's;

/// A family of context types indexed by the lifetime of data borrowed by an
/// evaluation. Implement this only when a dynamic evaluator must be reused
/// with contexts carrying different input lifetimes.
pub trait ContextFamily {
    /// The context type used for input lifetime `'a`.
    type Context<'a>;
}

/// Constructs runtime-configured evaluators.
pub struct EvaluatorBuilder;

impl EvaluatorBuilder {
    /// Starts a dynamic evaluator for one concrete context type.
    ///
    /// ```compile_fail
    /// use score_set::EvaluatorBuilder;
    /// use std::rc::Rc;
    /// let capture = Rc::new(());
    /// let evaluator = EvaluatorBuilder::new_dynamic_local::<(), ()>()
    ///     .stage(move |_: &mut ()| assert_eq!(Rc::strong_count(&capture), 1))
    ///     .build();
    /// fn assert_send<T: Send>(_: T) {}
    /// assert_send(evaluator);
    /// ```
    pub fn new_dynamic_local<'s, C, O>() -> DynamicEvaluatorBuilder<'s, LocalStage<'s, C, O>>
    where
        O: 's,
    {
        DynamicEvaluatorBuilder::new()
    }

    /// Starts a dynamic evaluator whose stages may be shared between threads.
    ///
    /// ```compile_fail
    /// use score_set::EvaluatorBuilder;
    /// use std::rc::Rc;
    /// let capture = Rc::new(());
    /// let stage = move |_: &mut ()| assert_eq!(Rc::strong_count(&capture), 1);
    /// fn assert_fn<F: Fn(&mut ())>(_: &F) {}
    /// assert_fn(&stage);
    /// let _ = EvaluatorBuilder::new_dynamic_shared::<(), ()>().stage(stage);
    /// ```
    pub fn new_dynamic_shared<'s, C, O>() -> DynamicEvaluatorBuilder<'s, SharedStage<'s, C, O>>
    where
        O: 's,
    {
        DynamicEvaluatorBuilder::new()
    }

    /// Starts a local dynamic evaluator reusable across context input lifetimes.
    pub fn new_dynamic_local_family<'s, F, O>() -> DynamicLocalFamilyEvaluatorBuilder<'s, F, O>
    where
        F: ContextFamily + 's,
        O: 's,
    {
        DynamicLocalFamilyEvaluatorBuilder::<'s, F, O>::new()
    }

    /// Starts a shared dynamic evaluator reusable across context input lifetimes.
    pub fn new_dynamic_shared_family<'s, F, O>() -> DynamicSharedFamilyEvaluatorBuilder<'s, F, O>
    where
        F: ContextFamily + 's,
        O: 's,
    {
        DynamicSharedFamilyEvaluatorBuilder::<'s, F, O>::new()
    }
}

/// A reusable evaluator plan. Each evaluation borrows the shared stage storage.
pub struct Evaluator<S> {
    stages: S,
}

impl<S> Evaluator<S> {
    /// Creates a statically dispatched evaluator from a tuple of stage closures.
    ///
    /// The tuple can contain up to 64 heterogeneous `Fn(&mut C) -> O` stages.
    /// Context and output types are inferred when [`Evaluator::iter`] is called.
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

/// Stores runtime-selected stages behind the requested closure trait object.
pub struct DynamicEvaluatorBuilder<'s, Stage: ?Sized> {
    stages: Vec<Box<Stage>>,
    marker: PhantomData<&'s ()>,
}

impl<'s, Stage: ?Sized> DynamicEvaluatorBuilder<'s, Stage> {
    fn new() -> Self {
        Self {
            stages: Vec::new(),
            marker: PhantomData,
        }
    }
}

impl<'s, C, O> DynamicEvaluatorBuilder<'s, LocalStage<'s, C, O>>
where
    O: 's,
{
    /// Adds a stage. The closure may borrow configuration for `'s`.
    pub fn stage<G>(mut self, stage: G) -> Self
    where
        G: Fn(&mut C) -> O + 's,
    {
        self.stages.push(Box::new(stage));
        self
    }

    /// Builds the reusable runtime-configured evaluator.
    pub fn build(self) -> Evaluator<DynamicStages<'s, LocalStage<'s, C, O>>> {
        Evaluator {
            stages: DynamicStages {
                stages: self.stages,
                marker: PhantomData,
            },
        }
    }
}

impl<'s, C, O> DynamicEvaluatorBuilder<'s, SharedStage<'s, C, O>>
where
    O: 's,
{
    /// Adds a thread-safe stage. The closure may borrow configuration for `'s`.
    pub fn stage<G>(mut self, stage: G) -> Self
    where
        G: Fn(&mut C) -> O + Send + Sync + 's,
    {
        self.stages.push(Box::new(stage));
        self
    }

    /// Builds the reusable runtime-configured evaluator.
    pub fn build(self) -> Evaluator<DynamicStages<'s, SharedStage<'s, C, O>>> {
        Evaluator {
            stages: DynamicStages {
                stages: self.stages,
                marker: PhantomData,
            },
        }
    }
}

/// Builder for a local dynamic plan whose context type varies by input lifetime.
pub struct DynamicLocalFamilyEvaluatorBuilder<'s, F: ContextFamily + 's, O: 's> {
    stages: Vec<Box<LocalFamilyStage<'s, F, O>>>,
}

impl<'s, F: ContextFamily + 's, O: 's> DynamicLocalFamilyEvaluatorBuilder<'s, F, O> {
    fn new() -> Self {
        Self { stages: Vec::new() }
    }

    /// Adds a stage that accepts every context lifetime in the family.
    pub fn stage<G>(mut self, stage: G) -> Self
    where
        G: for<'a> Fn(&mut F::Context<'a>) -> O + 's,
    {
        self.stages.push(Box::new(stage));
        self
    }

    /// Builds the reusable runtime-configured evaluator.
    pub fn build(self) -> Evaluator<DynamicFamilyStages<'s, F, O, LocalFamilyStage<'s, F, O>>> {
        Evaluator {
            stages: DynamicFamilyStages {
                stages: self.stages,
                lifetime: PhantomData,
                types: PhantomData,
            },
        }
    }
}

/// Builder for a shared dynamic plan whose context type varies by input lifetime.
pub struct DynamicSharedFamilyEvaluatorBuilder<'s, F: ContextFamily + 's, O: 's> {
    stages: Vec<Box<SharedFamilyStage<'s, F, O>>>,
}

impl<'s, F: ContextFamily + 's, O: 's> DynamicSharedFamilyEvaluatorBuilder<'s, F, O> {
    fn new() -> Self {
        Self { stages: Vec::new() }
    }

    /// Adds a thread-safe stage that accepts every context lifetime in the family.
    pub fn stage<G>(mut self, stage: G) -> Self
    where
        G: for<'a> Fn(&mut F::Context<'a>) -> O + Send + Sync + 's,
    {
        self.stages.push(Box::new(stage));
        self
    }

    /// Builds the reusable runtime-configured evaluator.
    pub fn build(self) -> Evaluator<DynamicFamilyStages<'s, F, O, SharedFamilyStage<'s, F, O>>> {
        Evaluator {
            stages: DynamicFamilyStages {
                stages: self.stages,
                lifetime: PhantomData,
                types: PhantomData,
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
    fn next(&mut self) -> Option<Self::Item> {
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

/// Operations shared by tuple, ordinary dynamic, and family dynamic storage.
#[doc(hidden)]
pub trait StageStorage<C, O>: storage_sealed::Sealed {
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

#[doc(hidden)]
pub struct DynamicStages<'s, Stage: ?Sized> {
    stages: Vec<Box<Stage>>,
    marker: PhantomData<&'s ()>,
}

impl<'s, Stage: ?Sized> storage_sealed::Sealed for DynamicStages<'s, Stage> {}

impl<'s, C, O, Stage: ?Sized> StageStorage<C, O> for DynamicStages<'s, Stage>
where
    Stage: Fn(&mut C) -> O + 's,
    O: 's,
{
    fn len(&self) -> usize {
        self.stages.len()
    }

    #[inline]
    fn call_at(&self, index: usize, context: &mut C) -> O {
        (self.stages[index])(context)
    }
}

#[doc(hidden)]
pub struct DynamicFamilyStages<'s, F, O, Stage: ?Sized> {
    stages: Vec<Box<Stage>>,
    lifetime: PhantomData<&'s ()>,
    types: PhantomData<fn(F) -> O>,
}

impl<'s, F: ContextFamily, O, Stage: ?Sized> storage_sealed::Sealed
    for DynamicFamilyStages<'s, F, O, Stage>
{
}

impl<'s, 'input, F, O, Stage: ?Sized> StageStorage<F::Context<'input>, O>
    for DynamicFamilyStages<'s, F, O, Stage>
where
    F: ContextFamily + 's,
    O: 's,
    Stage: for<'a> Fn(&mut F::Context<'a>) -> O + 's,
{
    fn len(&self) -> usize {
        self.stages.len()
    }

    #[inline]
    fn call_at(&self, index: usize, context: &mut F::Context<'input>) -> O {
        (self.stages[index])(context)
    }
}

macro_rules! impl_static_tuple {
    ($len:literal; $($index:tt: $stage:ident),+ $(,)?) => {
        impl<$($stage),+> storage_sealed::Sealed for ($($stage,)+) {}

        impl<C, Output, $($stage),+> StageStorage<C, Output> for ($($stage,)+)
        where
            $($stage: Fn(&mut C) -> Output,)+
        {
            #[inline]
            fn len(&self) -> usize { $len }

            #[inline]
            fn call_at(&self, index: usize, context: &mut C) -> Output {
                match index {
                    $($index => (self.$index)(context),)+
                    _ => unreachable!("stage index checked by Evaluation"),
                }
            }
        }
    };
}

impl_static_tuple!(1; 0: A);
impl_static_tuple!(2; 0: A, 1: B);
impl_static_tuple!(3; 0: A, 1: B, 2: C0);
impl_static_tuple!(4; 0: A, 1: B, 2: C0, 3: D);
impl_static_tuple!(5; 0: A, 1: B, 2: C0, 3: D, 4: E);
impl_static_tuple!(6; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0);
impl_static_tuple!(7; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G);
impl_static_tuple!(8; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H);
impl_static_tuple!(9; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I);
impl_static_tuple!(10; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J);
impl_static_tuple!(11; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K);
impl_static_tuple!(12; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L);
impl_static_tuple!(13; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M);
impl_static_tuple!(14; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N);
impl_static_tuple!(15; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O);
impl_static_tuple!(16; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P);
impl_static_tuple!(17; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q);
impl_static_tuple!(18; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R);
impl_static_tuple!(19; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S);
impl_static_tuple!(20; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T);
impl_static_tuple!(21; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U);
impl_static_tuple!(22; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V);
impl_static_tuple!(23; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W);
impl_static_tuple!(24; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X);
impl_static_tuple!(25; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y);
impl_static_tuple!(26; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z);
impl_static_tuple!(27; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0);
impl_static_tuple!(28; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0);
impl_static_tuple!(29; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1);
impl_static_tuple!(30; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0);
impl_static_tuple!(31; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0);
impl_static_tuple!(32; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1);
impl_static_tuple!(33; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0);
impl_static_tuple!(34; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0);
impl_static_tuple!(35; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0);
impl_static_tuple!(36; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0);
impl_static_tuple!(37; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0);
impl_static_tuple!(38; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0);
impl_static_tuple!(39; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0);
impl_static_tuple!(40; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0);
impl_static_tuple!(41; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0);
impl_static_tuple!(42; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0);
impl_static_tuple!(43; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0);
impl_static_tuple!(44; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0);
impl_static_tuple!(45; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0);
impl_static_tuple!(46; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0);
impl_static_tuple!(47; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0);
impl_static_tuple!(48; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0);
impl_static_tuple!(49; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0);
impl_static_tuple!(50; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0);
impl_static_tuple!(51; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0);
impl_static_tuple!(52; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0);
impl_static_tuple!(53; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0, 52: A1);
impl_static_tuple!(54; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0, 52: A1, 53: B1);
impl_static_tuple!(55; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0, 52: A1, 53: B1, 54: C2);
impl_static_tuple!(56; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0, 52: A1, 53: B1, 54: C2, 55: D2);
impl_static_tuple!(57; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0, 52: A1, 53: B1, 54: C2, 55: D2, 56: E2);
impl_static_tuple!(58; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0, 52: A1, 53: B1, 54: C2, 55: D2, 56: E2, 57: F2);
impl_static_tuple!(59; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0, 52: A1, 53: B1, 54: C2, 55: D2, 56: E2, 57: F2, 58: G2);
impl_static_tuple!(60; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0, 52: A1, 53: B1, 54: C2, 55: D2, 56: E2, 57: F2, 58: G2, 59: H2);
impl_static_tuple!(61; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0, 52: A1, 53: B1, 54: C2, 55: D2, 56: E2, 57: F2, 58: G2, 59: H2, 60: I2);
impl_static_tuple!(62; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0, 52: A1, 53: B1, 54: C2, 55: D2, 56: E2, 57: F2, 58: G2, 59: H2, 60: I2, 61: J2);
impl_static_tuple!(63; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0, 52: A1, 53: B1, 54: C2, 55: D2, 56: E2, 57: F2, 58: G2, 59: H2, 60: I2, 61: J2, 62: K2);
impl_static_tuple!(64; 0: A, 1: B, 2: C0, 3: D, 4: E, 5: F0, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L, 12: M, 13: N, 14: O, 15: P, 16: Q, 17: R, 18: S, 19: T, 20: U, 21: V, 22: W, 23: X, 24: Y, 25: Z, 26: A0, 27: B0, 28: C1, 29: D0, 30: E0, 31: F1, 32: G0, 33: H0, 34: I0, 35: J0, 36: K0, 37: L0, 38: M0, 39: N0, 40: O0, 41: P0, 42: Q0, 43: R0, 44: S0, 45: T0, 46: U0, 47: V0, 48: W0, 49: X0, 50: Y0, 51: Z0, 52: A1, 53: B1, 54: C2, 55: D2, 56: E2, 57: F2, 58: G2, 59: H2, 60: I2, 61: J2, 62: K2, 63: L2);

mod storage_sealed {
    pub trait Sealed {}
}

impl storage_sealed::Sealed for () {}
