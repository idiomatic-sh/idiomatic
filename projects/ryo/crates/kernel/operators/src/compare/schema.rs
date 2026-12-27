//! Pure Stage-2 relation, cell, hit, and compiled program data contracts.

mod compiled;

pub(crate) use self::compiled::{
    CompiledAntijoin, CompiledCompareClause, CompiledCompareComparison, CompiledCompareExpr,
    CompiledCompareMatcher, CompiledComparePred, CompiledCycleSpec, CompiledEmitField,
    CompiledGroupCount, CompiledJoinKeyPair, CompiledJoinStep, CompiledSubquery, CycleId,
    ExistencePolarity, JoinStepMode, RelationId, SubqueryId,
};
use super::errors::CompareExecError;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::internal::FactRead;
use crate::direct_match::schema::{DirectProgram, RuleOrdinal};
use ryo_language::{ByteSpan, Flag, Offset};
use ryo_plan::compare_plan::types::{CompareCellType, ExtractExpr};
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
        let mut counts = vec![0_usize; self.relations.len()];
        for extracted in rows {
            let Some(count) = counts.get_mut(extracted.relation_index) else {
                return Err(CompareExecError::InvalidRelationIndex);
            };
            *count += 1_usize;
        }
        let mut tables: Vec<RelationTable> = self
            .relations
            .iter()
            .enumerate()
            .map(|(idx, header)| {
                let cap = match counts.get(idx) {
                    Some(&count) => count,
                    None => 0_usize,
                };
                RelationTable {
                    name: Box::from(header.name.as_ref()),
                    columns: header
                        .columns
                        .iter()
                        .map(|col| Box::from(col.as_ref()))
                        .collect(),
                    rows: Vec::with_capacity(cap),
                }
            })
            .collect();
        for extracted in rows {
            let Some(table) = tables.get_mut(extracted.relation_index) else {
                return Err(CompareExecError::InvalidRelationIndex);
            };
            if extracted.row.cells.len() != table.columns.len() {
                return Err(CompareExecError::ColumnOutOfBounds);
            }
            table
                .rows
                .extend_from_slice(std::slice::from_ref(&extracted.row));
        }
        Ok(tables)
    }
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
