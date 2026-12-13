//! Combine and normalize clause lists while preserving safe prerequisites.

use crate::screen::concepts::clauses::types::RawClause;

/// Combine and normalize clause lists while preserving safe prerequisites.
pub(crate) trait ClauseAlgebra {
    /// Merges all clauses from `other`, keeping canonical order and capping at [`CLAUSE_CAP`].
    fn include(&mut self, other: &Self);

    /// Appends one clause and re-normalizes.
    fn push_clause(&mut self, clause: RawClause);

    /// Combines two union branches into disjunctive requirements when both branches are constrained:
    /// preserves every clause shared by both branches plus the disjunction of the smallest differing pair.
    #[must_use = "Use the combined ClauseList for a union step's file prerequisites."]
    fn either(&self, other: &Self) -> Self;
}
