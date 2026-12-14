//! Bind the worker's `annotation_evaluation` service.

use super::interface::AnnotationEvaluationServicePort;
use crate::domain::node::interface::NodeIndexServicePort;

/// Bind the selected inputs for the lifetime of the reader.
pub(crate) fn new(
    nodes: impl NodeIndexServicePort,
    instruments: impl ryo_language::Instruments,
) -> impl AnnotationEvaluationServicePort {
    super::service::AnnotationEvaluationService::new(nodes, instruments)
}
