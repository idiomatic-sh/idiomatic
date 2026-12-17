//! Production catalog and anti-join shared by contract and allocation checks.
use crate::graph;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as _;
use ryo_operators::operator_catalog::types::AntijoinArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::steps::types::StepNumber;

/// Empty key lists make every right-hand row exclude every left-hand row.
pub(crate) fn negative<I>(instruments: I) -> OperatorName
where
    I: Instruments,
{
    let operators = graph::operators(instruments);
    let call = OperatorCall::Antijoin(AntijoinArguments {
        left: StepNumber::from(0_usize),
        right: StepNumber::from(1_usize),
        left_on: Vec::new(),
        right_on: Vec::new(),
    });
    operators.name(&call)
}
