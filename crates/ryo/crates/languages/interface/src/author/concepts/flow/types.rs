//! Control-flow graph identifiers, edge and step vocabularies, and fact rows.

use ryo_relations::Flag;
use ryo_table::Position;

/// Internal storage wrapped by `BlockNumber`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct BlockNumberStorage(pub u32);

/// Zero-based basic-block number within a file's control-flow graphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockNumber(BlockNumberStorage);

/// Wraps `BlockNumberStorage` into `BlockNumber` for `const` constructors in sibling `service.rs`.
pub(super) const fn wrap_block_number(storage: BlockNumberStorage) -> BlockNumber {
    BlockNumber(storage)
}

impl From<u32> for BlockNumber {
    #[inline]
    fn from(value: u32) -> Self {
        Self(BlockNumberStorage(value))
    }
}

impl From<BlockNumber> for u32 {
    #[inline]
    fn from(value: BlockNumber) -> Self {
        value.0.0
    }
}

/// Internal storage wrapped by `StepOrdinal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct StepOrdinalStorage(pub u32);

/// Zero-based ordinal of a step within its basic block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StepOrdinal(StepOrdinalStorage);

/// Wraps `StepOrdinalStorage` into `StepOrdinal` for `const` constructors in sibling `service.rs`.
pub(super) const fn wrap_step_ordinal(storage: StepOrdinalStorage) -> StepOrdinal {
    StepOrdinal(storage)
}

impl From<u32> for StepOrdinal {
    #[inline]
    fn from(value: u32) -> Self {
        Self(StepOrdinalStorage(value))
    }
}

impl From<StepOrdinal> for u32 {
    #[inline]
    fn from(value: StepOrdinal) -> Self {
        value.0.0
    }
}

/// Internal storage wrapped by `EdgeOrdinal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct EdgeOrdinalStorage(pub u32);

/// Zero-based ordinal of an outgoing edge leaving its source basic block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EdgeOrdinal(EdgeOrdinalStorage);

/// Wraps `EdgeOrdinalStorage` into `EdgeOrdinal` for `const` constructors in sibling `service.rs`.
pub(super) const fn wrap_edge_ordinal(storage: EdgeOrdinalStorage) -> EdgeOrdinal {
    EdgeOrdinal(storage)
}

impl From<u32> for EdgeOrdinal {
    #[inline]
    fn from(value: u32) -> Self {
        Self(EdgeOrdinalStorage(value))
    }
}

impl From<EdgeOrdinal> for u32 {
    #[inline]
    fn from(value: EdgeOrdinal) -> Self {
        value.0.0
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
