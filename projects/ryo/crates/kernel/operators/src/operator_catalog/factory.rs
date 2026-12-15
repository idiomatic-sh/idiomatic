//! Construct a catalog from the caller's operator bindings and observer.
use super::collections::operators::interface::{OperatorBindings, OperatorSelection};
use super::interface::OperatorCatalogServicePort;
use super::service::OperatorCatalogService;
use super::types::OperatorCall;
use instrumentation::Instruments;

/// Use the same selected bindings for schema queries and kernel preparation.
pub fn new<Ops, I>(
    operators: Ops,
    instruments: I,
) -> impl OperatorCatalogServicePort + OperatorSelection<Items = Ops>
where
    Ops: OperatorBindings<OperatorCall>,
    I: Instruments,
{
    OperatorCatalogService::new(operators, instruments)
}
