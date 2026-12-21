//! Per-file Go views and reusable relation buffers.

use crate::domain::language::types::GoFileKind;
use crate::domain::pieces::types::Lexeme;
use core::ops::{Deref, DerefMut, Range};
use ryo_language::Count;
use ryo_language::Dictionary;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;
use std::cell::RefCell;
/// Reusable text buffer for assembling dotted Go names across relation fills without heap churn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DottedBuffer(pub(crate) String);

/// Reusable line-start offset buffer kept across files without heap churn.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LineStarts(pub(crate) Vec<Offset>);

impl Deref for LineStarts {
    type Target = Vec<Offset>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for LineStarts {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[Offset]> for LineStarts {
    fn as_ref(&self) -> &[Offset] {
        &self.0
    }
}

impl From<Vec<Offset>> for LineStarts {
    fn from(value: Vec<Offset>) -> Self {
        Self(value)
    }
}

/// Reusable per-worker buffers kept across files for Go relation fills.
#[derive(Clone, Debug, Default)]
pub(crate) struct GoFillScratch {
    /// Line-start offsets reused by `SourceLocationItem`.
    pub(crate) line_starts: LineStarts,
    /// Dotted-name assembly buffer reused by `Names::dotted`.
    pub(crate) dotted: DottedBuffer,
}

/// Native scanner boundaries for each node when the writer omits lexical children.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NodeLexemes<'a> {
    /// Scanner tokens in source order, before token projection.
    pub(crate) tokens: &'a [Lexeme],
    /// Positions of illegal gaps interleaved with the scanner tokens.
    pub(crate) illegal: &'a [Count],
    /// Half-open interval in the combined sequence indexed by physical node id.
    pub(crate) ranges: &'a [Range<Count>],
}

/// A walked file's syntax: its finished file tree in place, and its bytes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WalkedTree<'f> {
    /// Present only during node-only field classification.
    pub(crate) lexical: Option<NodeLexemes<'f>>,
    /// The file tree, finished.
    pub(crate) table: &'f FileColumns,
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

/// Walked file lent to `FillersServicePort` for the configured walk.
#[derive(Debug)]
pub(crate) struct GoWalkFile<'f> {
    /// Domain view over the walked file tree and reusable fill buffers.
    pub(crate) file: GoFile<'f>,
}

/// The names of a walked file: a text becomes a word of the file, the cell a row holds. Shared, so a lazy answer that holds the file's
/// names does not stop another from naming a text.
pub(crate) struct WalkWords<'w> {
    /// Per-file dictionary for interning names.
    pub(crate) dictionary: RefCell<&'w mut Dictionary>,
    /// Reusable buffer for assembling dotted names without per-call heap allocation.
    pub(crate) dotted: RefCell<&'w mut DottedBuffer>,
}

/// A 1-based line and 0-based byte column within a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SourceCoordinate {
    /// 1-based line number.
    pub(super) line: Integer,
    /// 0-based byte offset from the start of the line.
    pub(super) column: Integer,
}
