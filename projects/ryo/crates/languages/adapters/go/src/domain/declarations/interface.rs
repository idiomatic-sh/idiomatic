//! Contract for the `declarations` domain concept.

use super::types::Grouping;
use crate::domain::grammar::types::{Concrete, Index};
use crate::domain::pieces::types::AstPieces;

/// Operations for extracting `go/ast` declaration shapes from a concrete Go tree.
pub(crate) trait DeclarationsServicePort {
    /// Records the `FuncDecl`, `FuncType`, and results for a function or method declaration.
    fn function(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records the `FuncLit`, `FuncType`, and results for a function literal.
    fn closure(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records the `FuncType` and results for a function type.
    fn signature(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records the `Field` and `FuncType` for an interface method element.
    fn method_element(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records the `Ellipsis` of a variadic parameter.
    fn variadic(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records grouped parameter fields of a parameter list, reporting whether grouping applied.
    fn fields(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, list: Index) -> Grouping;
    /// Records a `GenDecl` (and enclosing `DeclStmt` when inside a statement list).
    fn declaration(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
}
