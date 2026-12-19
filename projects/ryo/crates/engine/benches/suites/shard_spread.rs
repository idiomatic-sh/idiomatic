//! Interleaved cross-file shard spreading with full joined answer oracle checks.
use super::cross_file;
use super::cross_file::{CrossFileReplay, CrossFileSetup};
use crate::corpus;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// Time cross-file shard spreading while retaining the full cross-file oracle.
pub(crate) struct SpreadReplay;

impl SpreadReplay {
    /// Bind the cross-file coordinator to record the shard spread point.
    pub(crate) fn bind(kit: &RecordingKit) -> impl CrossFileSetup<ComponentKit> + 'static + use<> {
        cross_file::cross_file_workers(kit.at_point("cross_file.spread"))
    }
}

impl<Setup> ReplayCase<RecordingKit, Setup> for SpreadReplay
where
    Setup: CrossFileSetup<ComponentKit> + 'static,
{
    const OPERATION: OperationId = OperationId::new("engine.cross_file.spread");
    type Prepared = <CrossFileReplay as ReplayCase<ComponentKit, Setup>>::Prepared;
    type Expected = <CrossFileReplay as ReplayCase<ComponentKit, Setup>>::Expected;
    type Output<'a>
        = <CrossFileReplay as ReplayCase<ComponentKit, Setup>>::Output<'a>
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
        <CrossFileReplay as ReplayCase<ComponentKit, Setup>>::prepare(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <CrossFileReplay as ReplayCase<ComponentKit, Setup>>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <CrossFileReplay as ReplayCase<ComponentKit, Setup>>::verify(expected, actual, checks);
    }
}
