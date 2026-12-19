//! Check the policy in a captured single-request run and verify its full joined answer.
use super::cross_file;
use super::cross_file::{CrossFileReplay, CrossFileSetup};
use crate::corpus;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// Time the one policy check while retaining the cross-file oracle.
pub(crate) struct RuleBudgetReplay;

impl RuleBudgetReplay {
    /// Give the budget the same recorder as its coordinator.
    pub(crate) fn bind(kit: &RecordingKit) -> impl CrossFileSetup<ComponentKit> + use<> {
        cross_file::cross_file_workers(kit.at_point("cross_file.budget.check"))
    }
}

impl<Setup> ReplayCase<RecordingKit, Setup> for RuleBudgetReplay
where
    Setup: CrossFileSetup<ComponentKit>,
{
    const OPERATION: OperationId = OperationId::new("engine.cross_file.budget.check");
    type Prepared = <CrossFileReplay<1> as ReplayCase<ComponentKit, Setup>>::Prepared;
    type Expected = <CrossFileReplay<1> as ReplayCase<ComponentKit, Setup>>::Expected;
    type Output<'a>
        = <CrossFileReplay<1> as ReplayCase<ComponentKit, Setup>>::Output<'a>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: Setup,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        corpus::check_ops(
            capture,
            <Self as ReplayCase<RecordingKit, Setup>>::OPERATION,
            1,
        )?;
        <CrossFileReplay<1> as ReplayCase<ComponentKit, Setup>>::prepare(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <CrossFileReplay<1> as ReplayCase<ComponentKit, Setup>>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <CrossFileReplay<1> as ReplayCase<ComponentKit, Setup>>::verify(expected, actual, checks);
    }
}
