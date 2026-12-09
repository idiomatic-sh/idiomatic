//! Control-flow graph identifiers, edge and step vocabularies, and fact rows.

use ryo_relations::Flag;
use ryo_table::Position;

/// Four little-endian bytes encoding a 32-bit flow ordinal.
type FlowOrdinalBytes = [u8; 4];

/// Zero-based basic-block number within a file's control-flow graphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockNumber(u32);

impl BlockNumber {
    /// Constructs a `BlockNumber` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded block number drops the handle"]
    pub const fn from_le_bytes(bytes: FlowOrdinalBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
    }
}

impl From<u32> for BlockNumber {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<BlockNumber> for u32 {
    #[inline]
    fn from(value: BlockNumber) -> Self {
        value.0
    }
}

/// Zero-based ordinal of a step within its basic block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StepOrdinal(u32);

impl StepOrdinal {
    /// Constructs a `StepOrdinal` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded step ordinal drops the handle"]
    pub const fn from_le_bytes(bytes: FlowOrdinalBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
    }
}

impl From<u32> for StepOrdinal {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<StepOrdinal> for u32 {
    #[inline]
    fn from(value: StepOrdinal) -> Self {
        value.0
    }
}

/// Zero-based ordinal of an outgoing edge leaving its source basic block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EdgeOrdinal(u32);

impl EdgeOrdinal {
    /// Constructs an `EdgeOrdinal` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded edge ordinal drops the handle"]
    pub const fn from_le_bytes(bytes: FlowOrdinalBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
    }
}

impl From<u32> for EdgeOrdinal {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<EdgeOrdinal> for u32 {
    #[inline]
    fn from(value: EdgeOrdinal) -> Self {
        value.0
    }
}

/// Closed vocabulary of control-flow edge kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FlowEdgeKind {
    /// Fall-through or a condition's false branch.
    Normal,
    /// A condition's true branch or a jump to a label.
    Jump,
    /// Backedge from a loop's end to its start.
    Backedge,
    /// Join block after a cleanup region.
    Join,
    /// Entry into a cleanup region.
    Finalize,
    /// Entry from an enclosing block into a nested function.
    NewFunction,
    /// Edge into an unreachable block after an exit.
    Unreachable,
    /// Edge into an explicit error handler.
    ErrorExplicit,
    /// Uncaught error exit out of the enclosing function.
    ErrorImplicit,
}

/// Closed vocabulary of control-flow step kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FlowStepKind {
    /// Ordinary statement.
    Statement,
    /// Return carrying an explicit value.
    Return,
    /// Return carrying no value.
    ReturnUndefined,
    /// Unlabeled break.
    Break,
    /// Labeled break.
    BreakLabeled,
    /// Unlabeled continue.
    Continue,
    /// Labeled continue.
    ContinueLabeled,
    /// Error-raising step.
    Throw,
    /// Branching test condition.
    Condition,
    /// Value-iteration step.
    IterationOf,
    /// Key-iteration step.
    IterationIn,
}

/// Reachability and exit flags for one basic block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowBlockFact {
    /// Whether the flow builder marks the block reachable.
    pub reachable: Flag,
    /// Whether control remains live under infinite-loop termination analysis.
    pub live: Flag,
    /// Whether falling off the block ends the enclosing function implicitly.
    pub implicit_return: Flag,
}

/// One directed control-flow edge between two basic blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowEdgeFact {
    /// Source basic block.
    pub source: BlockNumber,
    /// Target basic block.
    pub target: BlockNumber,
    /// Kind of control transition.
    pub kind: FlowEdgeKind,
    /// Ordinal among outgoing edges from `source`.
    pub ordinal: EdgeOrdinal,
}

/// One control-flow step associated with a syntax element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowStepFact {
    /// Basic block containing the step.
    pub block: BlockNumber,
    /// Ordinal of the step inside `block`.
    pub ordinal: StepOrdinal,
    /// Action performed by the step.
    pub kind: FlowStepKind,
    /// Syntax element corresponding to the step.
    pub node: Position,
}

/// Association between a syntax element and its evaluating basic block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowMemberFact {
    /// Syntax element evaluated in `block`.
    pub node: Position,
    /// Evaluating basic block.
    pub block: BlockNumber,
}

/// Per-file control-flow graphs retained inside `Elements` and cleared between files.
#[derive(Debug, Default)]
pub(crate) struct FlowGraph {
    /// Basic blocks indexed by `BlockNumber`.
    pub blocks: Vec<FlowBlockFact>,
    /// Directed edges in recording order.
    pub edges: Vec<FlowEdgeFact>,
    /// Steps in block and ordinal order.
    pub steps: Vec<FlowStepFact>,
    /// Element-to-block memberships in recording order.
    pub members: Vec<FlowMemberFact>,
}
