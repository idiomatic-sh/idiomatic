//! Pure Stage-2 relation, cell, hit, and compiled program data contracts.

use super::concepts::ir::schema::CompiledCompareClause;
use crate::direct_match::concepts::program_ir::schema::FactRead;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{DirectProgram, NodeIdentity, RuleOrdinal};
use ryo_language::{ByteSpan, Offset};
use ryo_plan::compare_plan::types::{CompareCellType, ExtractExpr};
use std::cmp::Ordering;

/// One typed cell stored in a Stage-2 relation row or emitted in a `EvalHit`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EvalCell {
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
    /// Stage-1 node/token witness identity preserving hit cardinality across Stage-2 deduplication.
    Witness(NodeIdentity),
}

/// One typed row inside a `RelationSet`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EvalRow {
    /// Positional cells aligned with `RelationSet::columns`.
    pub cells: Box<[EvalCell]>,
}

/// In-memory set of typed rows for one extracted or hosted relation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelationSet {
    /// Relation name.
    pub name: Box<str>,
    /// Ordered column names.
    pub columns: Box<[Box<str>]>,
    /// Rows belonging to this relation.
    pub rows: Vec<EvalRow>,
}

/// Optional byte span attached to a `EvalHit` (zero bare `Option`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HitSpan {
    /// Finding applies to the whole file without a byte range.
    FileOnly,
    /// Finding targets a specific byte range within `EvalHit::file`.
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

/// Internal Stage-1 witness identity preserved through Stage-2 deduplication.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HitWitness {
    /// No Stage-1 witness identity attached.
    None,
    /// Originating Stage-1 node/token witness identity.
    Identity(NodeIdentity),
}

/// One deterministically ordered finding emitted by Stage-2 `CompareServicePort`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EvalHit {
    /// Zero-based rule ordinal inside the compiled pack.
    pub rule: RuleOrdinal,
    /// Repository-relative logical file path.
    pub file: Box<str>,
    /// Optional byte span within `file`.
    pub span: HitSpan,
    /// Deterministic structured key-value payload cells emitted by the rule.
    pub cells: Box<[(Box<str>, EvalCell)]>,
    /// Internal Stage-1 witness identity preserving distinct witnesses that emit the same span.
    pub witness: HitWitness,
}

/// Ordered list of deterministically sorted findings emitted by `CompareServicePort`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvalHitList(pub Vec<EvalHit>);

/// Ordered list of materialized `RelationSet`s produced from Stage-1 extracted rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelationSetList(pub Vec<RelationSet>);

/// Ordered list of Stage-1 extracted rows across a file or batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedRowList(pub Vec<ExtractedRow>);

/// One row extracted during Stage-1 per-file execution tagged with its target relation index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedRow {
    /// Zero-based index into `ExtractProgram::relations`.
    pub relation_index: usize,
    /// Extracted row cells.
    pub row: EvalRow,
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

/// Immutable compiled Stage-2 comparison program shared across executions.
#[derive(Clone, Debug)]
pub struct EvalProgram {
    /// Unique validated relation names referenced by this program (indexed by `RelationId`).
    pub(crate) relations: Box<[Box<str>]>,
    /// Compiled comparison clauses across all rules in the pack.
    pub(crate) clauses: Box<[CompiledCompareClause]>,
}
