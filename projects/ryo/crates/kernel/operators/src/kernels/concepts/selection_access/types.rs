//! Safe access paths for a compiled selection.
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Count};

/// Indexable part of the predicate, with no compiled expressions or caches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandidateSource {
    /// No indexable predicate is available.
    Scan,
    /// A column is constrained to one value.
    Literal {
        /// Input column.
        column: ColumnNumber,
        /// Required value.
        key: CellWord,
    },
    /// A column is constrained to a finite set of values.
    Member {
        /// Input column.
        column: ColumnNumber,
        /// Distinct values in the probe.
        keys: Count,
    },
    /// Equality permits probing a pair of source columns.
    Pair {
        /// First source column.
        left: ColumnNumber,
        /// Second source column.
        right: ColumnNumber,
    },
}

/// Whether the condition was admitted when binding the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PredicateAdmission {
    /// The predicate bound successfully.
    Admitted,
    /// The predicate carries a diagnostic for later evaluation.
    Deferred,
}

/// How to visit possible matches before evaluating the predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessPath {
    /// Visit every row.
    Scan,
    /// Use the available index if the compiler proved one safe.
    Probe,
}
