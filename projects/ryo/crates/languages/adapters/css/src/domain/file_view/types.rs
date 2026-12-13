//! The types of the `file_view` concept: the CSS language walk wrapper, per-file syntax view,
//! decoded token side-table, and reusable scratch buffers kept across files.

use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind};
use ryo_language::{ByteSlice, ByteSpan, FileId, FileTree, Offset};
use std::collections::HashMap;

/// Byte index inside a reusable text scratch buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TextIndex(pub(crate) usize);

/// Half-open byte range inside a reusable `TextBuffer`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextRange {
    /// Inclusive start index.
    pub(crate) start: TextIndex,
    /// Exclusive end index.
    pub(crate) end: TextIndex,
}

/// Index into the buffered declaration operation list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OpIndex(pub(crate) usize);

/// Reusable UTF-8 text scratch buffer kept across files to avoid per-file allocations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextBuffer(pub(crate) String);

/// CSS walk with the ports and relation dispatcher selected during registration.
#[derive(Debug)]
pub(crate) struct CssWalk<P, I, D> {
    /// Dispatch for the relation items of this worker.
    pub(crate) fills: D,
    /// The ports the walk calls.
    pub(crate) ports: P,
    /// Opens files with the instruments selected at link time.
    pub(crate) views: FileViews<I>,
}

/// A walked file's syntax: its finished file tree, raw bytes, file identifier, and decoded tokens.
#[derive(Debug)]
pub(crate) struct Syntax<'f, I> {
    /// The finished file tree.
    pub(crate) table: &'f FileTree<I>,
    /// The bytes of the file.
    pub(crate) text: ByteSlice<'f>,
    /// The number the run gave the file.
    pub(crate) file: FileId,
    /// What the library decoded of the file's tokens.
    pub(crate) decodings: &'f Decodings,
}
impl<I> Copy for Syntax<'_, I> {}
impl<I> Clone for Syntax<'_, I> {
    fn clone(&self) -> Self {
        *self
    }
}

/// The per-file view lent to every CSS relation filler (`Fillers::File`).
#[derive(Debug)]
pub(crate) struct CssFile<'f, I> {
    /// Walked syntax tree, raw bytes, file id, and decoded token table.
    pub(crate) syntax: Syntax<'f, I>,
    /// Reusable line-start offsets buffer kept on `CssScratch` so `source_location` allocates nothing.
    pub(crate) line_starts: &'f mut Vec<Offset>,
}

/// What the library decoded of a file's tokens: each token's text, keyed by its byte span.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Decodings {
    /// For each token that carries decoded text, its `(start, end)` range in `text`.
    pub(crate) places: HashMap<ByteSpan, TextRange>,
    /// Every decoded text of the file, one after another.
    pub(crate) text: TextBuffer,
}

/// Where an open CSS node ends when closed by the writer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenClosing {
    /// At the end of its last content token.
    AtContent,
    /// At the parser's current byte position.
    AtPlace,
}

/// One open CSS node on the writer's active stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpenFrame {
    /// Which node is open.
    pub(crate) node: Node,
    /// Where it ends when closed.
    pub(crate) closing: OpenClosing,
}

/// One buffered tree event held until a declaration closes and its child roles are known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeldOp {
    /// Open a nested node at `Offset`.
    Enter(Kind, Offset),
    /// Close the innermost nested node at `Offset`.
    Leave(Offset),
    /// Emit a token spanning `from..to` with optional decoded text range in `held_text`.
    Token(Kind, Offset, Offset, Option<TextRange>),
}

/// One top-level child part of a buffered declaration recorded during flush.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DeclPart {
    /// Index of this part in `held_ops`.
    pub(crate) place: OpIndex,
    /// Grammar kind of the part.
    pub(crate) kind: Kind,
    /// Start byte offset in source.
    pub(crate) from: Offset,
    /// End byte offset in source.
    pub(crate) to: Offset,
    /// Optional decoded text range into `held_text`.
    pub(crate) decoded: Option<TextRange>,
}

/// Reusable scratch buffers kept on the worker across CSS file walks to avoid per-file allocations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ParseBuffers {
    /// Stack of open CSS nodes during a walk.
    pub(crate) open: Vec<OpenFrame>,
    /// Reusable diagnostic error message buffer.
    pub(crate) error_text: TextBuffer,
    /// Reusable URL / import specifier scratch buffer.
    pub(crate) url_text: TextBuffer,
    /// Reusable resolved target path buffer.
    pub(crate) resolved_text: TextBuffer,
    /// Reusable joined directory + path scratch buffer.
    pub(crate) joined_text: TextBuffer,
    /// Reusable path segment index ranges for target normalization.
    pub(crate) path_parts: Vec<TextRange>,
    /// Buffered operations inside the currently open declaration.
    pub(crate) held_ops: Vec<HeldOp>,
    /// Decoded token text buffer for buffered declarations.
    pub(crate) held_text: TextBuffer,
    /// Top-level parts of the declaration being flushed.
    pub(crate) decl_parts: Vec<DeclPart>,
    /// Per-op field role table indexed by `place` in `held_ops`.
    pub(crate) decl_roles: Vec<Field>,
}

/// The buffers a worker keeps from file to file: refilled for each file without reallocating.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CssScratch {
    /// What the library decoded of the tokens of the file in hand.
    pub(crate) decodings: Decodings,
    /// Line-start offsets reused across `source_location` fills.
    pub(crate) line_starts: Vec<Offset>,
    /// Parser traversal and declaration-buffering scratch reused across walks.
    pub(crate) buffers: ParseBuffers,
}

/// Bound file-opening handle, created once for a linked provider.
#[derive(Debug)]
pub(crate) struct FileViews<I> {
    /// Instruments supplied by the composition root.
    pub(crate) instruments: I,
}
