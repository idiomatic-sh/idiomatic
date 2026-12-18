//! Replay the `admit` domain service across all four corpora through the production pipeline.
use crate::application::pipeline::PipelineReplay;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// One production call of `query.partition_compatible_groups` (`domain/admit`).
pub(crate) struct AdmissionGroupsReplay;

impl<Bind> ReplayCase<RecordingKit, (RecordingKit, Bind)> for AdmissionGroupsReplay
where
    PipelineReplay: ReplayCase<RecordingKit, (ComponentKit, Bind), Expected = Vec<String>>,
{
    const OPERATION: OperationId = OperationId::new("query.partition_compatible_groups");
    type Prepared = <PipelineReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::Prepared;
    type Expected = Vec<String>;
    type Output<'a>
        = <PipelineReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::Output<'a>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, bind): (RecordingKit, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        PipelineReplay::prepare(
            capture,
            (kit.at_point("query.partition_compatible_groups"), bind),
        )
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <PipelineReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <PipelineReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::verify(
            expected, actual, checks,
        );
    }
}
