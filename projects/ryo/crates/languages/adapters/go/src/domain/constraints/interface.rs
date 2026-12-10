//! Contract for the `constraints` domain concept.

use super::types::{At, Constraint, ConstraintBytes};
use crate::domain::file_view::types::WalkedTree;
use ryo_language::Position;

/// Operations for classifying Go build constraint comment directives.
pub(crate) trait Constraints {
    /// Classifies a single comment line as `GoBuild`, `PlusBuild`, or `Other`.
    fn written(&self, line: ConstraintBytes<'_>) -> Constraint;
    /// Classifies a comment starting at `start` of `source` according to `go/build` header rules.
    fn constraint(&self, source: ConstraintBytes<'_>, start: At) -> Constraint;
    /// Returns the directive kind bytes (`go:build`, `+build`, or empty) for `constraint`.
    fn kind_of(&self, constraint: Constraint) -> ConstraintBytes<'static>;
    /// Extracts the trimmed constraint expression following the directive prefix.
    fn argument<'a>(&self, line: ConstraintBytes<'a>) -> ConstraintBytes<'a>;
    /// Classifies the comment token at `at` in `tree`.
    fn constraint_at(&self, tree: &WalkedTree<'_>, at: Position) -> Constraint;
}
