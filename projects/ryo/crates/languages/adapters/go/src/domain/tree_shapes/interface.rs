//! Contract for the `shapes` domain concept.

use super::types::{Descent, ShapeVisit, Silence};
use crate::domain::grammar::types::{Concrete, GrammarForm, Index};
use crate::domain::pieces::types::AstPieces;

/// Operations for projecting a concrete Go syntax tree into `go/ast` pieces.
pub(crate) trait TreeShapes {
    /// Visits `tree` in source order using the reusable `pending` stack and fills `pieces`.
    fn find_into(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, pending: &mut Vec<ShapeVisit>);

    /// Convenience helper for unit tests that allocates a local pending stack.
    #[cfg(test)]
    fn find(&self, tree: &Concrete<'_>, pieces: &mut AstPieces);
    /// Finds the nodes for one nontrivial grammar construct.
    fn build(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, form: GrammarForm);
    /// Visits one grammar record and determines how to descend.
    fn find_at(
        &self,
        tree: &Concrete<'_>,
        pieces: &mut AstPieces,
        at: Index,
        silence: Silence,
    ) -> Descent;
}
