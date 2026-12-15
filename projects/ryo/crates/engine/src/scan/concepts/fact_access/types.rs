//! Scoped provider borrows for rendering and the no-lend fact source.

use ryo_symbols::intern::types::Dictionary;
use std::cell::RefCell;

/// Zero-sized uninhabited fact provider used on the no-lend path instead of `dyn FactSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoFactSource;

/// Step-scoped syntax renderer returned by `FileResources::renderer`.
pub(crate) struct StepRenderer<'a, 'f, F, I> {
    /// Resolve rendered spellings.
    pub dictionaries: &'a I,
    /// Disjoint mutable borrow of the run dictionary for spelling translation.
    pub run_words: &'a mut Dictionary,
    /// Scoped borrow of the concrete `FactSource`.
    pub facts: Option<&'a RefCell<&'f mut F>>,
    /// Scoped borrow of the file dictionary used by `FactSource::render`.
    pub file_words: Option<&'a RefCell<&'f mut Dictionary>>,
}
