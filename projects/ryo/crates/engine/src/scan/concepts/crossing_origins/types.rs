//! Types for cross-file carry streams, cut frontiers, project table reads, and crossing numbering.
use crate::scan::types::{CarriedBlock, CarriedInput};
use core::ops::{Deref, DerefMut};
use rustc_hash::FxHashMap;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::KeyBytes;
use ryo_relations::catalog::types::NodeExtent;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Count, Position, RowCount};

/// Ordered syntax-tree node positions returned by crossing origin and filter queries.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodePositions(pub Vec<Position>);

impl Deref for NodePositions {
    type Target = Vec<Position>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for NodePositions {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[Position]> for NodePositions {
    fn as_ref(&self) -> &[Position] {
        &self.0
    }
}

impl From<Vec<Position>> for NodePositions {
    fn from(value: Vec<Position>) -> Self {
        Self(value)
    }
}

impl From<NodePositions> for Vec<Position> {
    fn from(value: NodePositions) -> Self {
        value.0
    }
}

impl FromIterator<Position> for NodePositions {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = Position>,
    {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for NodePositions {
    type Item = Position;
    type IntoIter = std::vec::IntoIter<Position>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a NodePositions {
    type Item = &'a Position;
    type IntoIter = core::slice::Iter<'a, Position>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl PartialEq<Vec<Position>> for NodePositions {
    fn eq(&self, other: &Vec<Position>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<[Position]> for NodePositions {
    fn eq(&self, other: &[Position]) -> bool {
        self.0.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[Position; N]> for NodePositions {
    fn eq(&self, other: &[Position; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

/// Deduplicated crossing projection number assigned within one worker and target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CrossingOutput(pub u32);

/// Result of looking up a registered shared crossing output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossingLookup {
    /// Registered under this shared crossing output number.
    Registered(CrossingOutput),
    /// Not eligible for shared crossing output deduplication.
    Unregistered,
}

/// Result of looking up an already-staged unrestricted crossing input in a [`CarryBatch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedCarry {
    /// Already staged under this carried input.
    Recorded(CarriedInput),
    /// Not yet staged in this file's carry batch.
    Unrecorded,
}

/// Result of looking up a node-valued column in a table schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeColumnLookup {
    /// Found the requested node column at this ordinal.
    Found(ColumnNumber),
    /// The schema has no matching node column.
    Missing,
}

/// Whether a carried crossing may reuse a registered unrestricted [`CrossingOutput`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarryRestriction {
    /// Local coverage is complete: shared output deduplication is permitted.
    Unrestricted,
    /// Local coverage has partial reads: stage an independent block.
    Restricted,
}

/// Whether a per-file [`CarryBatch`] has staged any non-empty blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchPopulation {
    /// No non-empty carried blocks staged.
    Empty,
    /// At least one carried block awaits `CrossFileSinkServicePort::carry`.
    NonEmpty,
}

/// Key addressing one crossing slot within a prepared target group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CrossingSlot {
    /// Per-group binding ordinal.
    pub binding: BindingNumber,
    /// Crossing ordinal within `RuleCut::Split`.
    pub index: Count,
}

/// Role of a node-valued column looked up in a crossing or domain table shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeColumnRole {
    /// Primary node identity column (`id`).
    Id,
    /// Child endpoint column of an edge relation (`child`).
    Child,
}

/// One conjunctive literal equality test on a demand driver column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyWordTest {
    /// Column ordinal tested.
    pub column: ColumnNumber,
    /// Expected dictionary word cell.
    pub word: CellWord,
}

/// Sorted node-position filter applied to one column of a crossing table.
#[derive(Clone, Copy, Debug)]
pub struct NodeKeyFilter<'a> {
    /// Crossing column carrying node positions.
    pub column: ColumnNumber,
    /// Sorted distinct allowed node positions.
    pub allowed: &'a [Position],
}

/// Whether a crossing table filter restricts rows by a sorted node-position set.
#[derive(Clone, Copy, Debug)]
pub enum CrossingKeyFilter<'a> {
    /// No node-position filter applies.
    None,
    /// Retain only rows whose column matches one of the sorted allowed node positions.
    Nodes(NodeKeyFilter<'a>),
}

/// Outcome of filtering one materialized crossing table by node-demand and/or literal keys.
#[derive(Debug)]
pub struct FilteredCrossing<T> {
    /// Materialized table ready to stage.
    pub table: T,
    /// Surviving row count (always > 0).
    pub rows: RowCount,
    /// Release ownership discipline for `table`.
    pub ownership: CarryTableOwnership,
}

/// Whether filtering a crossing table left any matching rows.
#[derive(Debug)]
pub enum CrossingFilterOutcome<T> {
    /// Zero rows matched the filter.
    Empty,
    /// At least one row matched the filter.
    Matched(FilteredCrossing<T>),
}

/// Canonical literal equality filter key in a reusable crossing signature.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct KeySignature {
    /// Column ordinal tested by the equality.
    pub(super) column: ColumnNumber,
    /// Literal bytes matched against the column.
    pub(super) text: KeyBytes,
}

/// Canonical node-demand tree with step references resolved to merged [`PlanNodeId`]s.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum DemandSignature {
    /// Nodes read from a merged plan node's column after optional literal key filters.
    Column {
        /// Merged plan node producing the demanded column.
        node: PlanNodeId,
        /// Column carrying node positions.
        column: ColumnNumber,
        /// Conjunctive literal key filters on that step.
        keys: Box<[KeySignature]>,
    },
    /// Direct children within an extent.
    Children(Box<Self>, NodeExtent),
    /// Strict descendants within an extent.
    Below(Box<Self>, NodeExtent),
    /// Strict ancestors within an extent.
    Above(Box<Self>, NodeExtent),
    /// Union of multiple demanded node sets.
    Union(Box<[Self]>),
}

/// Canonical crossing row bound with step references resolved to merged [`PlanNodeId`]s.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum BoundSignature {
    /// Unbounded crossing.
    All,
    /// Rows keyed on `column` by nodes in `nodes`.
    KeyedBy {
        /// Crossing column carrying the key.
        column: ColumnNumber,
        /// Demanded key node set.
        nodes: DemandSignature,
    },
    /// Rows whose `"id"` node lies in `nodes`.
    Reachable(DemandSignature),
    /// Child edges strictly below an ancestor axis's domain node.
    BelowAncestorDomain(PlanNodeId),
}

/// Structural identity of a reusable unrestricted crossing projection.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct CrossingKeySignature {
    /// Merged plan node producing the crossing rows.
    pub(super) node: PlanNodeId,
    /// Ordered retained columns read by cross-file consumers.
    pub(super) retained: Box<[ColumnNumber]>,
    /// Canonical row bound applied to the crossing.
    pub(super) bound: BoundSignature,
    /// Canonical disjunctive literal key filters applied to the crossing.
    pub(super) keys: Box<[KeySignature]>,
}

/// Whether a staged carried table handle is borrowed from operator buffers or owned by `CarryBatch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarryTableOwnership {
    /// Borrowed from `FileBuffers` node cache; released by `run::service::ended`.
    Borrowed,
    /// Newly materialized filtered table; must be released back to `FileBuffers` after carry flush.
    Owned,
}

/// Parameters for staging one carried table into [`CarryBatch`].
#[derive(Debug)]
pub struct StageCarry<'a, T> {
    /// Registered shared output key, if any.
    pub output: CrossingLookup,
    /// Whether local coverage allows sharing this carried block.
    pub restriction: CarryRestriction,
    /// Materialized table handle.
    pub table: T,
    /// Row count of `table`.
    pub row_count: RowCount,
    /// Retained column ordinals read across files.
    pub retained: &'a [ColumnNumber],
    /// Release ownership discipline for `table`.
    pub ownership: CarryTableOwnership,
}

/// Assigns deduplicated [`CrossingOutput`] numbers to unrestricted crossings within one prepared target.
#[derive(Clone, Debug, Default)]
pub struct CrossingRegistry {
    /// Map from structural projection key to canonical output number.
    pub(super) outputs: FxHashMap<CrossingKeySignature, CrossingOutput>,
    /// Per crossing slot registered output when eligible for sharing.
    pub(super) by_crossing: FxHashMap<CrossingSlot, CrossingOutput>,
}

/// One queued crossing table awaiting single-call handover through `CrossFileSinkServicePort::carry`.
#[derive(Debug)]
pub struct StagedCarry<T> {
    /// Dense block number assigned for this file.
    pub block: CarriedBlock,
    /// Shared store table handle (cheap clone, zero cell copies).
    pub table: T,
    /// Retained columns for packing.
    pub retained: Box<[ColumnNumber]>,
    /// Ownership discipline for post-flush table release.
    pub ownership: CarryTableOwnership,
}

/// Accumulates distinct carried blocks for one visited file before calling `CrossFileSinkServicePort::carry`.
#[derive(Debug)]
pub struct CarryBatch<T> {
    /// Ordered blocks to stream to `CrossFileSinkServicePort::carry`.
    pub staged: Vec<StagedCarry<T>>,
    /// Already-assigned block numbers for shared unrestricted [`CrossingOutput`]s.
    pub shared: FxHashMap<CrossingOutput, CarriedInput>,
}
