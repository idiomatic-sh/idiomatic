//! Validate provider output and bind dictionary words on the owning worker.

use ryo_table::{TableColumns, TableError, Tables, WordMap};

/// Validate provider output and bind dictionary words on the owning worker.
pub trait WorkerFills<S: Tables> {
    /// Open the store's raw provider fill.
    fn write_filled(&mut self, shape: &S::Prepared) -> S::Filler;
    /// Validate fill widths and lengths before exposing its words.
    ///
    /// # Errors
    /// Returns the store error if filled columns do not agree with their prepared schema.
    fn filled(&mut self, filler: S::Filler) -> Result<S::Validated, TableError>;
    /// Borrow untranslated sequential columns from a validated fill.
    fn raw<'t>(&self, slot: &'t S::Validated) -> impl TableColumns + Copy + 't + use<'t, S, Self>
    where
        S: 't;
    /// Install the worker's word map only on the first whole bind.
    fn bind_words(&mut self, slot: &S::Validated, make: impl FnOnce() -> WordMap);
    /// Return the translated table handle.
    fn bound(&self, slot: &S::Validated) -> S::Table;
}
