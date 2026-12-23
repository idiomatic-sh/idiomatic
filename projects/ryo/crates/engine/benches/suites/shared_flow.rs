//! Replay the captured structural projection and verify the independent answer.
use crate::structural::{self, Document, Whole};
use instrumentation::Off;
use ryo_engine::anchor_match;
use ryo_engine::pack_compile::schema::Capture as Region;
use ryo_engine::pack_compile::{
    self,
    interface::PackCompileServicePort as _,
    schema::{AnchorProgram, BoundCandidate},
};
use ryo_engine::shared_flow::concepts::flow_reachability::interface::FlowReachabilityServicePort as _;
use ryo_engine::shared_flow::{self, interface::SharedFlowServicePort as _};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, FlowBlock, FlowEnd};
use ryo_language::{ByteSpan, Flag};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::pattern::types::{OccurrenceTest, PathQuery};
/// One independently selected service replay.
pub(crate) struct SharedFlowReplay<const COMMENTS: bool, const GUARDS: bool>;
impl<const COMMENTS: bool, const GUARDS: bool> ReplayCase<RecordingKit>
    for SharedFlowReplay<COMMENTS, GUARDS>
{
    const OPERATION: OperationId = OperationId::new(if GUARDS {
        "engine.guards"
    } else if COMMENTS {
        "engine.directives"
    } else {
        "engine.shared_flow"
    });
    type Prepared = (AnchorProgram, Vec<u8>, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<Vec<BoundCandidate>, WalkError>;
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
        .compile(&[], &[plan])
        .map_err(|error| ReplayError::new(format!("{error:?}")))?;
        Ok(Preparation {
            prepared: (program, input, kit),
            expected: oracle
                .parse::<usize>()
                .map_err(|error| ReplayError::new(error.to_string()))?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        if GUARDS {
            return shared_flow::factory::new(
                shared_flow::concepts::directives::factory::new(Off),
                shared_flow::concepts::flow_reachability::factory::new(Off),
                &Document,
                &Whole,
                anchor_match::factory::new(
                    anchor_match::concepts::guards::factory::new(state.2.clone()),
                    anchor_match::concepts::transitions::factory::new(Off),
                    Off,
                ),
                Off,
            )
            .execute_diagnosed(
                &state.0,
                "sample".into(),
                state.1.as_slice().into(),
                &mut Vec::new(),
            );
        }
        if COMMENTS {
            return shared_flow::factory::new(
                shared_flow::concepts::directives::factory::new(state.2.clone()),
                shared_flow::concepts::flow_reachability::factory::new(state.2.clone()),
                &Document,
                &Whole,
                anchor_match::factory::new(
                    anchor_match::concepts::guards::factory::new(Off),
                    anchor_match::concepts::transitions::factory::new(Off),
                    Off,
                ),
                Off,
            )
            .execute(&state.0, "sample".into(), state.1.as_slice().into());
        }
        shared_flow::factory::new(
            shared_flow::concepts::directives::factory::new(Off),
            shared_flow::concepts::flow_reachability::factory::new(Off),
            &Document,
            &Whole,
            anchor_match::factory::new(
                anchor_match::concepts::guards::factory::new(Off),
                anchor_match::concepts::transitions::factory::new(Off),
                Off,
            ),
            state.2.clone(),
        )
        .execute(&state.0, "src/lib.rs".into(), state.1.as_slice().into())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct = if COMMENTS {
            actual.is_ok_and(|hits| hits.len() == *expected)
        } else {
            actual.is_ok_and(|hits|matches!(hits.as_slice(),[hit] if hit.rule==0 && hit.id==0 && hit.start==0 && usize::try_from(hit.end)==Ok(*expected)))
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

/// An implicit exit in a single production without any selected instructions.
pub(crate) struct ReachabilityReplay;
impl ReplayCase<RecordingKit> for ReachabilityReplay {
    const OPERATION: OperationId = OperationId::new("engine.flow_reachability");
    type Prepared = (FileFlow, Region, RecordingKit);
    type Expected = u32;
    type Output<'a> = Result<Vec<ByteSpan>, WalkError>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let end = u32::try_from(capture.file("source.txt")?.len())
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let expected = str::from_utf8(capture.file("expected.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .parse::<u32>()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let graph = FileFlow {
            sites: Vec::new(),
            blocks: vec![FlowBlock {
                reachable: Flag::Raised,
                edges: Vec::new(),
                instructions: Vec::new(),
                members: Vec::new(),
                end: FlowEnd::Implicit,
            }],
        };
        Ok(Preparation {
            prepared: (
                graph,
                Region {
                    field_index: 0_u32.into(),
                    slot: 0_usize.into(),
                    id: 0,
                    start: 0,
                    end,
                },
                kit,
            ),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let kit = state
            .2
            .at_point("ryo_engine::shared_flow::concepts::flow_reachability::service");
        shared_flow::concepts::flow_reachability::factory::new(kit).paths(
            &state.0,
            0_usize.into(),
            &PathQuery::Count(OccurrenceTest::Missing, Vec::new()),
            state.1,
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let range = ByteSpan {
            start: 0_u32.into(),
            end: (*expected).into(),
        };
        checks.check(
            "projection",
            if actual == Ok(vec![range]) {
                Ok(())
            } else {
                Err(ReplayError::new("expected an uncovered implicit exit"))
            },
        );
    }
}
