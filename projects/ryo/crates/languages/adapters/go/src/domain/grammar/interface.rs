//! Contract for the `grammar` domain concept.

use super::types::{
    ByteIndex, Concrete, GoText, GrammarForm, GrammarNode, Index, LabelEnd, ParentForm, Raw,
    RawNodes, Role,
};
use crate::domain::tokens::types::Token;
use ryo_language::Count;
/// Operations for navigating the parser library's concrete Go tree.
pub(crate) trait GrammarServicePort:
    GrammarAssemblyServicePort + GrammarSpanServicePort
{
    /// Returns the node at `at`.
    fn raw(&self, tree: &Concrete<'_>, at: Index) -> Raw;
    /// Returns what the node at `at` is in Go.
    fn form(&self, tree: &Concrete<'_>, at: Index) -> GrammarForm;
    /// Returns where the library says the node at `at` ends.
    fn stop(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex;
    /// Returns the form of the node's parent; `Root` for the root.
    fn parent_form(&self, tree: &Concrete<'_>, at: Index) -> ParentForm;
    /// Iterates direct children in source order.
    fn children<'a>(
        &'a self,
        tree: &'a Concrete<'_>,
        at: Index,
    ) -> impl Iterator<Item = Index> + 'a;
    /// Iterates direct children in reverse source order.
    fn children_back<'a>(
        &'a self,
        tree: &'a Concrete<'_>,
        at: Index,
    ) -> impl Iterator<Item = Index> + 'a;
    /// Counts direct children of `at`.
    fn child_count(&self, tree: &Concrete<'_>, at: Index) -> Count;
    /// Counts named direct children of `at` (including comments).
    fn named_count(&self, tree: &Concrete<'_>, at: Index) -> Count;
    /// Iterates named non-comment direct children in source order.
    fn named<'a>(&'a self, tree: &'a Concrete<'_>, at: Index) -> impl Iterator<Item = Index> + 'a;
    /// Finds the first child of `at` with the given `role`.
    fn field(&self, tree: &Concrete<'_>, at: Index, role: Role) -> GrammarNode;
    /// Finds the first anonymous child matching `token`.
    fn spelled(&self, tree: &Concrete<'_>, at: Index, token: Token) -> GrammarNode;
    /// Returns the first direct child of `at`.
    fn first(&self, tree: &Concrete<'_>, at: Index) -> GrammarNode;
    /// Returns the byte offset of the first non-comment token following `at`.
    fn next_token(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex;
    /// Returns the `go/ast` end position for an empty label, if `at` is one.
    fn empty_label(&self, tree: &Concrete<'_>, at: Index) -> LabelEnd;
    /// Returns the source slice written for `at`.
    fn written<'a>(&self, tree: &Concrete<'a>, at: Index) -> GoText<'a>;
}

/// Link parser records in preorder using the worker's reusable node storage.
pub(crate) trait GrammarAssemblyServicePort {
    /// Read consecutive zero-based preorder records and complete the sibling chains.
    fn assemble<'t>(
        &self,
        text: GoText<'t>,
        nodes: &mut RawNodes,
        records: impl Iterator<Item = Raw>,
    ) -> Concrete<'t>;
}

/// Source extent needed when placing a node over a grammar record.
pub(crate) trait GrammarSpanServicePort {
    /// Returns where the node at `at` starts.
    fn start(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex;
    /// Returns where `go/ast` ends the node at `at`.
    fn ending(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex;
}
