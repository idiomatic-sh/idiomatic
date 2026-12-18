//! Opening a per-file lending worker across a captured corpus with full scan oracle checks.
use super::scan;
use super::scan::{ScanReplay, ScanSetup};
use crate::corpus;
use crate::workers;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// Time worker opening for file lending while retaining the full scan oracle.
pub(crate) struct FileLendReplay;

impl FileLendReplay {
    /// Bind the scan worker to record the worker opening point.
    pub(crate) fn bind(kit: &RecordingKit) -> impl ScanSetup<ComponentKit> + 'static + use<> {
        scan::bind_scan(workers::bind(kit.at_point("execute.open")))
    }
}

impl<Setup> ReplayCase<RecordingKit, Setup> for FileLendReplay
where
    Setup: ScanSetup<ComponentKit> + 'static,
{
    const OPERATION: OperationId = OperationId::new("engine.execute.open");
    type Prepared = <ScanReplay as ReplayCase<ComponentKit, Setup>>::Prepared;
    type Expected = <ScanReplay as ReplayCase<ComponentKit, Setup>>::Expected;
    type Output<'a>
        = <ScanReplay as ReplayCase<ComponentKit, Setup>>::Output<'a>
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
        <ScanReplay as ReplayCase<ComponentKit, Setup>>::prepare(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <ScanReplay as ReplayCase<ComponentKit, Setup>>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <ScanReplay as ReplayCase<ComponentKit, Setup>>::verify(expected, actual, checks);
    }
}
