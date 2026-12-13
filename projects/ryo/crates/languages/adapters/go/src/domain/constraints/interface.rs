//! Contract for the `constraints` domain concept.

use super::types::{At, Constraint, ConstraintBytes};
use crate::domain::file_view::types::WalkedTree;
use ryo_language::{NameText, Position};

/// Operations for classifying Go build constraint comment directives.
pub(crate) trait Constraints {
    /// Borrow the requesting worker's instruments for a file of build directives.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteDirectives;
    /// Bind the directive stream to one worker.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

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
}

/// Build directive projection for a single Go file.
pub(crate) trait WriteDirectives {
    /// Write exactly the build constraints recognized in the header.
    fn directive_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &crate::domain::file_view::types::WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::DirectiveRow>,
    );
}
