use crate::traits::StageStorage;
use alloc::{boxed::Box, vec::Vec};
mod type_evaluator_cursor;

pub use type_evaluator_cursor::EvaluatorCursor;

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
        EvaluatorCursor::new(&self.stages, context)
    }
}

impl Evaluator<()> {
    /// Constructs static stage storage emitted by `static_evaluator!`.
    #[doc(hidden)]
    pub fn from_static<S>(stages: S) -> Evaluator<S> {
        Evaluator { stages }
    }

    /// Creates a dynamically dispatched evaluator from pre-boxed stages.
    ///
    /// Each stage must implement `Send + Sync`; Context and Output are not
    /// otherwise restricted. Higher-ranked trait objects can be used to let a
    /// single plan accept contexts containing different input lifetimes.
    ///
    /// A stage that captures non-thread-safe state is rejected:
    ///
    /// ```compile_fail
    /// use score_set::Evaluator;
    /// use std::rc::Rc;
    ///
    /// let capture = Rc::new(());
    /// let stages = vec![Box::new(move |_: &()| {
    ///     Rc::strong_count(&capture);
    /// })];
    /// let _ = Evaluator::from_dynamic(stages);
    /// ```
    pub fn from_dynamic<F>(stages: Vec<Box<F>>) -> Evaluator<Vec<Box<F>>>
    where
        F: Send + Sync + ?Sized,
    {
        Evaluator { stages }
    }
}

impl<C, O> StageStorage<C, O> for () {
    fn len(&self) -> usize {
        0
    }

    fn call_at(&self, _: usize, _: &C) -> O {
        unreachable!("empty evaluator has no stages")
    }
}

impl<C, O, F> StageStorage<C, O> for Vec<Box<F>>
where
    F: Fn(&C) -> O + Send + Sync + ?Sized,
{
    fn len(&self) -> usize {
        Vec::len(self)
    }

    #[inline]
    fn call_at(&self, index: usize, context: &C) -> O {
        (self[index])(context)
    }
}
