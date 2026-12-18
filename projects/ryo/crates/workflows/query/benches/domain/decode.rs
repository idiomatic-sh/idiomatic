//! Replay the `decode` domain service and its `batch_decode` concept across all four corpora.
use crate::application::pipeline::PipelineReplay;
use crate::inbound::use_cases::query::RowsReplay;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// One production call of `query.decode_slot_answers` (`domain/decode/concepts/batch_decode`).
pub(crate) struct SlotDecoderReplay;

impl<Bind> ReplayCase<RecordingKit, (RecordingKit, Bind)> for SlotDecoderReplay
where
    PipelineReplay: ReplayCase<RecordingKit, (ComponentKit, Bind), Expected = Vec<String>>,
{
    const OPERATION: OperationId = OperationId::new("query.decode_slot_answers");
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
        PipelineReplay::prepare(capture, (kit.at_point("query.decode_slot_answers"), bind))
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

/// One production call of `query.project_rows` (`domain/decode`).
pub(crate) struct RowProjectorReplay;

impl<Bind> ReplayCase<RecordingKit, (RecordingKit, Bind)> for RowProjectorReplay
where
    RowsReplay: ReplayCase<RecordingKit, (ComponentKit, Bind), Expected = Vec<String>>,
{
    const OPERATION: OperationId = OperationId::new("query.project_rows");
    type Prepared = <RowsReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::Prepared;
    type Expected = Vec<String>;
    type Output<'a>
        = <RowsReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::Output<'a>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, bind): (RecordingKit, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        RowsReplay::prepare(capture, (kit.at_point("query.project_rows"), bind))
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <RowsReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <RowsReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::verify(
            expected, actual, checks,
        );
    }
}
