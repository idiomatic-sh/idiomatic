//! Repeat evaluation memo and intermediate node reuse types.

use crate::cross_file::concepts::last_reader::types::WorkScope;
use rustc_hash::FxHashMap;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_table::{table::types::Count, worker_tables::interface::WorkerTablesServicePort as Tables};

/// Reuse scope classification derived from a [`ReuseDeps`] bitmask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReuseDisposition {
    /// Depends on neither host nor inventory nor variable inputs; shared across all scopes.
    Constant,
    /// Depends on inventory only; binding slot is normalized to zero.
    InventoryOnly,
    /// Depends on host tables (and possibly inventory); keyed by full scope.
    HostScoped,
    /// Depends on variable carried or project inputs; cannot be reused.
    Unreusable,
}

/// Bitmask describing which varying inputs a plan node depends on for [`NodeReuseMemo`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ReuseDeps(pub(crate) u8);

/// Carried frontier table paired with its [`InputNumber`] for repeat memo comparison.
#[derive(Clone, Debug)]
pub struct CarriedMemoTable<T> {
    /// Crossing input ordinal.
    pub(crate) input: InputNumber,
    /// Stored frontier table handle.
    pub(crate) table: T,
}

/// Project base table paired with its [`RelationInput`] for repeat memo comparison.
#[derive(Clone, Debug)]
pub struct ProjectMemoTable<T> {
    /// Relation input ordinal.
    pub(crate) input: RelationInput,
    /// Stored project table handle.
    pub(crate) table: T,
}

/// Host table paired with its [`HostedNumber`] for repeat and node-reuse memo comparison.
#[derive(Clone, Debug)]
pub struct HostedMemoTable<T> {
    /// Hosted table ordinal.
    pub(crate) number: HostedNumber,
    /// Stored host table handle.
    pub(crate) table: T,
}

/// Candidate plan node eligible for [`NodeReuseMemo`] caching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeReuseCandidate {
    /// Plan node ordinal.
    pub(crate) node: PlanNodeId,
    /// Dependency mask of `node`.
    pub(crate) deps: ReuseDeps,
}

/// Ordered candidate plan nodes eligible for [`NodeReuseMemo`] caching.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReusableNodes(pub Vec<NodeReuseCandidate>);

impl core::ops::Deref for ReusableNodes {
    type Target = Vec<NodeReuseCandidate>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ReusableNodes {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[NodeReuseCandidate]> for ReusableNodes {
    fn as_ref(&self) -> &[NodeReuseCandidate] {
        &self.0
    }
}

impl From<Vec<NodeReuseCandidate>> for ReusableNodes {
    fn from(value: Vec<NodeReuseCandidate>) -> Self {
        Self(value)
    }
}

impl IntoIterator for ReusableNodes {
    type Item = NodeReuseCandidate;
    type IntoIter = std::vec::IntoIter<NodeReuseCandidate>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ReusableNodes {
    type Item = &'a NodeReuseCandidate;
    type IntoIter = core::slice::Iter<'a, NodeReuseCandidate>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl PartialEq<Vec<NodeReuseCandidate>> for ReusableNodes {
    fn eq(&self, other: &Vec<NodeReuseCandidate>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<[NodeReuseCandidate]> for ReusableNodes {
    fn eq(&self, other: &[NodeReuseCandidate]) -> bool {
        self.0.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[NodeReuseCandidate; N]> for ReusableNodes {
    fn eq(&self, other: &[NodeReuseCandidate; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

/// Whether [`NodeReuseMemo`] is active for the current program group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReuseToggle {
    /// Single-request group; node reuse is inactive.
    Disabled,
    /// Multi-request group; node reuse is active.
    Enabled,
}

/// Outcome of attempting to admit a repeat entry under the cell and row budgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoAdmission {
    /// Entry fit within per-entry, session, and answer-row caps and was retained.
    Admitted,
    /// Entry exceeded a cap; no session budget was consumed.
    Rejected,
}

/// Borrowed candidate evaluation offered to `try_remember`.
#[derive(Debug)]
pub struct MemoCandidate<'a, S>
where
    S: Tables,
{
    /// Repeat scope key.
    pub(crate) scope: WorkScope,
    /// Carried frontier input tables in crossing order.
    pub(crate) inputs: &'a [CarriedMemoTable<S::Table>],
    /// Project base tables in `RelationInput` order.
    pub(crate) project: &'a [ProjectMemoTable<S::Table>],
    /// Bound host tables in `HostedNumber` order.
    pub(crate) hosted: &'a [HostedMemoTable<S::Table>],
    /// Emitted node output table retained without copying cells.
    pub(crate) output: &'a S::Table,
    /// Number of candidate answer rows produced.
    pub(crate) answer_rows: Count,
}

/// One remembered cross-file evaluation keyed by `(WorkScope, inputs, project, hosted)`.
pub(crate) struct RememberedEvaluation<S>
where
    S: Tables,
{
    /// Carried frontier input tables in crossing order.
    pub inputs: Vec<CarriedMemoTable<S::Table>>,
    /// Project base tables in `RelationInput` order.
    pub project: Vec<ProjectMemoTable<S::Table>>,
    /// Bound host tables in `HostedNumber` order.
    pub hosted: Vec<HostedMemoTable<S::Table>>,
    /// Emitted node output table retained without copying cells.
    pub output: S::Table,
}

/// Cross-request memo of complete cross-file rule evaluations bounded by per-entry and session
/// cell budgets (`4,096` / `16,384` cells, `32` answer rows).
pub struct EvaluatedMemo<S>
where
    S: Tables,
{
    /// Remembered evaluations grouped by [`WorkScope`].
    pub(crate) entries: FxHashMap<WorkScope, Vec<RememberedEvaluation<S>>>,
    /// Cumulative cell budget spent across all admitted entries in this session.
    pub(crate) cells: Count,
    /// Count of repeat hits observed.
    pub(crate) hits: Count,
}

/// Key for one reusable intermediate node result within a prepared program group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ReuseKey {
    /// Plan node ordinal in the group's `PreparedProgram`.
    pub node: PlanNodeId,
    /// Dependency mask (`HOST` / `INVENTORY`).
    pub deps: ReuseDeps,
    /// Normalized scope (`binding` zeroed when `!HOST`, all zeroed when `NONE`).
    pub scope: WorkScope,
}

/// One cached intermediate node entry paired with host tables when `HostScoped`.
pub(crate) struct RememberedNode<S>
where
    S: Tables,
{
    /// Bound host tables in `HostedNumber` order (empty for `Constant` and `InventoryOnly` nodes).
    pub hosted: Vec<HostedMemoTable<S::Table>>,
    /// Cached intermediate node output table.
    pub table: S::Table,
}

/// Per-group memo seeding small intermediate node tables across requests via `FileBuffers::seed`.
pub struct NodeReuseMemo<S>
where
    S: Tables,
{
    /// Enabled only when a group serves more than one request.
    pub(crate) toggle: ReuseToggle,
    /// Cached intermediate node tables bounded by `REUSE_ENTRY_LIMIT` (512).
    pub(crate) rows: FxHashMap<ReuseKey, Vec<RememberedNode<S>>>,
    /// Total entries stored across all buckets in `rows`.
    pub(crate) entry_count: Count,
}

/// No matching materialization is retained for the requested scope.
#[derive(Clone, Copy, Debug)]
pub enum MemoMiss {
    /// Reuse is disabled for these dependencies.
    Ineligible,
    /// No entries were admitted for this key.
    UnknownScope,
    /// Retained tables differ from the requested inputs.
    DifferentInputs,
}
