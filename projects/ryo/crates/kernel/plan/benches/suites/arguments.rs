//! The repeated columns must resolve to the same call as the single final value.
use crate::fixtures::PackInput;
use crate::suites::expansion as packs;
use crate::suites::operators::OperatorCallsReplay;
use ryo_plan::expansion::interface::ExpansionServicePort;
use ryo_plan::expansion::types::ExpandedPack;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// The repeated columns must resolve to the same call as the single final value.
pub(crate) struct CallArgumentsReplay;

impl<X: ExpansionServicePort + 'static> ReplayCase<RecordingKit, X> for CallArgumentsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.call-arguments");
    type Prepared = PackInput<X>;
    type Expected = Vec<String>;
    type Output<'a> = ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: X,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        packs::prepare_control(capture, "controls/repeated.ryoql", "PROJECT\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        packs::expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <OperatorCallsReplay as ReplayCase<RecordingKit, X>>::verify(expected, actual, checks);
    }
}
