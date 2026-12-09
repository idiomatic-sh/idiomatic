//! Stateless service implementing control-flow catalog words and graph clearing.

use super::constants::{
    BACKEDGE, BREAK, BREAK_LABELED, CONDITION, CONTINUE, CONTINUE_LABELED, ERROR_EXPLICIT,
    ERROR_IMPLICIT, FINALIZE, ITERATION_IN, ITERATION_OF, JOIN, JUMP, NEW_FUNCTION, NORMAL, RETURN,
    RETURN_UNDEFINED, STATEMENT, THROW, UNREACHABLE,
};
use super::interface::Flow;
use super::types::{
    BlockNumber, BlockNumberStorage, EdgeOrdinal, EdgeOrdinalStorage, FlowEdgeKind, FlowGraph,
    FlowStepKind, StepOrdinal, StepOrdinalStorage, wrap_block_number, wrap_edge_ordinal,
    wrap_step_ordinal,
};
use ryo_table::NameText;

/// Four little-endian bytes encoding a 32-bit flow ordinal.
type FlowOrdinalBytes = [u8; 4];

impl BlockNumber {
    /// Constructs a `BlockNumber` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded block number drops the handle"]
    pub const fn from_le_bytes(bytes: FlowOrdinalBytes) -> Self {
        wrap_block_number(BlockNumberStorage(u32::from_le_bytes(bytes)))
    }
}

impl StepOrdinal {
    /// Constructs a `StepOrdinal` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded step ordinal drops the handle"]
    pub const fn from_le_bytes(bytes: FlowOrdinalBytes) -> Self {
        wrap_step_ordinal(StepOrdinalStorage(u32::from_le_bytes(bytes)))
    }
}

impl EdgeOrdinal {
    /// Constructs an `EdgeOrdinal` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded edge ordinal drops the handle"]
    pub const fn from_le_bytes(bytes: FlowOrdinalBytes) -> Self {
        wrap_edge_ordinal(EdgeOrdinalStorage(u32::from_le_bytes(bytes)))
    }
}

/// Stateless unit service for `Flow` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct FlowService;

impl Flow for FlowService {
    fn flow_edge_word(&self, kind: FlowEdgeKind) -> NameText<'static> {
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
    }

    fn flow_step_word(&self, kind: FlowStepKind) -> NameText<'static> {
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
    }
}

/// Empties all vectors in `graph` while preserving retained capacities.
pub(crate) fn clear_flow(graph: &mut FlowGraph) {
    graph.blocks.clear();
    graph.edges.clear();
    graph.steps.clear();
    graph.members.clear();
}
