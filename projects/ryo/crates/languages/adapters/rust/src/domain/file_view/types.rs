//! Per-file Rust views and the split borrows used while writing rows.

use crate::domain::model::types::ReadIndexes;
use crate::domain::syntax::types::ParserScratch;
use ryo_language::FileId;
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::{Offset, Position};

/// One walked file as the fillers read it: the finished file tree, the file's syntax elements in
/// preorder, and reusable indexes.
#[derive(Debug)]
pub(crate) struct RustFile<'f> {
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

/// Reborrow the same tree, symbol table and indexes for one row writer.
impl<'a> From<&'a mut FileParts<'_>> for FileParts<'a> {
    fn from(parts: &'a mut FileParts<'_>) -> Self {
        Self {
            tree: Tree {
                elements: parts.tree.elements,
                source: parts.tree.source,
                file: parts.tree.file,
            },
            symbols: parts.symbols,
            model: parts.model,
        }
    }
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

/// The measurement stays open until the caller finishes publishing every row.
pub(crate) struct RelationScope<'a, Span> {
    /// File contents borrowed from this visit.
    pub(crate) parts: FileParts<'a>,
    /// The owning worker's measurement.
    pub(crate) _span: Span,
}

/// Open node frame kept while lazily hydrating `Elements` from `FileColumns`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpenHydrateFrame {
    /// Exclusive preorder end position of the open node's subtree.
    pub(crate) subtree_end: Position,
    /// Closing byte offset of the open node.
    pub(crate) end: Offset,
}

/// The buffers a worker's walk keeps from file to file: refilled for each file, never reallocated.
#[derive(Debug, Default)]
pub(crate) struct RustScratch {
    /// The elements of the file in hand, hydrated lazily when a semantic filler or note runs.
    pub(crate) elements: Elements,
    /// The names of the file in hand, hydrated lazily alongside `elements`.
    pub(crate) symbols: Symbols,
    /// What the fillers work out of the file.
    pub(crate) model: ReadIndexes,
    /// Parser-owned buffers and token positions for this file.
    pub(crate) parser: ParserScratch,
    /// Reusable open-node stack used while lazily hydrating `elements` from `FileColumns`.
    pub(crate) hydrate_open: Vec<OpenHydrateFrame>,
}

impl<'a, Span> AsMut<FileParts<'a>> for RelationScope<'a, Span> {
    fn as_mut(&mut self) -> &mut FileParts<'a> {
        &mut self.parts
    }
}
