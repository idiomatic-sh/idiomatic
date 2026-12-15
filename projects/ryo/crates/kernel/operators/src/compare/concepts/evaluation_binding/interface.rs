//! Bind the active file to a worker before evaluating its rows.
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;

/// Each scan borrows the same selection and recording policy for its full lifetime.
pub(crate) trait EvaluationBindingServicePort {
    /// Construct a scoped evaluator over this worker's active file.
    fn evaluation<'a>(
        &'a self,
        words: &'a mut impl ScalarWordsServicePort,
    ) -> impl ScalarEvaluationServicePort + 'a;
}
