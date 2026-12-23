//! Replay the captured structural projection and verify the independent answer.
use crate::structural;
use instrumentation::Off;
use ryo_engine::anchor_match::schema::FileCoordinates;
use ryo_engine::anchor_match::{
    self,
    interface::{AnchorMatchServicePort as _, AnchorSinkServicePort as _},
};
use ryo_engine::pack_compile::schema::ScheduleError;
use ryo_engine::pack_compile::{self, interface::PackCompileServicePort, schema::AnchorProgram};
use ryo_language::NameText;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort as _;
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
/// One independently selected service replay.
pub(crate) struct PackCompileReplay<const FLOW: bool>;
impl<const FLOW: bool> ReplayCase<RecordingKit> for PackCompileReplay<FLOW> {
    const OPERATION: OperationId = OperationId::new(if FLOW {
        "engine.flow_compile"
    } else {
        "engine.pack_compile"
    });
    type Prepared = (MatchPlan, Vec<u8>, RecordingKit);
    type Expected = usize;
    type Output<'a> = (Result<AnchorProgram, ScheduleError>, &'a [u8]);
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = str::from_utf8(capture.file("rule.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .to_owned();
        let oracle = str::from_utf8(capture.file("expected.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let plan =
            structural::plan(&source).map_err(|error| ReplayError::new(format!("{error:?}")))?;
        let input = capture.file("source.txt")?.to_vec();
        Ok(Preparation {
            prepared: (plan, input, kit),
            expected: oracle
                .parse::<usize>()
                .map_err(|error| ReplayError::new(error.to_string()))?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        (
            if FLOW {
                let compiler = pack_compile::factory::new(
                    pack_compile::concepts::flow_compile::factory::new(&[], state.2.clone()),
                    Off,
                );
                PackCompileServicePort::compile(&compiler, &[], std::slice::from_ref(&state.0))
            } else {
                let compiler = pack_compile::factory::new(
                    pack_compile::concepts::flow_compile::factory::new(&[], Off),
                    state.2.clone(),
                );
                PackCompileServicePort::compile(&compiler, &[], std::slice::from_ref(&state.0))
            },
            state.1.as_slice(),
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct = {
            let sessions = anchor_match::factory::new(
                anchor_match::concepts::guards::factory::new(Off),
                anchor_match::concepts::transitions::factory::new(Off),
                Off,
            );
            let actual = actual
                .0
                .map_err(|_err| WalkError::Library)
                .and_then(|program| {
                    let coordinates =
                        FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
                    let mut sink = sessions.open(&program, actual.1.into(), &coordinates);
                    sink.enter(structural::root());
                    sink.leave(u32::try_from(actual.1.len()).map_err(|_err| WalkError::Library)?);
                    structural::require_no_requests(&mut sink)?;
                    sink.finish()
                });
            actual.is_ok_and(|hits|matches!(hits.as_slice(),[hit] if hit.rule==0 && matches!(hit.bindings.as_slice(),[binding] if binding.id==0 && binding.start==0 && usize::try_from(binding.end)==Ok(*expected))))
        };
        checks.check(
            "projection",
            if correct {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected structural projection"))
            },
        );
    }
}
