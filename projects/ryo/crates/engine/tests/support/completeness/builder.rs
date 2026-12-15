//! Production catalog and anti-join shared by contract and allocation checks.
use crate::subject::completeness::types::CompletenessInputs;
use instrumentation::Instruments;
use ryo_operators::{
    AntijoinArguments, OperatorCall, OperatorCatalog as _, OperatorCatalogService, OperatorItems,
    OperatorName, StepNumber,
};

/// Empty key lists make every right-hand row exclude every left-hand row.
pub(crate) fn negative<I>(instruments: I) -> (CompletenessInputs<I>, OperatorName)
where
    I: Instruments,
{
    let operators = OperatorCatalogService::new(OperatorItems::all(), instruments.clone());
    let inputs = CompletenessInputs { instruments };
    let call = OperatorCall::Antijoin(AntijoinArguments {
        left: StepNumber::from(0_usize),
        right: StepNumber::from(1_usize),
        left_on: Vec::new(),
        right_on: Vec::new(),
    });
    (inputs, operators.name(&call))
}
