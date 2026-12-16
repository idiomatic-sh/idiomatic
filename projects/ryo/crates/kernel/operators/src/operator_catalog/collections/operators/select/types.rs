//! Access paths and expressions retained by prepared selects.
use crate::compare::types::{LiteralWord, Scalar};
use crate::operator_catalog::errors::OperatorFault;
use crate::steps::types::SourceOrdinal;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use std::sync::Arc;

/// An original column identified by its source in the recipe.
#[derive(Clone, Copy)]
pub(crate) struct ProjectedColumn {
    /// Input in the authored source list.
    pub source: SourceOrdinal,
    /// Column in that input.
    pub column: ColumnNumber,
}

/// The positive equality or membership whose postings can be read before evaluating the rest of the condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Candidates {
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
}

/// Whether equal projected rows remain in encounter order or appear only once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Multiplicity {
    /// Emit each matching row.
    All,
    /// Emit the first instance of each projected row.
    Distinct,
}
