//! Evaluate a bound predicate while the selected worker's dictionary is live.
use crate::compare::types::{BoundComparison, PredicateOutcome};
use ryo_table::table::types::{CellKind, CellWord};

/// Match a typed cell without recompiling the predicate or copying its dictionary.
pub trait ScalarMatchServicePort {
    /// The cell and its kind must belong to the file currently bound to the matcher.
    fn matched(&self, kind: CellKind, word: CellWord, test: &BoundComparison) -> PredicateOutcome;
}
