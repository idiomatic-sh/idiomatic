//! Services implementing control-flow catalog words and graph clearing.

use super::constants::{
    BACKEDGE, BREAK, BREAK_LABELED, CONDITION, CONTINUE, CONTINUE_LABELED, ERROR_EXPLICIT,
    ERROR_IMPLICIT, FINALIZE, ITERATION_IN, ITERATION_OF, JOIN, JUMP, NEW_FUNCTION, NORMAL, RETURN,
    RETURN_UNDEFINED, STATEMENT, THROW, UNREACHABLE,
};
use super::interface::Flow;
use super::types::{BlockNumber, EdgeOrdinal, FlowEdgeKind, FlowGraph, FlowStepKind, StepOrdinal};
use ryo_table::NameText;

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

/// Project flow vocabulary on the kit supplied by the relation writer.
#[derive(Clone, Debug)]
pub struct FlowWordsService<P, I> {
    /// Operation selected at provider composition.
    words: P,
    /// Recorder shared by the worker.
    instruments: I,
}

impl<P: Flow, I: instrumentation::Instruments> FlowWordsService<P, I> {
    /// Bind the worker's implementation and recorder once across file visits.
    #[must_use = "use the measured operation for this worker"]
    pub const fn new(words: P, instruments: I) -> Self {
        Self { words, instruments }
    }
}

impl<P: Flow, I: instrumentation::Instruments> Flow for FlowWordsService<P, I> {
    #[inline]
    fn flow_edge_word(&self, kind: FlowEdgeKind) -> NameText<'static> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(FlowWordsService.flow_edge_word)
            )
            .into(),
            || self.words.flow_edge_word(kind),
        )
    }

    #[inline]
    fn flow_step_word(&self, kind: FlowStepKind) -> NameText<'static> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(FlowWordsService.flow_step_word)
            )
            .into(),
            || self.words.flow_step_word(kind),
        )
    }
}

/// Control-flow vector capacity above which buffers shrink back to `RETAIN_FLOW` (hysteresis).
const TRIGGER_FLOW: usize = 8_192;

/// Retained control-flow vector capacity after shrinking an oversized graph.
const RETAIN_FLOW: usize = 512;

/// Clears `vec` and shrinks it back to `RETAIN_FLOW` when oversized past `TRIGGER_FLOW`.
#[inline]
fn shrink_flow_vec<T>(vec: &mut Vec<T>) {
    vec.clear();
    if vec.capacity() > TRIGGER_FLOW {
        vec.shrink_to(RETAIN_FLOW);
    }
}

/// Empties all vectors in `graph` and shrinks oversized allocations back to soft caps.
pub(crate) fn clear_flow(graph: &mut FlowGraph) {
    shrink_flow_vec(&mut graph.blocks);
    shrink_flow_vec(&mut graph.edges);
    shrink_flow_vec(&mut graph.steps);
    shrink_flow_vec(&mut graph.members);
}
