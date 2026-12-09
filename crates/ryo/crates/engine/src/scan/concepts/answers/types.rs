//! Public answer word dictionary, row-keeping policy, emit descriptor, placement, and absent-word types.

use core::fmt;
use core::marker::PhantomData;
use rustc_hash::FxHashMap;
use ryo_language::{SourcePath, ToolMessage};
use ryo_programs::BoundEmit;
use ryo_relations::FileId;
use ryo_symbols::{TextBytes, TextId};
use ryo_table::{CellWord, Tables};
use ryo_tree::{Line, LineColumn};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};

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
pub(crate) struct StoredText(Arc<str>);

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

impl StoredText {
    /// Clones the text into an owned [`AnswerText`].
    #[must_use = "Return or compare the owned AnswerText."]
    pub(crate) fn to_answer_text(&self) -> AnswerText {
        AnswerText::from(self.0.as_ref().to_owned())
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

impl AnswerWordsInner {
    /// Interns a repository path and returns its compact origin ordinal.
    ///
    /// # Errors
    ///
    /// Returns [`ToolMessage`] if the path table overflows `u32`.
    pub(crate) fn intern_path(&mut self, path: SourcePath<'_>) -> Result<PathOrdinal, ToolMessage> {
        let path_str = path.as_ref();
        if let Some(&existing) = self.path_ids.get(path_str) {
            return Ok(existing);
        }
        let raw =
            u32::try_from(self.paths.len()).map_err(|err| ToolMessage::from(err.to_string()))?;
        let ordinal = PathOrdinal::from(raw);
        let key = StoredText::from(path_str);
        self.paths.push(key.clone());
        let _old = self.path_ids.insert(key, ordinal);
        Ok(ordinal)
    }

    /// Validates UTF-8 and interns a symbol spelling under its source `TextId` if not yet present.
    ///
    /// # Errors
    ///
    /// Returns [`ToolMessage`] if `bytes` is not valid UTF-8.
    pub(crate) fn insert_symbol_bytes(
        &mut self,
        id: TextId,
        bytes: TextBytes<'_>,
    ) -> Result<(), ToolMessage> {
        if self.symbols.contains_key(&id) {
            return Ok(());
        }
        let raw: &[u8] = bytes.into();
        let text = core::str::from_utf8(raw).map_err(|err| ToolMessage::from(err.to_string()))?;
        let _old = self.symbols.insert(id, StoredText::from(text));
        Ok(())
    }

    /// Borrows a previously interned symbol text by `TextId`.
    #[must_use = "Inspect the resolved symbol text for row comparison or decoding."]
    pub(crate) fn symbol_text(&self, id: TextId) -> Option<&StoredText> {
        self.symbols.get(&id)
    }

    /// Borrows a previously interned path text by [`PathOrdinal`].
    #[must_use = "Inspect the resolved path text for row comparison or decoding."]
    pub(crate) fn path_text(&self, id: PathOrdinal) -> Option<&StoredText> {
        match usize::try_from(u32::from(id)) {
            Ok(idx) => self.paths.get(idx),
            Err(_) => None,
        }
    }
}

/// Shared worker answer dictionary storing only texts and paths referenced by kept rows.
#[derive(Clone, Debug, Default)]
pub struct AnswerWords {
    /// Lock-protected word storage shared by reference count across answers of one run.
    inner: Arc<RwLock<AnswerWordsInner>>,
}

impl AnswerWords {
    /// Creates an empty shared answer dictionary for one run.
    #[must_use = "Pass AnswerWords to AnswerTable::publish and attach it to RuleAnswer::Rows."]
    pub fn new() -> Self {
        Self::default()
    }

    /// Acquires a read guard held across a full decoding loop rather than per cell.
    #[must_use = "Decode answer cells through the returned read guard."]
    pub fn read(&self) -> AnswerWordsRead<'_> {
        let guard = self.inner.read().unwrap_or_else(PoisonError::into_inner);
        AnswerWordsRead { guard }
    }

    /// Executes a write closure under the exclusive dictionary lock.
    pub(crate) fn with_write<R>(&self, action: impl FnOnce(&mut AnswerWordsInner) -> R) -> R {
        let mut guard = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        action(&mut guard)
    }
}

/// Read-locked view over [`AnswerWords`].
#[derive(Debug)]
pub struct AnswerWordsRead<'w> {
    /// Active read guard into the shared dictionary.
    guard: RwLockReadGuard<'w, AnswerWordsInner>,
}

impl AnswerWordsRead<'_> {
    /// Decodes a `Symbol` cell word to its UTF-8 text.
    #[must_use = "Inspect the decoded AnswerWord when formatting findings."]
    pub fn text(&self, cell: CellWord) -> AnswerWord {
        let raw = u64::from(cell);
        match u32::try_from(raw) {
            Ok(id) => match self.guard.symbol_text(TextId::from(id)) {
                Some(text) => AnswerWord::Known(text.to_answer_text()),
                None => AnswerWord::Unknown,
            },
            Err(_) => AnswerWord::Unknown,
        }
    }

    /// Decodes a `File` cell word to its repository-relative path.
    #[must_use = "Inspect the decoded AnswerWord when formatting finding paths."]
    pub fn path(&self, cell: CellWord) -> AnswerWord {
        let raw = u64::from(cell);
        match u32::try_from(raw) {
            Ok(id) => match self.guard.path_text(PathOrdinal::from(id)) {
                Some(path) => AnswerWord::Known(path.to_answer_text()),
                None => AnswerWord::Unknown,
            },
            Err(_) => AnswerWord::Unknown,
        }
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
