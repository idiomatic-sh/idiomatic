//! Per-file Rust views and the split borrows used while writing rows.

use crate::domain::model::types::ReadIndexes;
use crate::domain::spelling::types::Names;
use crate::domain::syntax::types::ParserScratch;
use ryo_language::FileId;
use ryo_language::{FileColumns, author::types::ByteSlice};

/// Borrowed view of the canonical tree.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RustTree<'a> {
    /// Published syntax columns.
    pub(crate) elements: &'a FileColumns,
    /// Original bytes for source spans.
    pub(crate) source: ByteSlice<'a>,
    /// File identity for row emission.
    pub(crate) file: FileId,
}

/// Borrowed columns and per-file workspace for the requested fills.
#[derive(Debug)]
pub(crate) struct RustFile<'f> {
    /// The published syntax and its embedded segments.
    pub(crate) elements: &'f FileColumns,
    /// The bytes of the file.
    pub(crate) source: ByteSlice<'f>,
    /// The number the run gave the file.
    pub(crate) file: FileId,
    /// Composite spellings assembled by relation readers.
    pub(crate) symbols: &'f mut Names,
    /// The indexes the fillers build on demand.
    pub(crate) model: &'f mut ReadIndexes,
}

/// Independent borrows split from a `RustFile` so fillers can read the tree while mutating symbols
/// and cached indexes.
#[derive(Debug)]
pub(crate) struct FileParts<'a> {
    /// Immutable syntax tree view over the file's elements and bytes.
    pub(crate) tree: RustTree<'a>,
    /// Reusable buffer for derived names.
    pub(crate) symbols: &'a mut Names,
    /// Reusable per-file derived indexes.
    pub(crate) model: &'a mut ReadIndexes,
}

/// Reborrow the same tree, name buffer and indexes for one row writer.
impl<'a> From<&'a mut FileParts<'_>> for FileParts<'a> {
    fn from(parts: &'a mut FileParts<'_>) -> Self {
        Self {
            tree: RustTree {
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

/// The buffers a worker's walk keeps from file to file: refilled for each file, never reallocated.
#[derive(Debug, Default)]
pub(crate) struct RustScratch {
    /// Composite spellings for derived relations.
    pub(crate) symbols: Names,
    /// What the fillers work out of the file.
    pub(crate) model: ReadIndexes,
    /// Parser-owned buffers and token positions for this file.
    pub(crate) parser: ParserScratch,
}
