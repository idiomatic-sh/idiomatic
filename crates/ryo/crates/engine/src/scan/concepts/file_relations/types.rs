//! Engine relation classification, extent bounds, word-translation caching, and named results.

use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::FileRefusal;
use rustc_hash::FxHashMap;
use ryo_relations::{FileId, RelationName};
use ryo_symbols::{BodyMatch, Dictionary, FrozenDictionary, Intern as _, Lookup as _, TextId};
use ryo_table::{CellWord, Count, Half, ReservedWords, WordMap, WordRenumbering};

/// Classification of the four built-in engine filesystem relations without naming enum variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum EngineRelationKind {
    /// One-column `[File]` inventory relation (`filesystem.file`).
    File,
    /// Two-column `[File, Flag]` permission relation (`filesystem.executable`).
    Executable,
    /// Two-column `[File, Number]` line-count relation (`filesystem.line-count`).
    LineCount,
    /// Three-column `[File, Symbol, Span]` read-failure relation (`filesystem.read-failure`).
    ReadFailure,
}

/// File extent bounds used to validate provider-written `Node`, `Span`, and `File` columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExtentBounds {
    /// Visited file identifier.
    pub home: FileId,
    /// Total elements in the file's syntax tree.
    pub elements: Count,
    /// Total source byte length of the file.
    pub bytes: Count,
}

/// Result of synthesizing one built-in engine filesystem relation.
#[derive(Debug)]
pub(crate) struct EngineFillResult<T> {
    /// Synthesized store table handle.
    pub table: T,
    /// Optional partial read recorded for missing files or metadata failures.
    pub partial: Option<PartialRead>,
}

/// Caches base-prefix `Half` translations by frozen-dictionary body identity and extends
/// file-local translations by exclusive `u64` offsets.
#[derive(Clone, Debug, Default)]
pub(crate) struct WordTranslationCache {
    /// Last seen frozen base dictionary for the active file dictionary.
    base_snapshot: Option<FrozenDictionary>,
    /// Cached run-word IDs for the frozen base prefix (`0..base.count()`).
    base_words: Vec<Half>,
    /// File-local run-word IDs for own words (`base.count()..file_dict.count()`), cleared per file.
    own_words: Vec<Half>,
}

impl WordTranslationCache {
    /// Clears only the per-file own-word suffix while retaining the cached frozen base prefix.
    pub(crate) fn clear_file(&mut self) {
        self.own_words.clear();
    }

    /// Synchronizes cached translations with `file_dict` and builds an immutable [`WordMap`]
    /// snapshot for one validated fill slot.
    pub(crate) fn snapshot(
        &mut self,
        file_dict: &Dictionary,
        run_dict: &mut Dictionary,
        reserved: &ReservedWords,
    ) -> WordMap {
        let base = ryo_symbols::intern::service::base(file_dict);
        let base_len = u64::from(base.count());
        let same_base = match &self.base_snapshot {
            Some(prev) => ryo_symbols::lookup::service::same(prev, base) == BodyMatch::Shared,
            None => false,
        };
        if !same_base {
            self.base_words.clear();
            self.base_words
                .reserve(usize::try_from(base_len).unwrap_or(0_usize));
            for offset in 0_u64..base_len {
                let id = TextId::from(u32::try_from(offset).unwrap_or(u32::MAX));
                let run_id = run_dict.intern(base.text(id));
                self.base_words.push(Half::from(u32::from(run_id)));
            }
            self.base_snapshot = Some(base.clone());
            self.own_words.clear();
        }
        let end = u64::from(file_dict.count());
        let next_start = base_len.saturating_add(u64::try_from(self.own_words.len()).unwrap_or(0));
        if end > next_start {
            for offset in next_start..end {
                let id = TextId::from(u32::try_from(offset).unwrap_or(u32::MAX));
                let run_id = run_dict.intern(file_dict.text(id));
                self.own_words.push(Half::from(u32::from(run_id)));
            }
        }
        let mut map = ryo_table::table::service::word_map(
            WordRenumbering(&self.base_words),
            reserved.clone(),
        );
        for (idx, &run_half) in self.own_words.iter().enumerate() {
            let file_offset = base_len.saturating_add(u64::try_from(idx).unwrap_or(0_u64));
            ryo_table::table::service::own(
                &mut map,
                CellWord::from(file_offset),
                CellWord::from(u64::from(u32::from(run_half))),
            );
        }
        map
    }
}

/// Separate per-schema results, errors, and partials retained from reading named relations.
#[derive(Debug)]
pub(crate) struct NamedReadResult<T> {
    /// Successfully populated named tables keyed by relation name.
    pub tables: FxHashMap<RelationName, T>,
    /// Per-schema refusals retained independently.
    pub errors: FxHashMap<RelationName, FileRefusal>,
    /// Per-schema partial reads retained independently.
    pub partials: FxHashMap<RelationName, PartialRead>,
}

impl<T> Default for NamedReadResult<T> {
    fn default() -> Self {
        Self {
            tables: FxHashMap::default(),
            errors: FxHashMap::default(),
            partials: FxHashMap::default(),
        }
    }
}
