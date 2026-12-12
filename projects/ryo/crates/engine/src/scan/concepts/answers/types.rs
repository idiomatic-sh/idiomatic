//! Public answer word dictionary, row-keeping policy, emit descriptor, placement, and absent-word types.

use core::fmt;
use core::marker::PhantomData;
use rustc_hash::FxHashMap;
use ryo_language::SourcePath;
use ryo_operators::{FileBuffers, PreparedProgram};
use ryo_programs::BoundEmit;
use ryo_relations::FileId;
use ryo_symbols::TextId;
use ryo_table::{ByteSpan, RowNumber, Tables};
use ryo_tree::{Line, LineColumn};
use std::sync::{Arc, RwLock, RwLockReadGuard};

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

impl fmt::Display for AnswerText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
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
pub(crate) struct StoredText(pub Arc<str>);

impl From<&str> for StoredText {
    #[inline]
    fn from(value: &str) -> Self {
        Self(Arc::from(value))
    }
}

impl core::borrow::Borrow<str> for StoredText {
    #[inline]
    fn borrow(&self) -> &str {
        self.0.as_ref()
    }
}

/// Compact 32-bit file origin ordinal stored in published `File` and `Node` cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct PathOrdinal(u32);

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

/// Lock-protected symbol and path storage shared across all answers published by one worker run.
#[derive(Debug, Default)]
pub(crate) struct AnswerWordsStorage {
    /// Distinct retained symbol spellings in assignment order.
    pub symbols: Vec<StoredText>,
    /// Reverse lookup from symbol text to compact answer `TextId`.
    pub symbol_ids: FxHashMap<StoredText, TextId>,
    /// Distinct retained file paths in assignment order.
    pub paths: Vec<StoredText>,
    /// Reverse lookup from path text to compact origin ordinal.
    pub path_ids: FxHashMap<StoredText, PathOrdinal>,
}

/// Shared worker answer dictionary storing only texts and paths referenced by kept rows.
#[derive(Clone, Debug, Default)]
pub struct AnswerWords {
    /// Shared lock-protected symbol and path storage.
    pub(super) storage: Arc<RwLock<AnswerWordsStorage>>,
}

/// Read-locked view over [`AnswerWords`].
#[derive(Debug)]
pub struct AnswerWordsRead<'w> {
    /// Active read lock guard over [`AnswerWordsStorage`].
    pub(super) guard: RwLockReadGuard<'w, AnswerWordsStorage>,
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

/// Borrowed inputs passed to [`AnswerTable::publish`].
pub struct PublishAnswers<'a, S, L>
where
    S: Tables,
{
    /// Shared cross-worker answer word dictionary.
    pub words: &'a AnswerWords,
    /// Worker operator buffers holding the materialized emit node.
    pub buffers: &'a mut FileBuffers<S>,
    /// Prepared program supplying the emit node's schema.
    pub plan: &'a PreparedProgram,
    /// Bound emit layout, retention policy, admitted files, and node origin.
    pub emit: AnswerEmit<'a>,
    /// Reserved absent-word identifier in the source dictionary.
    pub absent: AbsentWord,
    /// Symbol lookup decoding source text cells.
    pub source: &'a L,
    /// Run path table indexed by `FileId`.
    pub paths: &'a [SourcePath<'a>],
}

impl<S, L> fmt::Debug for PublishAnswers<'_, S, L>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(PublishAnswers))
            .field(stringify!(emit), &self.emit)
            .field(stringify!(absent), &self.absent)
            .field(stringify!(paths), &self.paths.len())
            .finish_non_exhaustive()
    }
}

/// Publishes materialized emit tables into store-packed `S::Answers`.
#[derive(Debug)]
pub struct AnswerTable<S>
where
    S: Tables,
{
    /// Ties publication to the table backend without holding a store.
    backend: PhantomData<fn() -> S>,
}

/// Packed 64-bit typed cell value staged prior to writing into `S::Answers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TypedWord(u64);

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
pub(crate) struct TypedCandidate {
    /// Original row ordinal in the source table for location lookup.
    pub row: RowNumber,
    /// Typed words in schema column order.
    pub words: Box<[TypedWord]>,
}

/// Context for direct publication of screen-certified [`crate::screen::types::CertifiedNodes`].
pub(crate) struct CertifiedOutputContext<'a, L> {
    /// Proved tree positions, generalized columns, and distinct flag.
    pub certified: crate::screen::types::CertifiedNodes<'a>,
    /// Actual emit table schema from the prepared plan.
    pub shape: &'a ryo_table::Shape,
    /// Subject column ordinal in `shape`.
    pub subject: ryo_table::ColumnNumber,
    /// Deduplication key column ordinals in `shape`.
    pub keys: &'a [ryo_table::ColumnNumber],
    /// Row retention policy.
    pub rows: RowKeeping,
    /// Visited file identifier.
    pub file: FileId,
    /// Run-wide repository paths.
    pub paths: &'a [SourcePath<'a>],
    /// Lent file syntax tree.
    pub tree: &'a ryo_tree::FileTree,
    /// Raw file source bytes for `NodeText` slices.
    pub source_bytes: ryo_language::ByteSlice<'a>,
    /// Per-kind `CellWord` table for `NodeKind`.
    pub kind_words: &'a [ryo_table::CellWord],
    /// Per-kind text carriage policy (`Carries` vs `Omitted`) for `NodeText`.
    pub text_kinds: &'a [ryo_operators::TextCarriage],
    /// Reserved absent symbol word for the active group.
    pub absent: AbsentWord,
    /// Worker dictionary resolving `kind_words` and `absent`.
    pub dictionary: &'a L,
}

/// Outcome of publishing a generalized [`crate::screen::types::CertifiedNodes`] candidate.
pub(crate) enum CertifiedPublish<A> {
    /// Certified rows published cleanly.
    Published(A),
    /// A node span, UTF-8 text, or kind code could fault; caller must fall back to operator eval.
    Fallback,
}

/// Whether one candidate row passes the admitted-file filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowAdmission {
    /// Row passes admission and is typed.
    Admitted,
    /// Row is excluded by the admitted-file filter.
    Skipped,
}

/// Batch of typed candidates and their corresponding byte spans for certified location emission.
pub(crate) struct LocatedBatch {
    /// Retained candidates after deduplication.
    pub candidates: Vec<TypedCandidate>,
    /// Original byte spans indexed by candidate row ordinal.
    pub spans: Vec<ByteSpan>,
}
