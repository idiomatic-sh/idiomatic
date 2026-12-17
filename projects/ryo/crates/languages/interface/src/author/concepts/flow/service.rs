//! Services implementing control-flow catalog words and graph clearing.
use super::constants::{
    BACKEDGE, BREAK, BREAK_LABELED, CONDITION, CONTINUE, CONTINUE_LABELED, ERROR_EXPLICIT,
    ERROR_IMPLICIT, FINALIZE, ITERATION_IN, ITERATION_OF, JOIN, JUMP, NEW_FUNCTION, NORMAL, RETURN,
    RETURN_UNDEFINED, STATEMENT, THROW, UNREACHABLE,
};
use super::interface::FlowServicePort;
use super::types::{BlockNumber, EdgeOrdinal, FlowEdgeKind, FlowStepKind, StepOrdinal};
use instrumentation::Instruments;
use ryo_table::table::types::NameText;

/// Four little-endian bytes encoding a 32-bit flow ordinal.
type FlowOrdinalBytes = [u8; 4];

impl BlockNumber {
    /// Constructs a `BlockNumber` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded block number drops the handle"]
    pub const fn from_le_bytes(bytes: FlowOrdinalBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
    }
}

impl StepOrdinal {
    /// Constructs a `StepOrdinal` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded step ordinal drops the handle"]
    pub const fn from_le_bytes(bytes: FlowOrdinalBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
    }
}

impl EdgeOrdinal {
    /// Constructs an `EdgeOrdinal` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded edge ordinal drops the handle"]
    pub const fn from_le_bytes(bytes: FlowOrdinalBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
    }
}

/// Records flow operations on the caller's worker.
#[derive(Clone, Debug)]
pub(super) struct FlowService<I: Instruments> {
    /// The recorder selected at composition.
    instruments: I,
}
impl<I: Instruments> FlowService<I> {
    /// Bind the recorder for flow vocabulary and graph operations.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> FlowServicePort for FlowService<I> {
    fn flow_edge_word(&self, kind: FlowEdgeKind) -> NameText<'static> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(FlowService.flow_edge_word)
            )
            .into(),
            || {
                NameText::from(match kind {
                    FlowEdgeKind::Normal => NORMAL,
                    FlowEdgeKind::Jump => JUMP,
                    FlowEdgeKind::Backedge => BACKEDGE,
                    FlowEdgeKind::Join => JOIN,
                    FlowEdgeKind::Finalize => FINALIZE,
                    FlowEdgeKind::NewFunction => NEW_FUNCTION,
                    FlowEdgeKind::Unreachable => UNREACHABLE,
                    FlowEdgeKind::ErrorExplicit => ERROR_EXPLICIT,
                    FlowEdgeKind::ErrorImplicit => ERROR_IMPLICIT,
                })
            },
        )
    }

    fn flow_step_word(&self, kind: FlowStepKind) -> NameText<'static> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(FlowService.flow_step_word)
            )
            .into(),
            || {
                NameText::from(match kind {
                    FlowStepKind::Statement => STATEMENT,
                    FlowStepKind::Return => RETURN,
                    FlowStepKind::ReturnUndefined => RETURN_UNDEFINED,
                    FlowStepKind::Break => BREAK,
                    FlowStepKind::BreakLabeled => BREAK_LABELED,
                    FlowStepKind::Continue => CONTINUE,
                    FlowStepKind::ContinueLabeled => CONTINUE_LABELED,
                    FlowStepKind::Throw => THROW,
                    FlowStepKind::Condition => CONDITION,
                    FlowStepKind::IterationOf => ITERATION_OF,
                    FlowStepKind::IterationIn => ITERATION_IN,
                })
            },
        )
    }
}
