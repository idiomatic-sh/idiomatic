//! The types of the `file_view` concept: the Rust language walk wrapper, the per-file view lent
//! to relation fillers, the split borrow parts, and the filler value traits.

use crate::domain::model::types::ReadIndexes;
use ryo_language::{ByteSlice, Elements, FileId, Symbols, Tree};

/// The Rust language as the engine walks it, over the ports `P` its walk calls.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RustWalk<P = ()> {
    /// The ports the walk calls.
    pub(crate) ports: P,
}

/// One walked file as the fillers read it: the finished file tree, the file's syntax elements in
/// preorder, and reusable indexes.
#[derive(Debug)]
pub(crate) struct RustFile<'f, H> {
    /// The shape reader bound when linking this provider.
    pub(crate) shapes: &'f H,
    /// The file's elements in preorder, lent exclusively so the view can cross threads.
    pub(crate) elements: &'f mut Elements,
    /// The bytes of the file.
    pub(crate) source: ByteSlice<'f>,
    /// The number the run gave the file.
    pub(crate) file: FileId,
    /// The names the elements and the fillers intern.
    pub(crate) symbols: &'f mut Symbols,
    /// The indexes the fillers build on demand.
    pub(crate) model: &'f mut ReadIndexes,
}

/// Independent borrows split from a `RustFile` so fillers can read the tree while mutating symbols
/// and cached indexes.
#[derive(Debug)]
pub(crate) struct FileParts<'a> {
    /// Immutable syntax tree view over the file's elements and bytes.
    pub(crate) tree: Tree<'a>,
    /// Mutable symbol table for derived names.
    pub(crate) symbols: &'a mut Symbols,
    /// Reusable per-file derived indexes.
    pub(crate) model: &'a mut ReadIndexes,
}

/// Whether an element traversal covers only the file's own elements or also adopted macro
/// expansions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VisitScope {
    /// Only the file's own elements, before any adopted macro expansions.
    OwnOnly,
    /// The file's own elements followed by adopted macro expansion trees.
    WithExpansions,
}

/// Independent relation writers selected once at the provider root.
pub(crate) struct RelationWriters<
    Attributes,
    Imports,
    Resolutions,
    Strings,
    Visibilities,
    Bindings,
    References,
    Scopes,
    Declarations,
    Numbers,
> {
    /// Writer for the `attribute_path` relation.
    pub(crate) attribute_paths: Attributes,
    /// Writer for the `static_import` relation.
    pub(crate) imports: Imports,
    /// Writer for the resolves relation.
    pub(crate) resolutions: Resolutions,
    /// Writer for the `string_literal` relation.
    pub(crate) string_literals: Strings,
    /// Writer for the visibility relation.
    pub(crate) visibilities: Visibilities,
    /// Writer for bindings.
    pub(crate) bindings: Bindings,
    /// Writer for references.
    pub(crate) references: References,
    /// Writer for scopes.
    pub(crate) scopes: Scopes,
    /// Writer for declarations.
    pub(crate) declarations: Declarations,
    /// Writer for numeric literals.
    pub(crate) numeric_literals: Numbers,
}

/// File traversal paired with the selected Rust grammar.
#[derive(Debug, Clone)]
pub(crate) struct TreeReaderParts<E, Q> {
    /// Raw preorder table access.
    pub(crate) elements: E,
    /// Rust grammar and derived text.
    pub(crate) syntax: Q,
}
