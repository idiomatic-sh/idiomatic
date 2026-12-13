//! The types of the `file_view` concept: the language as the engine's walk names it, reusable scratch buffers, and the view of one walked file the fillers read.

use ryo_language::{ByteSlice, FileId, FileTree, Offset};

/// The html language as the engine walks it, over the ports `P` its walk calls. Its fillers call no port, so a `fills!` item names
/// the language with none (`HtmlWalk`), and the same fillers serve the walk an edge composes over its ports.
#[derive(Debug)]
pub(crate) struct HtmlWalk<P, I, D> {
    /// Dispatch for the relation items of this worker.
    pub fills: D,
    /// The ports the walk calls.
    pub ports: P,
    /// Opens files with the instruments selected at link time.
    pub views: FileViews<I>,
}

/// Reusable text buffer for assembling section titles (`defines`) and prose runs (`prose`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextBuffer(pub String);

/// Reusable scratch buffers kept from file to file by a worker's walk.
#[derive(Clone, Debug, Default)]
pub(crate) struct HtmlScratch {
    /// Reusable line-start offsets buffer for `source_location`.
    pub line_starts: Vec<Offset>,
    /// Reusable text buffer for section titles (`defines`) and prose runs (`prose`).
    pub text_scratch: TextBuffer,
}

/// One walked file as the fillers read it: its finished file tree, raw source bytes, file id, and scratch buffers.
#[derive(Debug)]
pub(crate) struct HtmlFile<'f, I> {
    /// The file's tree, finished.
    pub tree: &'f FileTree<I>,
    /// The file's bytes.
    pub source: ByteSlice<'f>,
    /// The file's number.
    pub file: FileId,
    /// Reusable line-start offsets buffer for `source_location`.
    pub line_starts: &'f mut Vec<Offset>,
    /// Reusable text assembly buffer for `defines` and `prose`.
    pub text_scratch: &'f mut TextBuffer,
}

/// Bound file-opening handle, created once for a linked provider.
#[derive(Debug)]
pub(crate) struct FileViews<I> {
    /// Instruments supplied by the composition root.
    pub(crate) instruments: I,
}
