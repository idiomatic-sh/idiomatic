//! File-to-run symbol translation for a bound relation.

use super::types::{CellWord, Half, WordRenumbering};
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// The dictionary captured for one bound relation.
#[derive(Clone, Debug)]
pub struct WordMap {
    /// File dictionary identifiers index contiguous run identifiers.
    prefix: Vec<u32>,
    /// Shared reserved entries and the fallback identifier.
    reserved: ReservedWords,
}

impl WordMap {
    /// Copies the compact base dictionary into this snapshot.
    #[must_use]
    pub fn new(base: WordRenumbering<'_>, reserved: ReservedWords) -> Self {
        Self {
            prefix: base.0.iter().copied().map(u32::from).collect(),
            reserved,
        }
    }

    /// Appends the next own word to the file dictionary.
    ///
    /// # Panics
    ///
    /// The file identifier must follow the prefix and the run identifier must fit in 32 bits.
    pub fn own(&mut self, file_word: CellWord, run_word: CellWord) {
        assert_eq!(
            usize::try_from(u64::from(file_word)),
            Ok(self.prefix.len()),
            "own words follow the file prefix"
        );
        let run = u32::try_from(u64::from(run_word));
        assert!(run.is_ok(), "own word exceeds a run identifier");
        self.prefix.push(run.unwrap_or_default());
    }

    /// Looks up a prefix entry, a reserved word, or the run's absent word.
    #[must_use]
    pub fn run_word(&self, file_word: CellWord) -> CellWord {
        let raw = u64::from(file_word);
        let number = self
            .prefix
            .get(usize::try_from(raw).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or_else(|| self.reserved.lookup(raw));
        CellWord::from(u64::from(number))
    }
}

/// The reserved translations and fallback word for a run.
#[derive(Clone, Debug)]
pub struct ReservedWords {
    /// Run identifiers keyed by their representable reserved input.
    words: Rc<FxHashMap<Half, u32>>,
    /// The run's missing-word identifier.
    absent: u32,
}

impl ReservedWords {
    /// Creates the initially empty reserved dictionary.
    ///
    /// # Panics
    ///
    /// The absent word must be a compact run identifier.
    #[must_use]
    pub fn new(absent: CellWord) -> Self {
        let number = u32::try_from(u64::from(absent));
        assert!(number.is_ok(), "absent word exceeds a run identifier");
        Self {
            absent: number.unwrap_or_default(),
            words: Rc::default(),
        }
    }

    /// Records a reserved translation for subsequent snapshots.
    ///
    /// # Panics
    ///
    /// Both identifiers must fit in a dictionary word.
    pub fn reserve(&mut self, file_word: CellWord, run_word: CellWord) {
        let file = u32::try_from(u64::from(file_word));
        let run = u32::try_from(u64::from(run_word));
        assert!(
            file.is_ok() && run.is_ok(),
            "reserved word exceeds a dictionary identifier"
        );
        let _previous = Rc::make_mut(&mut self.words).insert(
            Half::from(file.unwrap_or_default()),
            run.unwrap_or_default(),
        );
    }

    /// Translates a word outside the prefix, including out-of-range input.
    fn lookup(&self, word: u64) -> u32 {
        match u32::try_from(word) {
            Ok(key) => self
                .words
                .get(&Half::from(key))
                .copied()
                .unwrap_or(self.absent),
            Err(_) => self.absent,
        }
    }
}
