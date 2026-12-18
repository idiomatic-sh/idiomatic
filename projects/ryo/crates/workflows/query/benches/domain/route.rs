//! Replay the `route` domain service and its `engine_plan` concept across all four corpora.
use crate::application::pipeline::PipelineReplay;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// One production call of `query.merge_overlays` (`domain/route`).
pub(crate) struct OverlayMergerReplay;

impl<Bind> ReplayCase<RecordingKit, (RecordingKit, Bind)> for OverlayMergerReplay
where
    PipelineReplay: ReplayCase<RecordingKit, (ComponentKit, Bind), Expected = Vec<String>>,
{
    const OPERATION: OperationId = OperationId::new("query.merge_overlays");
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
        PipelineReplay::prepare(capture, (kit.at_point("query.merge_overlays"), bind))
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

/// One production call of `query.build_routed_shards_with_keeping` (`domain/route/concepts/engine_plan`).
pub(crate) struct ShardPlannerReplay;

impl<Bind> ReplayCase<RecordingKit, (RecordingKit, Bind)> for ShardPlannerReplay
where
    PipelineReplay: ReplayCase<RecordingKit, (ComponentKit, Bind), Expected = Vec<String>>,
{
    const OPERATION: OperationId = OperationId::new("query.build_routed_shards_with_keeping");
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
            (kit.at_point("query.build_routed_shards_with_keeping"), bind),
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
