//! Public answer word dictionary, row-keeping policy, emit descriptor, placement, and absent-word types.
use crate::screen::types::LocatedNodes;
use rustc_hash::FxHashMap;
use ryo_language::author::types::SourcePath;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_programs::bind::types::BoundEmit;
use ryo_relations::cells::types::FileId;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, RowNumber};
use ryo_tree::locate::types::{Line, LineColumn};
use ryo_tree::tree_read::types::FileColumns;
use std::sync::Arc;

/// Owned UTF-8 text of one decoded answer word.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AnswerText(String);

impl From<String> for AnswerText {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<AnswerText> for String {
    #[inline]
    fn from(value: AnswerText) -> Self {
        value.0
    }
}

impl AsRef<str> for AnswerText {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Decoded answer word returned by [`AnswerWordsRead`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum AnswerWord {
    /// Known UTF-8 spelling or path.
    Known(AnswerText),
    /// No word recorded for that cell.
    Unknown,
}

/// Shared reference-counted UTF-8 spelling stored inside [`AnswerWordsStorage`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct StoredText(pub Arc<str>);

/// Compact 32-bit file origin ordinal stored in published `File` and `Node` cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PathOrdinal(u32);

impl From<u32> for PathOrdinal {
    #[inline]
    fn from(raw: u32) -> Self {
        Self(raw)
    }
}

impl From<PathOrdinal> for u32 {
    #[inline]
    fn from(value: PathOrdinal) -> Self {
        value.0
    }
}

/// Immutable/copy-on-write symbol and path storage shared across published answers.
#[derive(Clone, Debug, Default)]
pub(super) struct AnswerWordsStorage {
    /// Distinct retained symbol spellings in assignment order.
    pub symbols: Vec<StoredText>,
    /// Reverse lookup from symbol text to compact answer `TextId`.
    pub symbol_ids: FxHashMap<StoredText, TextId>,
    /// Distinct retained file paths in assignment order.
    pub paths: Vec<StoredText>,
    /// Reverse lookup from path text to compact origin ordinal.
    pub path_ids: FxHashMap<StoredText, PathOrdinal>,
}

/// Shared worker answer dictionary interning texts and paths during row admission.
#[derive(Clone, Default)]
pub struct AnswerWords {
    /// Shared reference-counted symbol and path storage (copy-on-write on new entries).
    pub(super) storage: Arc<AnswerWordsStorage>,
}

/// Read-only view over [`AnswerWords`].
pub struct AnswerWordsRead<'w> {
    /// Borrowed snapshot of [`AnswerWordsStorage`].
    pub(super) storage: &'w AnswerWordsStorage,
}

/// Whether finding publication keeps every row or deduplicates per subject and key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RowKeeping {
    /// Retain every admitted candidate row including duplicates.
    EveryRow,
    /// Retain only the lexicographically first typed payload per `(subject, key...)`.
    OnePerKey,
}

/// Identifies whether a source dictionary has a reserved absent word representing SQL-like NULL.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AbsentWord {
    /// No absent word is reserved in the source dictionary.
    Missing,
    /// The reserved absent word identifier in the source dictionary.
    Known(TextId),
}

/// Which subjects' files a publication pass admits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdmittedFiles<'e> {
    /// Admit every row regardless of subject file.
    Every,
    /// Skip null `File`/`Node` subjects, admit listed `File`/`Node` subjects, and admit other kinds.
    Listed(&'e [FileId]),
}

/// Where a `Node` cell's file identity originates during publication.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NodeOrigin {
    /// Use the currently visited file identifier.
    File(FileId),
    /// Decode the file identifier from the cell's own high 32 bits.
    InCell,
}

/// One kept row's 1-based line and column placement (`(0, 0)` when unplaced).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AnswerPlace {
    /// 1-based line number (`0` when unplaced).
    pub line: Line,
    /// 1-based character column (`0` when unplaced).
    pub column: LineColumn,
}

/// Binding and row-retention policy for one materialized emit publication.
#[derive(Clone, Copy, Debug)]
pub struct AnswerEmit<'e> {
    /// Bound emit node, subject column, and deduplication key columns.
    pub bound: &'e BoundEmit,
    /// Keep every row or deduplicate by subject and key.
    pub rows: RowKeeping,
    /// Admitted subject file filter.
    pub admitted: AdmittedFiles<'e>,
    /// Origin of file halves for `Node` cells.
    pub origin: NodeOrigin,
}

/// Source-row locations computed before publication.
#[derive(Clone, Copy, Debug)]
pub enum AnswerPlaces<'a> {
    /// Position by source row ordinal. Missing locations are unplaced.
    Indexed(&'a [AnswerPlace]),
}

/// Borrowed facts for a materialized emit.
pub struct PublishAnswers<'a> {
    /// Worker answer word dictionary updated with any newly emitted spellings or paths.
    pub words: &'a mut AnswerWords,
    /// Prepared program supplying the emit node's schema.
    pub plan: &'a PreparedProgram,
    /// Bound emit layout, retention policy, admitted files, and node origin.
    pub emit: AnswerEmit<'a>,
    /// Reserved absent-word identifier in the source dictionary.
    pub absent: AbsentWord,
    /// Resolved locations in the source table.
    pub places: AnswerPlaces<'a>,
    /// Run path table indexed by `FileId`.
    pub paths: &'a [SourcePath<'a>],
}

/// Packed 64-bit typed cell value staged prior to writing into `S::Answers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TypedWord(u64);

impl From<u64> for TypedWord {
    #[inline]
    fn from(raw: u64) -> Self {
        Self(raw)
    }
}

impl From<TypedWord> for u64 {
    #[inline]
    fn from(value: TypedWord) -> Self {
        value.0
    }
}

/// Typed candidate row retained in compact word form prior to final store emission.
pub(super) struct TypedCandidate {
    /// Original row ordinal in the source table for location lookup.
    pub row: RowNumber,
    /// Typed words in schema column order.
    pub words: Box<[TypedWord]>,
}

/// Whether one candidate row passes the admitted-file filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowAdmission {
    /// Row passes admission and is typed.
    Admitted,
    /// Row is excluded by the admitted-file filter.
    Skipped,
}

/// Batch of typed candidates and their corresponding byte spans for certified location emission.
pub(super) struct LocatedBatch {
    /// Retained candidates after deduplication.
    pub candidates: Vec<TypedCandidate>,
    /// Original byte spans indexed by candidate row ordinal.
    pub spans: Vec<ByteSpan>,
}

/// Context for direct publication of screen-certified [`LocatedNodes`].
pub struct CertifiedLocationContext<'a> {
    /// Proved tree positions and emitted location columns.
    pub located: LocatedNodes<'a>,
    /// Subject column ordinal in the emitted location shape.
    pub subject: ColumnNumber,
    /// Deduplication key column ordinals in the emitted location shape.
    pub keys: &'a [ColumnNumber],
    /// Row retention policy.
    pub rows: RowKeeping,
    /// Visited file identifier.
    pub file: FileId,
    /// Run-wide repository paths.
    pub paths: &'a [SourcePath<'a>],
    /// Lent file syntax tree.
    pub tree: &'a FileColumns,
}
