//! The types of the `file_view` concept: the language as the engine's walk names it, reusable scratch buffers, and the view of one walked file the fillers read.

use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;

/// Reusable text buffer for assembling section titles (`defines`) and prose runs (`prose`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextBuffer(pub String);

/// Reusable scratch buffers kept from file to file by a worker's walk.
#[derive(Clone, Debug, Default)]
pub(crate) struct HtmlScratch {
    /// The syntax adapter's stateless parser token.
    pub parser: (),
    /// Reusable line-start offsets buffer for `source_location`.
    pub line_starts: Vec<Offset>,
    /// Reusable text buffer for section titles (`defines`) and prose runs (`prose`).
    pub text_scratch: TextBuffer,
}

/// One walked file as the fillers read it: its finished file tree, raw source bytes, file id, and scratch buffers.
#[derive(Debug)]
pub(crate) struct HtmlFile<'f> {
    /// The file's tree, finished.
    pub tree: &'f FileColumns,
    /// The file's bytes.
    pub source: ByteSlice<'f>,
    /// The file's number.
    pub file: FileId,
    /// Reusable line-start offsets buffer for `source_location`.
    pub line_starts: &'f mut Vec<Offset>,
    /// Reusable text assembly buffer for `defines` and `prose`.
    pub text_scratch: &'f mut TextBuffer,
}

/// Collaborators retained by a view worker between files.
#[derive(Clone, Debug)]
pub(super) struct ViewPorts<C, D, L> {
    /// Resolves property text for this worker.
    pub(super) lookup: L,
    /// Worker dictionary operations.
    pub(super) dictionaries: D,
    /// Encode a file and position as a catalog node.
    pub(super) node_id: C,
}
