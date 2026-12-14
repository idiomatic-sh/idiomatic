//! Construct the worker's `annotation_evaluation` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    instruments: I,
    evaluations: impl crate::domain::annotation_evaluation::interface::AnnotationEvaluationServicePort
    + Send
    + Sync
    + 'static,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::AnnotationEvaluation,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::AnnotationEvaluationItem::new(instruments, evaluations)
}
