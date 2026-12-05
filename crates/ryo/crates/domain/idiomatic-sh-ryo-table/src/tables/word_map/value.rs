//! Compact file-to-run dictionary snapshot.

use super::reserved_words::value::ReservedWords;
use crate::tables::types::{CellWord, WordRenumbering};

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
        let number = usize::try_from(raw)
            .ok()
            .and_then(|index| self.prefix.get(index))
            .copied()
            .unwrap_or_else(|| self.reserved.lookup(raw));
        CellWord::from(u64::from(number))
    }
}
