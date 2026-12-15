//! Bind the worker's `annotation_evaluation` service.
use super::interface::AnnotationEvaluationServicePort;
use super::service::AnnotationEvaluationService;
use crate::domain::node::interface::NodeIndexServicePort;
use ryo_language::Instruments;

/// Bind the selected inputs for the lifetime of the reader.
pub(crate) fn new(
    nodes: impl NodeIndexServicePort,
    instruments: impl Instruments,
) -> impl AnnotationEvaluationServicePort {
    AnnotationEvaluationService::new(nodes, instruments)
}
