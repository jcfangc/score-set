use alloc::{boxed::Box, vec::Vec};
use core::{iter::FusedIterator, marker::PhantomData};

type DynamicStageMarker<'s, F, O, M> = PhantomData<(&'s (), fn() -> (F, O, M))>;

/// A family of context types indexed by the lifetime of data borrowed by an
/// evaluation. Implement this when one dynamic evaluator must accept contexts
/// whose borrowed fields have different lifetimes.
pub trait ContextFamily {
    /// The concrete context type used for input lifetime `'a`.
    type Context<'a>;
}

/// Context family for a single concrete context type without lifetime
/// parameters. Use `Owned<C>` with [`EvaluatorBuilder::new_dynamic`].
pub struct Owned<C>(PhantomData<fn() -> C>);

impl<C> ContextFamily for Owned<C> {
    type Context<'a> = C;
}

/// Entry point for static and runtime-configured evaluator construction.
pub struct EvaluatorBuilder;

impl EvaluatorBuilder {
    /// Starts a no-allocation, statically composed evaluator builder.
    pub fn new_static() -> StaticEvaluatorBuilder<()> {
        StaticEvaluatorBuilder { stages: () }
    }

    /// Starts a runtime-configured evaluator builder.
    ///
    /// The context and output types are fixed up front so the builder remains
    /// the same type when zero or more stages are appended.
    pub fn new_dynamic<'s, M, F, O>() -> DynamicEvaluatorBuilder<'s, M, F, O>
    where
        M: DynamicMode<F, O>,
        F: ContextFamily + 's,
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
/// use score_set::{EvaluatorBuilder, Local, Owned};
/// let evaluator = EvaluatorBuilder::new_dynamic::<Local, Owned<()>, ()>()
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
/// use score_set::{EvaluatorBuilder, Owned, Shared};
/// use std::rc::Rc;
/// let capture = Rc::new(());
/// let stage = move |_: &mut ()| assert_eq!(Rc::strong_count(&capture), 1);
/// fn assert_fn<F: Fn(&mut ())>(_: &F) {}
/// assert_fn(&stage);
/// let _ = EvaluatorBuilder::new_dynamic::<Shared, Owned<()>, ()>().stage(stage);
/// ```
pub struct Shared;

mod mode_sealed {
    pub trait Sealed {}
    impl Sealed for super::Local {}
    impl Sealed for super::Shared {}
}

/// Thread-safety policy for dynamic stage storage.
#[doc(hidden)]
pub trait DynamicMode<F, O>: mode_sealed::Sealed
where
    F: ContextFamily,
{
    type Stage<'s>: for<'input> Fn(&mut F::Context<'input>) -> O + 's + ?Sized
    where
        F: 's,
        O: 's;
}
impl<F: ContextFamily, O> DynamicMode<F, O> for Local {
    type Stage<'s>
        = dyn for<'input> Fn(&mut F::Context<'input>) -> O + 's
    where
        F: 's,
        O: 's;
}
impl<F: ContextFamily, O> DynamicMode<F, O> for Shared {
    type Stage<'s>
        = dyn for<'input> Fn(&mut F::Context<'input>) -> O + Send + Sync + 's
    where
        F: 's,
        O: 's;
}

/// A builder that stores heterogeneous stages in their concrete tuple fields.
/// Generated tuple support currently covers up to 64 stages.
pub struct StaticEvaluatorBuilder<S> {
    stages: S,
}

impl<S> StaticEvaluatorBuilder<S> {
    /// Appends a stage after all stages already in the builder.
    pub fn stage<F>(self, stage: F) -> StaticEvaluatorBuilder<<S as Append<F>>::Output>
    where
        S: Append<F>,
    {
        StaticEvaluatorBuilder {
            stages: self.stages.append(stage),
        }
    }

    /// Builds a reusable evaluator plan.
    pub fn build(self) -> Evaluator<S> {
        Evaluator {
            stages: self.stages,
        }
    }
}

/// Appends one value to a statically sized tuple.
#[doc(hidden)]
pub trait Append<T> {
    type Output;
    fn append(self, value: T) -> Self::Output;
}

impl<T> Append<T> for () {
    type Output = (T,);
    fn append(self, value: T) -> Self::Output {
        (value,)
    }
}

macro_rules! impl_static_tuple {
    ($len:literal; $($index:tt: $stage:ident),+ $(,)?) => {
        impl<$($stage),+> storage_sealed::Sealed for ($($stage,)+) {}

        impl<$($stage,)+ New> Append<New> for ($($stage,)+) {
            type Output = ($($stage,)+ New,);
            fn append(self, value: New) -> Self::Output {
                ($(self.$index,)+ value,)
            }
        }

        impl<C, O, $($stage),+> StageStorage<C, O> for ($($stage,)+)
        where
            $($stage: Fn(&mut C) -> O,)+
        {
            #[inline]
            fn len(&self) -> usize { $len }

            #[inline]
            fn call_at(&self, index: usize, context: &mut C) -> O {
                match index {
                    $($index => (self.$index)(context),)+
                    _ => unreachable!("stage index checked by Evaluation"),
                }
            }
        }
    };
}

/// A reusable evaluator plan. Stage storage is shared by every execution.
pub struct Evaluator<S> {
    stages: S,
}

impl<S> Evaluator<S> {
    /// Starts a lazy evaluation over `context`.
    ///
    /// Context and output constraints are inferred from the stages and this
    /// invocation, so static plans can be reused with distinct borrow lifetimes.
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

/// One independent execution with constant-size framework state.
///
/// A stage panic may leave its context partially modified. The stage index is
/// advanced before calling user code, so its progress metadata remains
/// consistent if a caller catches that panic; the semantic validity of
/// continuing is the caller's responsibility.
pub struct Evaluation<'a, S, C, O> {
    stages: &'a S,
    context: C,
    stage_num: usize,
    marker: PhantomData<fn() -> O>,
}

impl<S, C, O> Evaluation<'_, S, C, O> {
    /// Returns the index of the next stage, or the stage count when exhausted.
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

/// Private, sealed operations shared by tuple and runtime stage storage.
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

/// Dynamic stage storage shared by all evaluations over one plan.
#[doc(hidden)]
pub struct DynamicStages<'s, F, O, M: DynamicMode<F, O>>
where
    F: ContextFamily + 's,
    O: 's,
{
    stages: Vec<Box<M::Stage<'s>>>,
}

impl<'s, 'input, F, O, M> StageStorage<F::Context<'input>, O> for DynamicStages<'s, F, O, M>
where
    F: ContextFamily + 's,
    O: 's,
    M: DynamicMode<F, O>,
{
    fn len(&self) -> usize {
        self.stages.len()
    }

    #[inline]
    fn call_at(&self, index: usize, context: &mut F::Context<'input>) -> O {
        (self.stages[index])(context)
    }
}

/// A builder that stores runtime-selected heterogeneous stages.
pub struct DynamicEvaluatorBuilder<'s, M, F, O>
where
    M: DynamicMode<F, O>,
    F: ContextFamily + 's,
    O: 's,
{
    stages: Vec<Box<M::Stage<'s>>>,
    marker: DynamicStageMarker<'s, F, O, M>,
}

impl<'s, F: ContextFamily + 's, O: 's> DynamicEvaluatorBuilder<'s, Local, F, O> {
    /// Adds a local stage. The closure may borrow data for `'s`.
    pub fn stage<G>(mut self, stage: G) -> Self
    where
        G: for<'input> Fn(&mut F::Context<'input>) -> O + 's,
    {
        self.stages.push(Box::new(stage));
        self
    }

    /// Builds a reusable dynamic evaluator plan.
    pub fn build(self) -> Evaluator<DynamicStages<'s, F, O, Local>> {
        Evaluator {
            stages: DynamicStages {
                stages: self.stages,
            },
        }
    }
}

impl<'s, F: ContextFamily + 's, O: 's> DynamicEvaluatorBuilder<'s, Shared, F, O> {
    /// Adds a thread-safe dynamic stage. The closure may borrow data for `'s`.
    pub fn stage<G>(mut self, stage: G) -> Self
    where
        G: for<'input> Fn(&mut F::Context<'input>) -> O + Send + Sync + 's,
    {
        self.stages.push(Box::new(stage));
        self
    }

    /// Builds a reusable dynamic evaluator plan.
    pub fn build(self) -> Evaluator<DynamicStages<'s, F, O, Shared>> {
        Evaluator {
            stages: DynamicStages {
                stages: self.stages,
            },
        }
    }
}

impl<'s, F: ContextFamily + 's, O: 's, M> storage_sealed::Sealed for DynamicStages<'s, F, O, M> where
    M: DynamicMode<F, O>
{
}

mod storage_sealed {
    pub trait Sealed {}
    impl Sealed for () {}
}

impl_static_tuple!(1; 0: S0);
impl_static_tuple!(2; 0: S0, 1: S1);
impl_static_tuple!(3; 0: S0, 1: S1, 2: S2);
impl_static_tuple!(4; 0: S0, 1: S1, 2: S2, 3: S3);
impl_static_tuple!(5; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4);
impl_static_tuple!(6; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5);
impl_static_tuple!(7; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6);
impl_static_tuple!(8; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7);
impl_static_tuple!(9; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8);
impl_static_tuple!(10; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9);
impl_static_tuple!(11; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10);
impl_static_tuple!(12; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11);
impl_static_tuple!(13; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12);
impl_static_tuple!(14; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13);
impl_static_tuple!(15; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14);
impl_static_tuple!(16; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15);
impl_static_tuple!(17; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16);
impl_static_tuple!(18; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17);
impl_static_tuple!(19; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18);
impl_static_tuple!(20; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19);
impl_static_tuple!(21; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20);
impl_static_tuple!(22; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21);
impl_static_tuple!(23; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22);
impl_static_tuple!(24; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23);
impl_static_tuple!(25; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24);
impl_static_tuple!(26; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25);
impl_static_tuple!(27; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26);
impl_static_tuple!(28; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27);
impl_static_tuple!(29; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28);
impl_static_tuple!(30; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29);
impl_static_tuple!(31; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30);
impl_static_tuple!(32; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31);
impl_static_tuple!(33; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32);
impl_static_tuple!(34; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33);
impl_static_tuple!(35; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34);
impl_static_tuple!(36; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35);
impl_static_tuple!(37; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36);
impl_static_tuple!(38; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37);
impl_static_tuple!(39; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38);
impl_static_tuple!(40; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39);
impl_static_tuple!(41; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40);
impl_static_tuple!(42; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41);
impl_static_tuple!(43; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42);
impl_static_tuple!(44; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43);
impl_static_tuple!(45; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44);
impl_static_tuple!(46; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45);
impl_static_tuple!(47; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46);
impl_static_tuple!(48; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47);
impl_static_tuple!(49; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48);
impl_static_tuple!(50; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49);
impl_static_tuple!(51; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50);
impl_static_tuple!(52; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51);
impl_static_tuple!(53; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51, 52: S52);
impl_static_tuple!(54; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51, 52: S52, 53: S53);
impl_static_tuple!(55; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51, 52: S52, 53: S53, 54: S54);
impl_static_tuple!(56; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51, 52: S52, 53: S53, 54: S54, 55: S55);
impl_static_tuple!(57; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51, 52: S52, 53: S53, 54: S54, 55: S55, 56: S56);
impl_static_tuple!(58; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51, 52: S52, 53: S53, 54: S54, 55: S55, 56: S56, 57: S57);
impl_static_tuple!(59; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51, 52: S52, 53: S53, 54: S54, 55: S55, 56: S56, 57: S57, 58: S58);
impl_static_tuple!(60; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51, 52: S52, 53: S53, 54: S54, 55: S55, 56: S56, 57: S57, 58: S58, 59: S59);
impl_static_tuple!(61; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51, 52: S52, 53: S53, 54: S54, 55: S55, 56: S56, 57: S57, 58: S58, 59: S59, 60: S60);
impl_static_tuple!(62; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51, 52: S52, 53: S53, 54: S54, 55: S55, 56: S56, 57: S57, 58: S58, 59: S59, 60: S60, 61: S61);
impl_static_tuple!(63; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51, 52: S52, 53: S53, 54: S54, 55: S55, 56: S56, 57: S57, 58: S58, 59: S59, 60: S60, 61: S61, 62: S62);
impl_static_tuple!(64; 0: S0, 1: S1, 2: S2, 3: S3, 4: S4, 5: S5, 6: S6, 7: S7, 8: S8, 9: S9, 10: S10, 11: S11, 12: S12, 13: S13, 14: S14, 15: S15, 16: S16, 17: S17, 18: S18, 19: S19, 20: S20, 21: S21, 22: S22, 23: S23, 24: S24, 25: S25, 26: S26, 27: S27, 28: S28, 29: S29, 30: S30, 31: S31, 32: S32, 33: S33, 34: S34, 35: S35, 36: S36, 37: S37, 38: S38, 39: S39, 40: S40, 41: S41, 42: S42, 43: S43, 44: S44, 45: S45, 46: S46, 47: S47, 48: S48, 49: S49, 50: S50, 51: S51, 52: S52, 53: S53, 54: S54, 55: S55, 56: S56, 57: S57, 58: S58, 59: S59, 60: S60, 61: S61, 62: S62, 63: S63);
