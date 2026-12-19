//! Bind the active file to a worker before evaluating its rows.
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;

/// Each scan borrows the same selection and recording policy for its full lifetime.
pub trait EvaluationBindingServicePort {
    /// Select a constructor before borrowing the active file.
    fn evaluation<'a, W>(&'a self) -> impl EvaluatorConstructorServicePort<'a, W>
    where
        W: ScalarWordsServicePort + 'a;
}

/// A one-shot constructor that binds a worker to the active file.
pub trait EvaluatorConstructorServicePort<'a, W: 'a>: FnOnce(&'a mut W) -> Self::Worker {
    /// The worker retains the file borrow for this scan.
    type Worker: ScalarEvaluationServicePort + 'a;
}

impl<'a, W: 'a, F, T> EvaluatorConstructorServicePort<'a, W> for F
where
    F: FnOnce(&'a mut W) -> T,
    T: ScalarEvaluationServicePort + 'a,
{
    type Worker = T;
}
