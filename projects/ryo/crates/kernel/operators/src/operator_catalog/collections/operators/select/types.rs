//! Access paths and expressions retained by prepared selects.
use crate::compare::types::{LiteralWord, Scalar};
use crate::operator_catalog::concepts::select_execution::schema::Fallibility;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::ColumnMask;
use crate::steps::types::SourceOrdinal;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord};
use std::sync::Arc;

/// An original column identified by its source in the recipe.
#[derive(Clone, Copy, Debug)]
pub struct ProjectedColumn {
    /// Input in the authored source list.
    pub source: SourceOrdinal,
    /// Column in that input.
    pub column: ColumnNumber,
}

/// The positive equality or membership whose postings can be read before evaluating the rest of the condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Candidates {
    /// Scan the source candidates in encounter order.
    All,
    /// Probe one source column for a fixed word.
    Literal {
        /// Ordinal of the tested column.
        column: ColumnNumber,
        /// Word requested by the equality predicate.
        key: CellWord,
    },
    /// Probe one source column for a set of literal words.
    Member {
        /// Ordinal of the tested column.
        column: ColumnNumber,
        /// Distinct literal words requested by the membership predicate.
        keys: Arc<[LiteralWord]>,
    },
    /// Probe one side of a two-source equality join.
    Pair {
        /// Join column in the first source.
        left: ColumnNumber,
        /// Join column in the second source.
        right: ColumnNumber,
    },
}

/// Precomputed sorted positive literal constraint on one `(source, column)` from a select condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BucketConstraint {
    /// Source ordinal constrained by the predicate.
    pub source: SourceOrdinal,
    /// Logical column constrained within `source`.
    pub column: ColumnNumber,
    /// Sorted distinct positive literal words required on `(source, column)`.
    pub words: Box<[LiteralWord]>,
}

/// Precomputed same-kind equality between columns of source 0 and source 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CrossEqualityKey {
    /// Column in source 0.
    pub left: ColumnNumber,
    /// Column in source 1.
    pub right: ColumnNumber,
    /// Shared cell kind of both columns.
    pub kind: CellKind,
}

/// Whether a source has any single-source indexable bucket filter in the select condition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SourceBucketHint {
    /// No single-source indexable bucket filter constrains this source.
    #[default]
    Absent,
    /// At least one single-source indexable literal/member filter constrains this source.
    Present,
}

/// Precomputed immutable access-plan summary derived once per `Selection` during preparation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SelectPlan {
    /// Whether the condition may fault and must not be reordered.
    pub fallibility: Fallibility,
    /// Bitmask of columns referenced in `condition` or `values` for source 0 and source 1.
    pub used_columns: [ColumnMask; 2],
    /// Precomputed positive literal constraints per `(source, column)` for O(1) bucket-scan checks.
    pub bucket_constraints: Box<[BucketConstraint]>,
    /// Precomputed cross-source equalities for O(1) native partner probe selection.
    pub cross_equalities: Box<[CrossEqualityKey]>,
    /// Precomputed per-source bucket filter presence for O(1) pair ordering.
    pub source_bucket_hints: [SourceBucketHint; 2],
}

#[derive(Debug)]
/// An immutable selection recipe and its bound scalar expressions.
pub(crate) struct Selection {
    /// A rejected literal reported at rule admission; row evaluation remains lazy.
    pub admission: Option<Box<OperatorFault>>,
    /// Candidate rows admitted by indexable equality constraints.
    pub candidates: Candidates,
    /// Expressions in projection order.
    pub values: Vec<Scalar>,
    /// Predicate evaluated against the selected rows.
    pub condition: Scalar,
    /// Keep only the first selected row of each value.
    pub multiplicity: Multiplicity,
    /// Precomputed static access summary shared across all files and worker forks.
    pub plan: Arc<SelectPlan>,
}

/// Whether equal projected rows remain in encounter order or appear only once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Multiplicity {
    /// Emit each matching row.
    All,
    /// Emit the first instance of each projected row.
    Distinct,
}
