//! Construct the component behind its contract.
use super::{interface::ReadinessServicePort, service::ReadinessService};
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use std::sync::Arc;
/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<Cat, Op>(catalog: Arc<Cat>, operators: Arc<Op>) -> impl ReadinessServicePort
where
    Cat: Catalog + Send + Sync,
    Op: OperatorCatalog + Send + Sync,
{
    ReadinessService::new(catalog, operators)
}
