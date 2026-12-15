//! Assemble the selected expression writer into the node projection.

/// Share one typed projection between module and embedded annotation walks.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    expressions: impl crate::domain::expression_fields::interface::ExpressionFieldsServicePort
    + Send
    + Sync
    + 'static,
) -> impl super::interface::NodeFieldsServicePort + Send + Sync + 'static {
    super::service::NodeFieldsService::new(instruments, expressions)
}
