//! Public answer word dictionary, row-keeping policy, emit descriptor, placement, and absent-word types.

use core::fmt;
use core::marker::PhantomData;
use rustc_hash::FxHashMap;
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

/// Shared reference-counted UTF-8 spelling stored inside [`AnswerWordsInner`].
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

/// Backing storage shared across all answers published by one worker run.
#[derive(Debug, Default)]
pub(crate) struct AnswerWordsInner {
    /// Decoded symbol text keyed by run `TextId`.
    pub symbols: FxHashMap<TextId, StoredText>,
    /// Distinct retained file paths in assignment order.
    pub paths: Vec<StoredText>,
    /// Reverse lookup from path text to compact origin ordinal.
    pub path_ids: FxHashMap<StoredText, PathOrdinal>,
}

/// Shared worker answer dictionary storing only texts and paths referenced by kept rows.
#[derive(Clone, Debug, Default)]
pub struct AnswerWords(Arc<RwLock<AnswerWordsInner>>);

impl From<Arc<RwLock<AnswerWordsInner>>> for AnswerWords {
    #[inline]
    fn from(inner: Arc<RwLock<AnswerWordsInner>>) -> Self {
        Self(inner)
    }
}

impl AsRef<Arc<RwLock<AnswerWordsInner>>> for AnswerWords {
    #[inline]
    fn as_ref(&self) -> &Arc<RwLock<AnswerWordsInner>> {
        &self.0
    }
}

/// Read-locked view over [`AnswerWords`].
#[derive(Debug)]
pub struct AnswerWordsRead<'w>(RwLockReadGuard<'w, AnswerWordsInner>);

impl<'w> From<RwLockReadGuard<'w, AnswerWordsInner>> for AnswerWordsRead<'w> {
    #[inline]
    fn from(guard: RwLockReadGuard<'w, AnswerWordsInner>) -> Self {
        Self(guard)
    }
}

impl AsRef<AnswerWordsInner> for AnswerWordsRead<'_> {
    #[inline]
    fn as_ref(&self) -> &AnswerWordsInner {
        &self.0
    }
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
