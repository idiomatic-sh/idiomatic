//! Replay the captured structural projection and verify the independent answer.
use crate::structural;
use instrumentation::Off;
use ryo_engine::anchor_match::concepts::transitions::interface::TransitionsServicePort;
use ryo_engine::anchor_match::schema::{AnchorEntry, FileCoordinates, LeafEntry, WitnessDelivery};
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
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxDemand;
use ryo_language::walk::concepts::syntax_visit::schema::{ChildKinds, SyntaxNode, VisitDecision};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use std::cell::Cell;
/// Check actual entry, leaf evaluation and witness delivery on the measured worker.
struct ObservedTransitions<'a, T> {
    /// Production transitions under the selected recorder.
    inner: T,
    /// Entries, evaluated leaves and delivered witnesses, in that order.
    calls: &'a Cell<[usize; 3]>,
}

impl<T: TransitionsServicePort> TransitionsServicePort for ObservedTransitions<'_, T> {
    fn enter(&self, entry: AnchorEntry<'_>) -> Result<(), WalkError> {
        let [opens, leaves, deliveries] = self.calls.get();
        self.calls.set([opens + 1, leaves, deliveries]);
        TransitionsServicePort::enter(&self.inner, entry)
    }
    fn leaf(&self, entry: LeafEntry<'_, '_>) -> Result<(), WalkError> {
        let [opens, leaves, deliveries] = self.calls.get();
        self.calls.set([opens, leaves + 1, deliveries]);
        TransitionsServicePort::leaf(&self.inner, entry)
    }
    fn deliver(&self, result: WitnessDelivery<'_>) -> Result<(), WalkError> {
        let [opens, leaves, deliveries] = self.calls.get();
        self.calls.set([opens, leaves, deliveries + 1]);
        TransitionsServicePort::deliver(&self.inner, result)
    }
}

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
        if TRANSITIONS {
            let calls = Cell::default();
            let result = visit(
                state,
                &anchor_match::factory::new(
                    anchor_match::concepts::guards::factory::new(Off),
                    ObservedTransitions {
                        inner: anchor_match::concepts::transitions::factory::new(
                            state.2.at_point(
                                "ryo_engine::anchor_match::concepts::transitions::service",
                            ),
                        ),
                        calls: &calls,
                    },
                    Off,
                ),
            )?;
            if calls.get() != [1, 1, 1] {
                return Err(WalkError::Library);
            }
            Ok(result)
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
    let coordinates = FileCoordinates::from((NameText::from("sample"), b"".as_slice()));
    let mut sink = sessions.open(&state.0, state.1.as_slice().into(), &coordinates);
    if sink.token_kinds() != ChildKinds(0)
        || sink.wants_children(0_u16.into()) == SyntaxDemand::Resolve
        || sink.begin_node(0_u16.into(), ChildKinds(1)) != VisitDecision::Enter
        || sink.wants_fields(0_u16.into()) == SyntaxDemand::Resolve
        || sink.wants_tag(0_u16.into()) == SyntaxDemand::Resolve
        || sink.token_demand(u16::MAX.into(), 0, 0) != TokenDemand::NodesOnly
    {
        return Err(WalkError::Library);
    }
    sink.enter(structural::root());
    sink.visit_leaf(
        SyntaxNode {
            id: 1,
            ..structural::root()
        },
        0,
    );
    sink.leave(u32::try_from(state.1.len()).map_err(|_err| WalkError::Library)?);
    let mut requests = Vec::new();
    if sink.requests(&mut requests)? != CommentDemand::Dormant || !requests.is_empty() {
        return Err(WalkError::Library);
    }
    sink.finish()
}
