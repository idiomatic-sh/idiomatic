//! Pure Stage-2 relation, cell, hit, and compiled program data contracts.

use super::errors::CompareExecError;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::concepts::vm_ir::search::CompiledTextRegex;
use crate::direct_match::schema::internal::FactRead;
use crate::direct_match::schema::{DirectProgram, RuleOrdinal};
use rustc_hash::FxHashSet;
use ryo_language::{ByteSpan, Flag, Offset};
use ryo_plan::compare_plan::types::{
    CompareCellType, CompareColumnRef, CompareDistinct, CompareEmitAnchor, ExtractExpr,
};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_table::table::types::Count;
use std::cmp::Ordering;

/// One typed cell stored in a Stage-2 relation row or emitted in a `CompareHit`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CompareCell {
    /// Missing / undefined scalar value (e.g. failed `capture`/`strip_prefix` or overflow).
    Absent,
    /// UTF-8 string value.
    Text(Box<str>),
    /// Signed 64-bit integer value.
    Number(i64),
    /// Repository-relative logical file path.
    File(Box<str>),
    /// File-qualified byte span.
    Span {
        /// Repository-relative logical file path.
        file: Box<str>,
        /// Inclusive UTF-8 start byte offset.
        start: Offset,
        /// Exclusive UTF-8 end byte offset.
        end: Offset,
    },
}

/// One typed row inside a `RelationTable`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompareRow {
    /// Positional cells aligned with `RelationTable::columns`.
    pub cells: Box<[CompareCell]>,
}

/// In-memory table of typed rows for one extracted or hosted relation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelationTable {
    /// Relation name.
    pub name: Box<str>,
    /// Ordered column names.
    pub columns: Box<[Box<str>]>,
    /// Rows belonging to this relation.
    pub rows: Vec<CompareRow>,
}

/// Optional byte span attached to a `CompareHit` (zero bare `Option`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HitSpan {
    /// Finding applies to the whole file without a byte range.
    FileOnly,
    /// Finding targets a specific byte range within `CompareHit::file`.
    Range(ByteSpan),
}

impl Ord for HitSpan {
    fn cmp(&self, other: &Self) -> Ordering {
        match (*self, *other) {
            (Self::FileOnly, Self::FileOnly) => Ordering::Equal,
            (Self::FileOnly, Self::Range(_)) => Ordering::Less,
            (Self::Range(_), Self::FileOnly) => Ordering::Greater,
            (Self::Range(lhs), Self::Range(rhs)) => {
                (lhs.start.0, lhs.end.0).cmp(&(rhs.start.0, rhs.end.0))
            }
        }
    }
}

impl PartialOrd for HitSpan {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// One deterministically ordered finding emitted by Stage-2 `CompareServicePort`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompareHit {
    /// Zero-based rule ordinal inside the compiled pack.
    pub rule: RuleOrdinal,
    /// Repository-relative logical file path.
    pub file: Box<str>,
    /// Optional byte span within `file`.
    pub span: HitSpan,
    /// Deterministic structured key-value payload cells emitted by the rule.
    pub cells: Box<[(Box<str>, CompareCell)]>,
}

/// One row extracted during Stage-1 per-file execution tagged with its target relation index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedRow {
    /// Zero-based index into `ExtractProgram::relations`.
    pub relation_index: usize,
    /// Extracted row cells.
    pub row: CompareRow,
}

/// Dense validated relation identifier indexing `CompareProgram::relations`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RelationId(pub(crate) usize);

/// Dense hoisted subquery identifier indexing `CompiledCompareClause::subqueries`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SubqueryId(pub(crate) usize);

/// Dense hoisted cycle-check identifier indexing `CompiledCompareClause::cycles`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CycleId(pub(crate) usize);

/// Compiled column projection inside one `CompiledExtractSpec`.
#[derive(Clone, Debug)]
pub(crate) struct CompiledExtractColumn {
    /// Expected output cell type.
    pub(crate) cell_type: CompareCellType,
    /// Lowered scalar or span expression.
    pub(crate) expr: ExtractExpr,
    /// Precompiled regexes used by `CountMatches` / `DistinctMatches` inside `expr`.
    pub(crate) regexes: Box<[CompiledRegex]>,
    /// Provider syntax facts required to evaluate `expr`.
    pub(crate) reads: Box<[FactRead]>,
}

/// Compiled Stage-1 extraction specification aligned with one `DirectProgram` rule ordinal.
#[derive(Clone, Debug)]
pub struct CompiledExtractSpec {
    /// Zero-based index into `ExtractProgram::relations`.
    pub(crate) relation_index: usize,
    /// Ordered compiled column projections.
    pub(crate) columns: Box<[CompiledExtractColumn]>,
}

/// Name and column header for one relation produced by an `ExtractProgram`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractRelationHeader {
    /// Relation name.
    pub name: Box<str>,
    /// Ordered column names.
    pub columns: Box<[Box<str>]>,
}

/// Compiled Stage-1 extraction program sharing `DirectProgram` screening, trie dispatch, and VM matching.
#[derive(Clone, Debug)]
pub struct ExtractProgram {
    /// Underlying screened Stage-1 `DirectProgram`.
    pub(crate) direct: DirectProgram,
    /// Relation headers produced by this program.
    pub(crate) relations: Box<[ExtractRelationHeader]>,
    /// Per-rule-ordinal column projections (`specs[rule.0]`).
    pub(crate) specs: Box<[CompiledExtractSpec]>,
}

impl ExtractProgram {
    /// Construct an empty extraction program backed by an empty `DirectProgram`.
    #[must_use]
    pub fn empty(direct: DirectProgram) -> Self {
        Self {
            direct,
            relations: Box::new([]),
            specs: Box::new([]),
        }
    }

    /// Report whether this program contains zero Stage-1 extraction specs.
    #[must_use]
    pub fn is_empty(&self) -> Flag {
        if self.specs.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Borrow the declared output relation headers in deterministic order.
    #[must_use]
    pub fn relations(&self) -> &[ExtractRelationHeader] {
        &self.relations
    }

    /// Partition extracted rows (collected across one or more files/workers) into `RelationTable`s.
    ///
    /// # Errors
    /// Returns `CompareExecError::InvalidRelationIndex` if any extracted row targets an
    /// out-of-bounds relation index, or `CompareExecError::ColumnOutOfBounds` if a row's cell
    /// count disagrees with the declared relation schema.
    pub fn build_tables(
        &self,
        rows: &[ExtractedRow],
    ) -> Result<Vec<RelationTable>, CompareExecError> {
        let mut tables: Vec<RelationTable> = self
            .relations
            .iter()
            .map(|header| RelationTable {
                name: header.name.clone(),
                columns: header
                    .columns
                    .iter()
                    .map(|col| Box::from(col.as_ref()))
                    .collect(),
                rows: Vec::new(),
            })
            .collect();
        for extracted in rows {
            push_extracted_row(&mut tables, extracted)?;
        }
        Ok(tables)
    }
}

/// Validate and append one `ExtractedRow` into its target `RelationTable`.
fn push_extracted_row(
    tables: &mut [RelationTable],
    extracted: &ExtractedRow,
) -> Result<(), CompareExecError> {
    let Some(table) = tables.get_mut(extracted.relation_index) else {
        return Err(CompareExecError::InvalidRelationIndex);
    };
    if extracted.row.cells.len() != table.columns.len() {
        return Err(CompareExecError::ColumnOutOfBounds);
    }
    table.rows.push(extracted.row.clone());
    Ok(())
}

/// Precompiled Stage-2 scalar expression (zero regex compilation during execution).
#[derive(Clone, Debug)]
pub(crate) enum CompiledCompareExpr {
    /// Read one column from a bound relation row.
    Column(CompareColumnRef),
    /// Constant UTF-8 text literal.
    Text(Box<str>),
    /// Constant signed 64-bit integer literal.
    Number(i64),
    /// Tuple of compiled scalar expressions.
    Tuple(Box<[Self]>),
    /// Concatenate two text expressions.
    Concat(Box<Self>, Box<Self>),
    /// Extract capture group 1 (or group 0 when ungrouped) via precompiled regex.
    Capture(Box<Self>, Box<CompiledTextRegex>),
    /// Lowercase a text expression.
    Lower(Box<Self>),
    /// Strip an exact prefix.
    StripPrefix(Box<Self>, Box<str>),
    /// Strip an exact suffix.
    StripSuffix(Box<Self>, Box<str>),
    /// Unicode character length.
    CharLen(Box<Self>),
    /// Natural sort key encoding embedded ASCII digit runs.
    NaturalKey(Box<Self>),
    /// Checked integer addition.
    Add(Box<Self>, Box<Self>),
    /// Checked integer subtraction.
    Subtract(Box<Self>, Box<Self>),
}

/// Pre-indexed right-hand matcher for regex, glob, or membership comparisons.
#[derive(Clone, Debug)]
pub(crate) enum CompiledCompareMatcher {
    /// Direct scalar comparison (`=`, `!=`, `<`, `<=`, `>`, `>=`, `starts_with`, `ends_with`).
    Scalar(CompiledCompareExpr),
    /// Precompiled regex (`matches`, `excludes`, `glob`, `not glob`).
    Regex(Box<CompiledTextRegex>),
    /// Empty glob set that matches zero strings (positive `glob` is false, `not glob` is true).
    NeverMatch,
    /// Pre-indexed exact string set (`in`, `not in`).
    TextSet(Box<FxHashSet<Box<str>>>),
    /// Pre-indexed exact integer set (`in`, `not in`).
    NumberSet(Box<FxHashSet<i64>>),
    /// Pre-indexed length-prefixed string tuple set (`in`, `not in`).
    TupleSet(Box<FxHashSet<Box<[u8]>>>),
}

/// Precompiled scalar comparison.
#[derive(Clone, Debug)]
pub(crate) struct CompiledCompareComparison {
    /// Left operand.
    pub(crate) left: CompiledCompareExpr,
    /// Comparison operator.
    pub(crate) comparison: Comparison,
    /// Right operand or pre-indexed matcher.
    pub(crate) matcher: CompiledCompareMatcher,
}

/// Precompiled boolean predicate tree probing immutable prebuilt indexes (zero per-row index builds).
#[derive(Clone, Debug)]
pub(crate) enum CompiledComparePred {
    /// Always true.
    True,
    /// Logical conjunction.
    And(Box<Self>, Box<Self>),
    /// Logical disjunction.
    Or(Box<Self>, Box<Self>),
    /// Precompiled scalar comparison.
    Compare(CompiledCompareComparison),
    /// Probe one prebuilt hoisted antijoin, semijoin, or group-count index.
    Subquery(SubqueryId),
    /// Probe one prebuilt hoisted Tarjan SCC cycle check.
    Cycle(CycleId),
}

/// One equi-join key pair `(probe_expr, build_expr)` connecting already-joined bindings to a new binding.
#[derive(Clone, Debug)]
pub(crate) struct CompiledJoinKeyPair {
    /// Expression evaluated against already-joined outer bindings.
    pub(crate) probe_expr: CompiledCompareExpr,
    /// Expression evaluated against the newly indexed relation row.
    pub(crate) build_expr: CompiledCompareExpr,
}

/// Execution mode for a hash-indexed join step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JoinStepMode {
    /// Right binding is referenced downstream; materialize matching pairs.
    InnerJoin,
    /// Right binding is never referenced after this step; deduplicate/semi-join without pair blowup.
    SemiJoin,
}

/// One O(N + M) hash-indexed equi-join step connecting a new binding into the active join tuple.
#[derive(Clone, Debug)]
pub(crate) struct CompiledJoinStep {
    /// Target binding slot index (`0..binding_count`).
    pub(crate) right_binding: Count,
    /// Target validated relation ID.
    pub(crate) right_relation: RelationId,
    /// Inner join vs deduplicated semi-join mode.
    pub(crate) mode: JoinStepMode,
    /// Single-binding filters evaluated while building the hash table.
    pub(crate) right_local_filters: Vec<CompiledComparePred>,
    /// One or more non-constant equi-join key pairs (never empty).
    pub(crate) key_pairs: Vec<CompiledJoinKeyPair>,
    /// Multi-binding residual predicates evaluated eagerly after probing this step.
    pub(crate) post_step_filters: Vec<CompiledComparePred>,
    /// Already-bound slots that become dead immediately after this step and are cleared + deduplicated.
    pub(crate) clear_after: Box<[Count]>,
}

/// Polarity of a compiled `not exists` vs `exists` probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExistencePolarity {
    /// Require no matching inner row (`not exists`).
    Absent,
    /// Require at least one matching inner row (`exists`).
    Present,
}

/// Precompiled hash-indexed antijoin (`not exists`) or semijoin (`exists`).
#[derive(Clone, Debug)]
pub(crate) struct CompiledAntijoin {
    /// Polarity (`Absent` for `not exists`, `Present` for `exists`).
    pub(crate) polarity: ExistencePolarity,
    /// Inner validated relation ID.
    pub(crate) relation: RelationId,
    /// Binding index used by the inner row inside `inner_local_filters` / `residual` / `build_expr`.
    pub(crate) inner_binding: Count,
    /// Filters referencing only the inner binding (evaluated once during hash build).
    pub(crate) inner_local_filters: Box<[CompiledComparePred]>,
    /// Correlated equi-join keys (empty only when `correlated == Flag::Lowered`).
    pub(crate) key_pairs: Box<[CompiledJoinKeyPair]>,
    /// Residual correlated predicates checked only within the matching hash bucket.
    pub(crate) residual: Box<[CompiledComparePred]>,
    /// Whether this probe correlates with outer bindings.
    pub(crate) correlated: Flag,
}

/// Precompiled single-pass O(N) hash-bucketed group-count predicate.
#[derive(Clone, Debug)]
pub(crate) struct CompiledGroupCount {
    /// Inner validated relation ID.
    pub(crate) relation: RelationId,
    /// Binding index used by the inner row.
    pub(crate) inner_binding: Count,
    /// Optional distinct column index on the inner relation.
    pub(crate) distinct: CompareDistinct,
    /// Filters referencing only the inner binding (evaluated once during aggregation).
    pub(crate) inner_local_filters: Box<[CompiledComparePred]>,
    /// Correlated equi-join keys (empty only when `correlated == Flag::Lowered`).
    pub(crate) key_pairs: Box<[CompiledJoinKeyPair]>,
    /// Residual correlated predicates checked only within the matching hash bucket.
    pub(crate) residual: Box<[CompiledComparePred]>,
    /// Whether this aggregation correlates with outer bindings.
    pub(crate) correlated: Flag,
    /// Numeric comparison operator against `rhs`.
    pub(crate) comparison: Comparison,
    /// Right-hand numeric expression evaluated against outer bindings.
    pub(crate) rhs: CompiledCompareExpr,
}

/// One hoisted subquery specification built once per clause execution in topological post-order.
#[derive(Clone, Debug)]
pub(crate) enum CompiledSubquery {
    /// Hash-indexed antijoin or semijoin.
    Antijoin(CompiledAntijoin),
    /// Hash-bucketed group-count aggregate.
    GroupCount(CompiledGroupCount),
}

/// Precompiled Tarjan SCC directed-graph cycle check (`cyclic(...)`).
#[derive(Clone, Debug)]
pub(crate) struct CompiledCycleSpec {
    /// Edge relation validated ID.
    pub(crate) edge_relation: RelationId,
    /// Source vertex column index.
    pub(crate) src_column: Count,
    /// Destination vertex column index.
    pub(crate) dst_column: Count,
    /// Starting vertex expression evaluated on outer bindings.
    pub(crate) from_expr: CompiledCompareExpr,
    /// Target vertex expression evaluated on outer bindings.
    pub(crate) to_expr: CompiledCompareExpr,
}

/// One precompiled output field attached to each `CompareHit`.
#[derive(Clone, Debug)]
pub(crate) struct CompiledEmitField {
    /// Output field key.
    pub(crate) name: Box<str>,
    /// Expression computing the emitted cell.
    pub(crate) expr: CompiledCompareExpr,
}

/// One compiled Stage-2 comparison clause inside a `CompareProgram`.
#[derive(Clone, Debug)]
pub(crate) struct CompiledCompareClause {
    /// Zero-based rule ordinal owning this clause.
    pub(crate) rule: RuleOrdinal,
    /// Total number of outer relation bindings (`>= 1`).
    pub(crate) binding_count: Count,
    /// Seed binding index (`0..binding_count`) scanned first (chosen from emit anchor for semi-join optimality).
    pub(crate) seed_binding: Count,
    /// Validated relation ID for `seed_binding`.
    pub(crate) seed_relation: RelationId,
    /// Local filters pushed down to `seed_binding`.
    pub(crate) seed_local_filters: Box<[CompiledComparePred]>,
    /// Ordered hash-indexed equi-join steps joining remaining bindings.
    pub(crate) join_steps: Box<[CompiledJoinStep]>,
    /// All hoisted subqueries (top-level and nested inside `Or`/`And`/filters) in topological post-order.
    pub(crate) subqueries: Box<[CompiledSubquery]>,
    /// All hoisted cycle checks (top-level and nested inside `Or`/`And`/subqueries/filters).
    pub(crate) cycles: Box<[CompiledCycleSpec]>,
    /// Top-level subquery IDs evaluated as conjuncts after joins.
    pub(crate) top_subqueries: Box<[SubqueryId]>,
    /// Top-level cycle IDs evaluated as conjuncts after joins.
    pub(crate) top_cycles: Box<[CycleId]>,
    /// Remaining top-level predicates evaluated after join steps.
    pub(crate) residual_predicates: Box<[CompiledComparePred]>,
    /// Anchor column supplying `(file, span)` for emitted `CompareHit`s.
    pub(crate) anchor: CompareEmitAnchor,
    /// Structured payload fields attached to each `CompareHit`.
    pub(crate) fields: Box<[CompiledEmitField]>,
}

/// Immutable compiled Stage-2 comparison program shared across executions.
#[derive(Clone, Debug)]
pub struct CompareProgram {
    /// Unique validated relation names referenced by this program (indexed by `RelationId`).
    pub(crate) relations: Box<[Box<str>]>,
    /// Compiled comparison clauses across all rules in the pack.
    pub(crate) clauses: Box<[CompiledCompareClause]>,
}

impl CompareProgram {
    /// Report how many compiled comparison clauses are in this program.
    #[must_use]
    pub fn clause_count(&self) -> Count {
        Count(self.clauses.len())
    }
}
