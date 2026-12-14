//! Contract for the `constraints` domain concept.

use super::types::{At, Constraint, ConstraintBytes};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use ryo_language::{NameText, Position};

/// Operations for classifying Go build constraint comment directives.
pub(crate) trait ConstraintsServicePort {
    /// Classifies a single comment line as `GoBuild`, `PlusBuild`, or `Other`.
    fn written(&self, line: ConstraintBytes<'_>) -> Constraint;
    /// Classifies a comment starting at `start` of `source` according to `go/build` header rules.
    fn constraint(&self, source: ConstraintBytes<'_>, start: At) -> Constraint;
    /// Returns the directive kind (`go:build`, `+build`, or empty) for `constraint`.
    fn kind_of(&self, constraint: Constraint) -> NameText<'static>;
    /// Extracts the trimmed constraint expression following the directive prefix.
    fn argument<'a>(&self, line: NameText<'a>) -> NameText<'a>;
    /// Classifies the comment token at `at` in `tree`.
    fn constraint_at(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Constraint;
    /// Stream recognized header constraints in file order.
    /// The iterator holds the measurement span until the caller drops it.
    fn directive_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::DirectiveRow> + 'a;
}
