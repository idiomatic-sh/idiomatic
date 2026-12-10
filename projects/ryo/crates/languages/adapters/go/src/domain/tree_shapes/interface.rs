//! Contract for the `shapes` domain concept.

use super::types::ShapeVisit;
use crate::domain::grammar::types::Concrete;
use crate::domain::pieces::types::AstPieces;

/// Operations for projecting a concrete Go syntax tree into `go/ast` pieces.
pub(crate) trait TreeShapes {
    /// Visits `tree` in source order using the reusable `pending` stack and fills `pieces`.
    fn find_into(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, pending: &mut Vec<ShapeVisit>);

    /// Convenience helper for unit tests that allocates a local pending stack.
    #[cfg(test)]
    fn find(&self, tree: &Concrete<'_>, pieces: &mut AstPieces);
}
