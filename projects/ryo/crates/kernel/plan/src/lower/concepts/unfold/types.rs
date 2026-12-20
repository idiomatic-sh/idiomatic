//! Internal records for 1-to-1 base-projection unfolding, view pushdown, and join reassociation.
use crate::lower::types::MergeKeys;
use crate::lower::types::ProjectedColumns;
use rustc_hash::FxHashMap;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::Presence;

/// Native unique key column of an underlying tree relation, if present.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UniqueKey {
    /// Native relation has a guaranteed per-file unique key column.
    Named(NameText<'static>),
    /// Relation has no known native unique key.
    Absent,
}

impl UniqueKey {
    /// Look up the native unique key for `rel_idx` inside [`MergeKeys`].
    pub(super) fn lookup(keys: &MergeKeys, rel_idx: usize) -> Self {
        match keys.0.get(rel_idx).copied().flatten() {
            Some(name) => Self::Named(name),
            None => Self::Absent,
        }
    }

    /// Borrow the unique key column name when present.
    pub(super) fn as_str(self) -> Option<&'static str> {
        match self {
            Self::Named(name) => Some(name.into()),
            Self::Absent => None,
        }
    }
}

/// Whether an unfolded base projection preserves exact column names and column order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum IdentityStatus {
    /// Emits every base column in identical order under identical names.
    StrictIdentity,
    /// Reorders, renames, or drops at least one base column.
    Projected,
}

/// Unfolded base-projection summary recorded for one unfiltered `Select(Base, ..., Every)` step.
pub(super) struct BaseProj {
    /// Underlying `Base` step.
    pub base_step: StepNumber,
    /// Index of the underlying relation in `Plan::relations`.
    pub relation_index: Count,
    /// Mapping from projected output column name to underlying base column name.
    pub col_map: ProjectedColumns,
    /// Number of projected columns emitted by the intermediate step.
    pub mid_width: Count,
    /// Whether the projection emits all columns of the base relation.
    pub full_width: Presence,
    /// Whether the projection is an exact order-and-name identity over `Base`.
    pub identity: IdentityStatus,
    /// Native unique key column of the underlying relation, if any.
    pub unique_key: UniqueKey,
}

/// Which input side of a two-source base join owns a projected column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum ViewSide {
    /// Left input (`sources[0]`).
    Left,
    /// Right input (`sources[1]`).
    Right,
}

/// Column provenance inside a two-source base join view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ViewColumnOrigin {
    /// Source side owning the column.
    pub side: ViewSide,
    /// Underlying column name on that side.
    pub column: ColumnName,
}

/// Expression purity classification for safe predicate reordering and pushdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FilterPurity {
    /// Pure/total expression that cannot fault on reordering.
    Pure,
    /// Expression that may fault or invoke non-total calls.
    Impure,
}

/// Selectivity classification for single-side filter predicates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FilterKind {
    /// Only negative predicates (`!=`, `not in`, `not (= | in)`).
    NegativeOnly,
    /// Contains at least one positive literal equality or membership constraint.
    Positive,
    /// Other non-negative constraint (e.g. inequality ordering or complex predicate).
    Other,
}

/// Multiplicity observability of a step's downstream readers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MultiplicitySafety {
    /// All transitive readers are multiplicity-blind and the step is not emitted.
    Blind,
    /// At least one reader may observe row multiplicity or emit rows directly.
    Observing,
}

/// Locality proof for a candidate driver step in join reassociation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LocalityStatus {
    /// All transitive base inputs are per-file catalog relations without cross-file operators.
    PerFile,
    /// May read project-wide, hosted, declared, or observation relations.
    NonLocal,
}

/// Broad two-source `Base ⋈ Base` view eligible for downstream `Select(src=1)` predicate pushdown.
pub(super) struct BaseJoinView {
    /// Left `Base` step.
    pub left_step: StepNumber,
    /// Right `Base` step.
    pub right_step: StepNumber,
    /// Left source alias written on the view.
    pub left_alias: SourceAlias,
    /// Right source alias written on the view.
    pub right_alias: SourceAlias,
    /// Left base unique key column.
    pub left_key: UniqueKey,
    /// Right base unique key column.
    pub right_key: UniqueKey,
    /// Mapping from view output column name to `(side, base_column)`.
    pub col_map: FxHashMap<ColumnName, ViewColumnOrigin>,
    /// View condition expression.
    pub condition: PlanExpression,
    /// Whether the view equijoins on the right side's unique key.
    pub eq_on_right_key: Presence,
    /// Whether the view equijoins on the left side's unique key.
    pub eq_on_left_key: Presence,
    /// Whether the view itself retains a guaranteed unique key of the join.
    pub preserves_unique_key: Presence,
    /// Whether the view already has a positive single-side literal filter on either base.
    pub has_any_positive_filter: Presence,
    /// Whether the left base has a `kind` column without a positive filter in the view.
    pub left_unfiltered_kind: Presence,
    /// Whether the right base has a `kind` column without a positive filter in the view.
    pub right_unfiltered_kind: Presence,
}

/// One side of a broad `A ⋈ B` view resolved to its native per-file `Base` and optional weak filter.
#[derive(Debug)]
pub(super) struct BroadBaseInput {
    /// Native `Base` step.
    pub base_step: StepNumber,
    /// Index into `Plan::relations`.
    pub rel_index: Count,
    /// Native unique key column of the base relation.
    pub unique_key: UniqueKey,
    /// Mapping from view-input column name to underlying base column name.
    pub col_map: ProjectedColumns,
    /// Optional weak negative-only filter from a `Select(Base, ..., Tested)` wrapper.
    pub extra_condition: RowCondition,
}

/// Equijoin bridge connecting the two sides of a broad `A ⋈ B` view.
#[derive(Clone, Debug)]
pub(super) struct EquijoinBridge {
    /// Equijoined base column on the left side.
    pub left_col: ColumnName,
    /// Equijoined base column on the right side.
    pub right_col: ColumnName,
}

/// Broad `A ⋈ B` view eligible for join reassociation with a selective per-file driver `T`.
#[derive(Debug)]
pub(super) struct ReassocView {
    /// Left native base side.
    pub left: BroadBaseInput,
    /// Right native base side.
    pub right: BroadBaseInput,
    /// Mapping from view output column name to `(side, base_column)`.
    pub col_map: FxHashMap<ColumnName, ViewColumnOrigin>,
    /// View condition conjuncts rewritten onto canonical `$l` / `$r` base aliases.
    pub view_conjuncts: Vec<PlanExpression>,
    /// Equijoin bridge between left and right base columns.
    pub bridge: EquijoinBridge,
    /// View output column name carrying the guaranteed unique key of `left ⋈ right`.
    pub unique_key_output: ColumnName,
}
