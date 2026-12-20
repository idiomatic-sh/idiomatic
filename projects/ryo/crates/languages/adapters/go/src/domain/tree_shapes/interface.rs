//! Contract for the `shapes` domain concept.

use super::types::ShapeVisitStack;
use crate::domain::grammar::types::Concrete;
use crate::domain::pieces::types::AstPieces;
/// Operations for projecting a concrete Go syntax tree into `go/ast` pieces.
pub(crate) trait TreeShapesServicePort {
    /// Visits `tree` in source order using the reusable `pending` stack and fills `pieces`.
    fn find_into(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, pending: &mut ShapeVisitStack);
}
