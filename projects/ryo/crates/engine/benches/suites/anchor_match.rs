//! Replay the captured structural projection and verify the independent answer.
use crate::structural;
use instrumentation::Off;
use ryo_engine::anchor_match::schema::FileCoordinates;
use ryo_engine::anchor_match::{
    self,
    interface::{AnchorMatchServicePort, AnchorSinkServicePort as _},
};
use ryo_engine::pack_compile::{
    self,
    interface::PackCompileServicePort as _,
    schema::{AnchorHit, AnchorProgram},
};
use ryo_language::NameText;
use ryo_language::TokenDemand;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::CommentDemand;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort as _;
use ryo_language::walk::concepts::syntax_visit::schema::ChildKinds;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
/// One independently selected service replay.
pub(crate) struct AnchorMatchReplay<const TRANSITIONS: bool>;
impl<const TRANSITIONS: bool> ReplayCase<RecordingKit> for AnchorMatchReplay<TRANSITIONS> {
    const OPERATION: OperationId = OperationId::new(if TRANSITIONS {
        "engine.transitions"
    } else {
        "engine.anchor_match"
    });
    type Prepared = (AnchorProgram, Vec<u8>, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<Vec<AnchorHit>, WalkError>;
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
        let program = pack_compile::factory::new(
            pack_compile::concepts::flow_compile::factory::new(&[], Off),
            Off,
        )
        .compile(&[plan])
        .map_err(|error| ReplayError::new(format!("{error:?}")))?;
        Ok(Preparation {
            prepared: (program, input, kit),
            expected: oracle
                .parse::<usize>()
                .map_err(|error| ReplayError::new(error.to_string()))?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        if TRANSITIONS {
            visit(
                state,
                &anchor_match::factory::new(
                    anchor_match::concepts::guards::factory::new(Off),
                    anchor_match::concepts::transitions::factory::new(state.2.clone()),
                    Off,
                ),
            )
        } else {
            visit(
                state,
                &anchor_match::factory::new(
                    anchor_match::concepts::guards::factory::new(Off),
                    anchor_match::concepts::transitions::factory::new(Off),
                    state.2.clone(),
                ),
            )
        }
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct=actual.is_ok_and(|hits|matches!(hits.as_slice(),[hit] if hit.rule==0 && matches!(hit.bindings.as_slice(),[binding] if binding.id==0 && binding.start==0 && usize::try_from(binding.end)==Ok(*expected))));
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

/// Record just the selected component during the same traversal.
fn visit(
    state: &(AnchorProgram, Vec<u8>, RecordingKit),
    sessions: &impl AnchorMatchServicePort,
) -> Result<Vec<AnchorHit>, WalkError> {
    let coordinates = FileCoordinates::from(NameText::from("sample"));
    let mut sink = sessions.open(&state.0, state.1.as_slice().into(), &coordinates);
    if sink.wants_children(0_u16.into())
        || !sink.begin_node(0_u16.into(), ChildKinds(0))
        || sink.wants_fields(0_u16.into())
        || sink.wants_tag(0_u16.into())
        || sink.token_demand(u16::MAX.into()) != TokenDemand::NodesOnly
    {
        return Err(WalkError::Library);
    }
    sink.enter(structural::root());
    sink.leave(u32::try_from(state.1.len()).map_err(|_err| WalkError::Library)?);
    let mut requests = Vec::new();
    if sink.requests(&mut requests)? != CommentDemand::Dormant || !requests.is_empty() {
        return Err(WalkError::Library);
    }
    sink.finish()
}
