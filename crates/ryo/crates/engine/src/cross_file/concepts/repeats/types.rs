//! Repeat evaluation memo and intermediate node reuse types.

use crate::cross_file::concepts::last_reader::types::WorkScope;
use rustc_hash::FxHashMap;
use ryo_operators::{HostedNumber, InputNumber, PlanNodeId, RelationInput};
use ryo_table::{Count, Tables};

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
pub(crate) struct ReuseDeps(u8);

impl ReuseDeps {
    /// Empty dependency mask (pure constant node).
    pub(crate) const NONE: Self = Self(0_u8);
    /// Node depends on host tables.
    pub(crate) const HOST: Self = Self(1_u8);
    /// Node depends on the file inventory (`filesystem.file`).
    pub(crate) const INVENTORY: Self = Self(2_u8);
    /// Node depends on variable carried/project inputs (not reuse-safe).
    pub(crate) const VARIABLE: Self = Self(4_u8);
    /// Node was already restored from carried inputs in this request.
    pub(crate) const RESTORED: Self = Self(8_u8);

    /// Combines two dependency masks.
    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Classifies how this dependency mask participates in [`NodeReuseMemo`].
    pub(crate) const fn disposition(self) -> ReuseDisposition {
        if (self.0 & (Self::VARIABLE.0 | Self::RESTORED.0)) != 0_u8 {
            ReuseDisposition::Unreusable
        } else if self.0 == 0_u8 {
            ReuseDisposition::Constant
        } else if (self.0 & Self::HOST.0) == 0_u8 {
            ReuseDisposition::InventoryOnly
        } else {
            ReuseDisposition::HostScoped
        }
    }
}

/// Carried frontier table paired with its [`InputNumber`] for repeat memo comparison.
#[derive(Clone)]
pub(crate) struct CarriedMemoTable<T> {
    /// Crossing input ordinal.
    pub input: InputNumber,
    /// Stored frontier table handle.
    pub table: T,
}

/// Project base table paired with its [`RelationInput`] for repeat memo comparison.
#[derive(Clone)]
pub(crate) struct ProjectMemoTable<T> {
    /// Relation input ordinal.
    pub input: RelationInput,
    /// Stored project table handle.
    pub table: T,
}

/// Host table paired with its [`HostedNumber`] for repeat and node-reuse memo comparison.
#[derive(Clone)]
pub(crate) struct HostedMemoTable<T> {
    /// Hosted table ordinal.
    pub number: HostedNumber,
    /// Stored host table handle.
    pub table: T,
}

/// Candidate plan node eligible for [`NodeReuseMemo`] caching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NodeReuseCandidate {
    /// Plan node ordinal.
    pub node: PlanNodeId,
    /// Dependency mask of `node`.
    pub deps: ReuseDeps,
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
pub(crate) enum MemoAdmission {
    /// Entry fit within per-entry, session, and answer-row caps and was retained.
    Admitted,
    /// Entry exceeded a cap; no session budget was consumed.
    Rejected,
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
pub(crate) struct EvaluatedMemo<S>
where
    S: Tables,
{
    /// Remembered evaluations grouped by [`WorkScope`].
    pub entries: FxHashMap<WorkScope, Vec<RememberedEvaluation<S>>>,
    /// Cumulative cell budget spent across all admitted entries in this session.
    pub cells: Count,
    /// Count of repeat hits observed.
    pub hits: Count,
}

impl<S> Default for EvaluatedMemo<S>
where
    S: Tables,
{
    fn default() -> Self {
        Self {
            entries: FxHashMap::default(),
            cells: Count::from(0_usize),
            hits: Count::from(0_usize),
        }
    }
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
pub(crate) struct NodeReuseMemo<S>
where
    S: Tables,
{
    /// Enabled only when a group serves more than one request.
    pub toggle: ReuseToggle,
    /// Cached intermediate node tables bounded by `REUSE_ENTRY_LIMIT` (512).
    pub rows: FxHashMap<ReuseKey, Vec<RememberedNode<S>>>,
    /// Total entries stored across all buckets in `rows`.
    pub entry_count: Count,
}

impl<S> NodeReuseMemo<S>
where
    S: Tables,
{
    /// Creates a new reuse memo, enabled only when `request_count > 1`.
    #[must_use = "Pass NodeReuseMemo across requests in the same program group."]
    pub(crate) fn new(request_count: Count) -> Self {
        Self {
            toggle: if usize::from(request_count) > 1_usize {
                ReuseToggle::Enabled
            } else {
                ReuseToggle::Disabled
            },
            rows: FxHashMap::default(),
            entry_count: Count::from(0_usize),
        }
    }
}
