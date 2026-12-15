//! Production catalog and anti-join shared by contract and allocation checks.
use crate::subject::completeness::types::CompletenessInputs;
use instrumentation::Instruments;
use ryo_operators::{
    AntijoinArguments, OperatorCall, OperatorCatalog, OperatorCatalogService, OperatorItems,
    StepNumber,
};

/// Empty key lists make every right-hand row exclude every left-hand row.
pub(crate) fn negative<I>(
    instruments: I,
) -> (
    CompletenessInputs<impl OperatorCatalog + Send + Sync, I>,
    OperatorCall,
)
where
    I: Instruments,
{
    let inputs = CompletenessInputs {
        operators: OperatorCatalogService::new(OperatorItems::all(), instruments.clone()),
        instruments,
    };
    let call = OperatorCall::Antijoin(AntijoinArguments {
        left: StepNumber::from(0_usize),
        right: StepNumber::from(1_usize),
        left_on: Vec::new(),
        right_on: Vec::new(),
    });
    (inputs, call)
}
