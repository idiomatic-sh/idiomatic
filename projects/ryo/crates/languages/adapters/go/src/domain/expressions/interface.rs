//! Contract for the `expressions` domain concept.

use super::types::Conversion;
use crate::domain::grammar::types::{Concrete, Index};
use crate::domain::pieces::types::AstPieces;

/// Operations for extracting `go/ast` expression and type shapes from a concrete Go tree.
pub(crate) trait ExpressionsServicePort {
    /// Records union/tilde type terms.
    fn union(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records generic type instantiation (`IndexExpr` / `IndexListExpr`).
    fn generic_type(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records generic function instantiation (`IndexExpr` / `IndexListExpr`).
    fn instantiation(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records a call or type conversion expression.
    fn call(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, shape: Conversion);
    /// Records a unary or star expression.
    fn unary(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records an `InterfaceType` and its `FieldList`.
    fn interface(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records a struct `Field` (and `StarExpr` for embedded pointer fields).
    fn field_declaration(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records a variadic parameter `Field` and its `Ellipsis`.
    fn variadic_parameter(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records `[...]T` as an `ArrayType` with an `Ellipsis`.
    fn implicit_array(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records standalone braced composite literal elements.
    fn elements(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
}
