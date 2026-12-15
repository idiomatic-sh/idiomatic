//! Construct the worker's `annotation_evaluation` reader.
use super::item::AnnotationEvaluationItem;
use crate::domain::annotation_evaluation::interface::AnnotationEvaluationServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::types::IndexedFile;
use ryo_language::{AnnotationEvaluation, FillItem, Instruments, TreeLookup};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    lookup: impl TreeLookup,
    spelling: impl NameBatchServicePort,
    instruments: I,
    evaluations: impl AnnotationEvaluationServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<
    Instruments = I,
    Relation = AnnotationEvaluation,
    File<'a> = IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    AnnotationEvaluationItem::new(lookup, spelling, instruments, evaluations)
}
