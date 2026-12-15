//! Construct the component behind its contract.
use super::{interface::ReadinessServicePort, service::ReadinessService};
use ryo_operators::completeness::interface::CompletenessServicePort;
use ryo_relations::catalog::interface::Catalog;
use std::sync::Arc;
/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<Cat, Policy>(
    catalog: Arc<Cat>,
    classifier: Arc<Policy>,
) -> impl ReadinessServicePort
where
    Cat: Catalog + Send + Sync,
    Policy: CompletenessServicePort + Send + Sync,
{
    ReadinessService::new(catalog, classifier)
}
