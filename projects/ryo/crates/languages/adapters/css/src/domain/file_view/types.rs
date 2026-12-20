//! The types of the `file_view` concept: the CSS language walk wrapper, per-file syntax view,
//! decoded token side-table, and reusable scratch buffers kept across files.

use ryo_language::ByteSpan;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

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

/// Reusable UTF-8 text scratch buffer kept across files to avoid per-file allocations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextBuffer(pub(crate) String);

/// Reusable list of byte ranges inside a `TextBuffer` kept across files to avoid allocations.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextRanges(pub(crate) Vec<TextRange>);

impl Deref for TextRanges {
    type Target = Vec<TextRange>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for TextRanges {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Whether the parser recorded a decoded spelling for a CSS token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodedToken<'f> {
    /// Parser recorded a decoded spelling for this token.
    Recorded(NameText<'f>),
    /// No decoded spelling was recorded for this token.
    Unrecorded,
}

/// A walked file's syntax: its finished file tree, raw bytes, file identifier, and decoded tokens.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Syntax<'f> {
    /// The finished file tree.
    pub(crate) table: &'f FileColumns,
    /// The bytes of the file.
    pub(crate) text: ByteSlice<'f>,
    /// The number the run gave the file.
    pub(crate) file: FileId,
    /// What the library decoded of the file's tokens.
    pub(crate) decodings: &'f Decodings,
}

/// The per-file view lent to every CSS relation filler (`FillersServicePort::File`).
#[derive(Debug)]
pub(crate) struct CssFile<'f> {
    /// Walked syntax tree, raw bytes, file id, and decoded token table.
    pub(crate) syntax: Syntax<'f>,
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

/// Reusable scratch owned by `WorkerScratch` and lent to the syntax adapter per file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ParserScratch<P = ()> {
    /// What the library decoded of the tokens of the file in hand.
    pub(crate) decodings: Decodings,
    /// Adapter-owned reusable parser buffers kept across walks.
    pub(crate) adapter: P,
}

impl<P> AsRef<Decodings> for ParserScratch<P> {
    fn as_ref(&self) -> &Decodings {
        &self.decodings
    }
}

/// The domain buffers a worker lends to file views from file to file: refilled for each file without reallocating.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CssScratch {
    /// Line-start offsets reused across `source_location` fills.
    pub(crate) line_starts: Vec<Offset>,
}

/// All per-worker storage retained from file to file: domain view buffers alongside syntax-adapter scratch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WorkerScratch<P = ()> {
    /// Domain line-start offsets lent to file views.
    pub(crate) view: CssScratch,
    /// Reusable parser decodings and adapter-owned traversal buffers.
    pub(crate) parser: ParserScratch<P>,
}

/// Collaborators retained by a view worker between files.
#[derive(Clone, Debug)]
pub(super) struct ViewPorts<C, D> {
    /// Worker dictionary operations.
    pub(super) dictionaries: D,
    /// Encodes file-local positions as node identifiers.
    pub(super) node_id: C,
}
