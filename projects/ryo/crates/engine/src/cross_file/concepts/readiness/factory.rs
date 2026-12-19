//! Construct the component behind its contract.
use super::{interface::ReadinessServicePort, service::ReadinessService};
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use std::ops::Deref;
/// Bind the operator metadata and recorder.
pub fn new<C, A, I, Cat, Op>(catalog: C, operators: A, instruments: I) -> impl ReadinessServicePort
where
    C: Deref<Target = Cat> + Send + Sync,
    A: Deref<Target = Op> + Send + Sync,
    Cat: Catalog,
    Op: OperatorCatalog,
    I: Instruments,
{
    ReadinessService::new(catalog, operators, instruments)
}
