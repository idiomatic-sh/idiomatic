//! Construct a catalog from the caller's operator bindings and observer.
use super::concepts::operator_bindings::interface::OperatorBindingsServicePort;
use super::concepts::operator_selection::interface::OperatorSelectionServicePort;
use super::interface::OperatorCatalogServicePort;
use super::service::OperatorCatalogService;
use instrumentation::Instruments;

/// Use the same selected bindings for schema queries and kernel preparation.
pub fn new<Ops, I>(
    operators: Ops,
    instruments: I,
) -> impl OperatorCatalogServicePort + OperatorSelectionServicePort<Items = Ops>
where
    Ops: OperatorBindingsServicePort,
    I: Instruments,
{
    OperatorCatalogService::new(operators, instruments)
}
