//! Construct the worker's `annotation_evaluation` reader.
use super::item::AnnotationEvaluationItem;
use crate::domain::annotation_evaluation::interface::AnnotationEvaluationServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::AnnotationEvaluation;
use ryo_language::Instruments;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    nodes: impl NodeServicePort + Send + Sync + 'static,
    lookup: impl TreeLookup,
    spelling: impl NameBatchServicePort,
    instruments: I,
    evaluations: impl AnnotationEvaluationServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = AnnotationEvaluation,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    AnnotationEvaluationItem::new(nodes, lookup, spelling, instruments, evaluations)
}
