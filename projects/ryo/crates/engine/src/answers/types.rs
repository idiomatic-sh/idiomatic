//! Public answer word dictionary, row-keeping policy, emit descriptor, placement, and absent-word types.
use super::constants::CHUNK_WIDTH;
use crate::screen::types::{CertifiedNodes, LocatedNodes};
use rustc_hash::FxHashMap;
use ryo_language::author::types::{ByteSlice, SourcePath};
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::run::types::TextCarriage;
use ryo_programs::bind::types::BoundEmit;
use ryo_relations::cells::types::FileId;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ByteSpan, CellWord, RowNumber};
use ryo_tree::locate::types::{Line, LineColumn};
use ryo_tree::tree_read::types::FileColumns;
use std::sync::Arc;

/// Entry count or leading occupied slot length inside a radix-32 text chunk node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct ChunkLen(usize);

impl From<usize> for ChunkLen {
    #[inline]
    fn from(raw: usize) -> Self {
        Self(raw)
    }
}

impl From<ChunkLen> for usize {
    #[inline]
    fn from(value: ChunkLen) -> Self {
        value.0
    }
}

/// Bit shift of one radix-32 tree level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct ChunkShift(u32);

impl From<u32> for ChunkShift {
    #[inline]
    fn from(raw: u32) -> Self {
        Self(raw)
    }
}

impl From<ChunkShift> for u32 {
    #[inline]
    fn from(value: ChunkShift) -> Self {
        value.0
    }
}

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

/// Shared reference-counted UTF-8 spelling stored inside `AnswerWordsStorage`.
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

/// Persistent 32-way leaf chunk storing up to 32 [`StoredText`] entries.
#[derive(Clone, Debug)]
pub(super) struct ChunkLeaf {
    /// Number of populated leading entries (`1..=32`).
    pub(super) len: ChunkLen,
    /// Fixed-width slot array (`None` beyond `len`).
    pub(super) items: [Option<StoredText>; CHUNK_WIDTH],
}

/// Persistent 32-way internal branch node storing up to 32 child subtrees.
#[derive(Clone, Debug)]
pub(super) struct ChunkBranch {
    /// Number of populated leading children (`1..=32`).
    pub(super) len: ChunkLen,
    /// Child subtree slots (`None` beyond `len`).
    pub(super) children: [Option<ChunkChild>; CHUNK_WIDTH],
}

/// Tagged child reference inside a persistent 32-way chunk tree (equal-size variants).
#[derive(Clone, Debug)]
pub(super) enum ChunkChild {
    /// Leaf chunk holding [`StoredText`] values.
    Leaf(Arc<ChunkLeaf>),
    /// Internal branch holding child subtrees.
    Branch(Arc<ChunkBranch>),
}

/// Immutable persistent prefix-sharing append-only sequence of [`StoredText`] entries.
#[derive(Clone, Debug, Default)]
pub(super) struct PersistentTextChunks {
    /// Total number of stored entries.
    pub(super) len: ChunkLen,
    /// Bit shift of the root level (`0` when `len <= 32`, `+5` per additional level).
    pub(super) shift: ChunkShift,
    /// Root node (`None` when `len == 0`).
    pub(super) root: Option<ChunkChild>,
}

/// Immutable persistent prefix-sharing answer dictionary shared across published answers.
///
/// Cloning [`AnswerWords`] is O(1) (`Arc` refcount bumps on the symbol and path roots)
/// and retains zero interning hash maps.
#[derive(Clone, Default)]
pub struct AnswerWords {
    /// Distinct retained symbol spellings in assignment order.
    pub(super) symbols: PersistentTextChunks,
    /// Distinct retained file paths in assignment order.
    pub(super) paths: PersistentTextChunks,
}

/// Worker-local mutable answer dictionary holding interning lookup maps.
///
/// Retained only on the active worker/shard and dropped when evaluation finishes;
/// published answers hold only O(1)-shared [`AnswerWords`] snapshots.
#[derive(Default)]
pub struct AnswerWordsIndex {
    /// Persistent prefix-sharing symbol and path storage shared with published snapshots.
    pub(super) words: AnswerWords,
    /// Reverse lookup from symbol text to compact answer `TextId`.
    pub(super) symbol_ids: FxHashMap<StoredText, TextId>,
    /// Reverse lookup from path text to compact origin ordinal.
    pub(super) path_ids: FxHashMap<StoredText, PathOrdinal>,
}

impl AsRef<AnswerWords> for AnswerWordsIndex {
    #[inline]
    fn as_ref(&self) -> &AnswerWords {
        &self.words
    }
}

/// Read-only view over [`AnswerWords`].
pub struct AnswerWordsRead<'w> {
    /// Borrowed snapshot of [`AnswerWords`].
    pub(super) words: &'w AnswerWords,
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
    pub words: &'a mut AnswerWordsIndex,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

/// Context for direct publication of generalized screen-certified [`CertifiedNodes`].
pub struct CertifiedOutputContext<'a, L, T> {
    /// Proved tree positions, generalized columns, and distinct flag.
    pub certified: CertifiedNodes<'a>,
    /// Actual emit table schema from the prepared plan.
    pub shape: &'a Shape,
    /// Subject column ordinal in `shape`.
    pub subject: ColumnNumber,
    /// Deduplication key column ordinals in `shape`.
    pub keys: &'a [ColumnNumber],
    /// Row retention policy.
    pub rows: RowKeeping,
    /// Visited file identifier.
    pub file: FileId,
    /// Run-wide repository paths.
    pub paths: &'a [SourcePath<'a>],
    /// Lent file syntax tree.
    pub tree: &'a FileColumns,
    /// Selected tree lookup resolving parser-decoded token text.
    pub tree_lookup: &'a T,
    /// Raw file source bytes for `NodeText` slices.
    pub source_bytes: ByteSlice<'a>,
    /// Per-kind `CellWord` table for `NodeKind`.
    pub kind_words: &'a [CellWord],
    /// Per-kind text carriage policy (`Carries` vs `Omitted`) for `NodeText`.
    pub text_kinds: &'a [TextCarriage],
    /// Reserved absent symbol word for the active group.
    pub absent: AbsentWord,
    /// Worker dictionary resolving `kind_words` and `absent`.
    pub dictionary: &'a L,
}

/// Outcome of publishing a generalized [`CertifiedNodes`] candidate.
#[derive(Debug)]
pub enum CertifiedPublish<A> {
    /// Certified rows published cleanly.
    Published(A),
    /// A node span, UTF-8 text, or kind code could fault; caller must fall back to operator eval.
    Fallback,
}
