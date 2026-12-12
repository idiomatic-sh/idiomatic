//! The types of the `file_view` concept: the go language as the engine's walk and its fillers name it, the view of one walked file the
//! fillers read, and the buffers a worker keeps from file to file.

use crate::domain::language::types::GoFileKind;
use ryo_language::{ByteSlice, Dictionary, FileId, FileTree, Offset};
use std::cell::RefCell;

/// The go language as the engine walks it, over the ports `P` its walk calls. Its fillers call no port, so a `fills!` item names the
/// language with none (`GoWalk`), and the same fillers serve the walk an edge composes over its ports.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GoWalk<P = ()> {
    /// The ports the walk calls.
    pub(crate) ports: P,
}

/// Reusable text buffer for assembling dotted Go names across relation fills without heap churn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DottedBuffer(pub(crate) String);

/// Reusable per-worker buffers kept across files for Go relation fills.
#[derive(Clone, Debug, Default)]
pub(crate) struct GoFillScratch {
    /// Line-start offsets reused by `SourceLocationItem`.
    pub(crate) line_starts: Vec<Offset>,
    /// Dotted-name assembly buffer reused by `Names::dotted`.
    pub(crate) dotted: DottedBuffer,
}

/// A walked file's syntax: its finished file tree in place, and its bytes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WalkedTree<'f> {
    /// The file tree, finished.
    pub(crate) table: &'f FileTree,
    /// The bytes of the file.
    pub(crate) source: ByteSlice<'f>,
    /// The number the run gave the file.
    pub(crate) file: FileId,
}

/// One walked file as the fillers read it: its syntax in place and its reusable fill buffers.
#[derive(Debug)]
pub(crate) struct GoFile<'f> {
    /// The file tree and the text.
    pub(crate) tree: WalkedTree<'f>,
    /// Whether the file is a Go source or a module's `go.mod`.
    pub(crate) file_kind: GoFileKind,
    /// Per-worker reusable fill buffers.
    pub(crate) scratch: &'f mut GoFillScratch,
}

/// Walked file lent to `Fillers` for the configured walk, pairing `GoFile` with the injected notes codec.
#[derive(Debug)]
pub(crate) struct GoWalkFile<'f, N> {
    /// Domain view over the walked file tree and reusable fill buffers.
    pub(crate) file: GoFile<'f>,
    /// Borrowed per-file notes codec composed once at link time.
    pub(crate) notes: &'f N,
}

/// The names of a walked file: a text becomes a word of the file, the cell a row holds. Shared, so a lazy answer that holds the file's
/// names does not stop another from naming a text.
pub(crate) struct WalkWords<'w> {
    /// Per-file dictionary for interning names.
    pub(crate) dictionary: RefCell<&'w mut Dictionary>,
    /// Reusable buffer for assembling dotted names without per-call heap allocation.
    pub(crate) dotted: RefCell<&'w mut DottedBuffer>,
}

/// Bound file-opening handle, created once for a linked provider.
#[derive(Debug)]
pub(crate) struct FileViews<I> {
    /// Instruments supplied by the composition root.
    pub(crate) instruments: I,
}
