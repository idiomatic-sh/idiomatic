//! Reserved run words shared across a worker's snapshots.

use crate::tables::types::{CellWord, Half};
use rustc_hash::FxHashMap;
use std::rc::Rc;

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
    pub(crate) fn lookup(&self, word: u64) -> u32 {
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
