//! Assemble the selected expression writer into the node projection.
use super::interface::NodeFieldsServicePort;
use super::service::NodeFieldsService;
use crate::domain::expression_fields::interface::ExpressionFieldsServicePort;
use ryo_language::Instruments;

/// Share one typed projection between module and embedded annotation walks.
pub(crate) fn new(
    instruments: impl Instruments,
    expressions: impl ExpressionFieldsServicePort + Clone + Send + Sync + 'static,
) -> impl NodeFieldsServicePort + Clone + Send + Sync + 'static {
    NodeFieldsService::new(instruments, expressions)
}
