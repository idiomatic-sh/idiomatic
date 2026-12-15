//! Construct the node fields component for one worker.

use ryo_language::Instruments;
/// Compose field projections shared by the module and embedded annotation walkers.
pub(crate) fn new<I>(
    instruments: I,
) -> impl crate::domain::node_fields::interface::NodeFields + Send + Sync
where
    I: Instruments,
{
    crate::domain::node_fields::service::NodeFieldsService::new(
        instruments.clone(),
        crate::domain::expression_fields::service::ExpressionFieldsService::new(instruments),
    )
}
