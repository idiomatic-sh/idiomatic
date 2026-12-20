//! Open, mutate and publish dictionaries.
use super::types::{Dictionary, DictionaryRestoreFault, DictionarySnapshot, TextIds};
use crate::lookup::interface::LookupServicePort;
use crate::lookup::types::{FrozenDictionary, TextBytes, TextId};
use instrumentation::Instruments as InstrumentationInstruments;

/// Assign contiguous IDs to ordinary or reserved spellings and retain immutable snapshots.
pub trait InternServicePort: LookupServicePort {
    /// Measures operations throughout a dictionary's lifetime.
    type Instruments: InstrumentationInstruments;
    /// Create a file layer retaining its base on clear.
    #[must_use = "use the writable layer to intern file words"]
    fn layer(&self, base: &FrozenDictionary) -> Dictionary;
    /// Create an independent worker whose seed is discarded on clear.
    #[must_use = "use the returned dictionary for independent worker writes"]
    fn seeded(&self, words: &FrozenDictionary) -> Dictionary;
    /// Borrow the file origin.
    fn base<'a>(&self, words: &'a Dictionary) -> &'a FrozenDictionary;
    /// Remove additions and release oversized suffixes.
    fn clear(&self, words: &mut Dictionary);
    /// Keep an immutable view while allowing further edits.
    #[must_use = "retain the shared view while the writer continues"]
    fn share(&self, words: &Dictionary) -> FrozenDictionary;
    /// Finalize a layer, retaining its existing spelling buffers.
    #[must_use = "retain the frozen dictionary for readers"]
    fn freeze(&self, words: Dictionary) -> FrozenDictionary;
    /// Return the existing ordinary ID or append this spelling.
    ///
    /// # Panics
    /// Inserting beyond the last 32-bit ID exceeds capacity.
    fn intern(&self, words: &mut Dictionary, text: TextBytes<'_>) -> TextId;
    /// Append a distinct ID that can be read but never found by spelling.
    ///
    /// # Panics
    /// Reserving beyond the last 32-bit ID exceeds capacity.
    fn reserve(&self, words: &mut Dictionary, text: TextBytes<'_>) -> TextId;
    /// Append one ID per successful input in order.
    ///
    /// # Errors
    /// Stop at the first failed input and return its error without reading further.
    fn intern_all<B, E>(
        &self,
        words: &mut Dictionary,
        input: impl IntoIterator<Item = Result<B, E>>,
        ids: &mut TextIds,
    ) -> Result<(), E>
    where
        B: AsRef<[u8]>;
    /// Capture an immutable dictionary preserving slot order and reservations.
    ///
    /// # Errors
    /// Reject counts and byte offsets that exceed the snapshot format.
    fn snapshot_frozen(
        &self,
        words: &FrozenDictionary,
    ) -> Result<DictionarySnapshot, DictionaryRestoreFault>;
    /// Rebuild a frozen dictionary and both indexes in a single pass over its slots.
    ///
    /// # Errors
    /// Reject malformed boundaries, invalid reservations, overflow and duplicate spellings.
    fn restore_frozen(
        &self,
        snapshot: DictionarySnapshot,
    ) -> Result<FrozenDictionary, DictionaryRestoreFault>;
}
