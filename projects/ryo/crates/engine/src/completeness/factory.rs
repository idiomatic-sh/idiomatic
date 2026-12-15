//! Construct the component behind its contract.
use super::service::CompletenessService;
use instrumentation::Instruments;
use ryo_operators::OperatorCatalog;
use ryo_operators::completeness::interface::CompletenessServicePort;

/// Use the injected catalog for classification and readiness.
pub(crate) fn new<Op, I>(
    operators: Op,
    instruments: I,
) -> impl CompletenessServicePort<Operators = Op>
where
    I: Instruments,
    Op: OperatorCatalog,
{
    CompletenessService::new(operators, instruments)
}
