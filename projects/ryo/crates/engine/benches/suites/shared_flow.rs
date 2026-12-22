//! Replay the captured structural projection and verify the independent answer.
use crate::structural::{self, Document, Whole};
use instrumentation::Off;
use ryo_engine::anchor_match;
use ryo_engine::pack_compile::{
    self,
    interface::PackCompileServicePort as _,
    schema::{AnchorProgram, BoundCandidate},
};
use ryo_engine::shared_flow::{self, interface::SharedFlowServicePort as _};
use ryo_language::connection::errors::WalkError;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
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
        if GUARDS {
            return shared_flow::factory::new(
                shared_flow::concepts::directives::factory::new(Off),
                &Document,
                &Whole,
                anchor_match::factory::new(
                    anchor_match::concepts::guards::factory::new(state.2.clone()),
                    anchor_match::concepts::transitions::factory::new(Off),
                    Off,
                ),
                Off,
            )
            .execute(&state.0, "sample".into(), state.1.as_slice().into());
        }
        if COMMENTS {
            return shared_flow::factory::new(
                shared_flow::concepts::directives::factory::new(state.2.clone()),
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
