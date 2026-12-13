//! Add ordinary or reserved entries to a dictionary.

use crate::lookup::{
    interface::Lookup,
    types::{FrozenDictionary, TextBytes, TextId},
};

/// Allocates contiguous IDs, retaining earlier assignments.
pub trait Intern: Lookup {
    /// Return the existing ordinary ID or append this spelling.
    ///
    /// # Panics
    /// Inserting a new slot beyond the last 32-bit ID exceeds capacity.
    fn intern(&mut self, text: TextBytes<'_>) -> TextId;
    /// Append a distinct ID that can be read but never found by spelling.
    ///
    /// # Panics
    /// Reserving a slot beyond the last 32-bit ID exceeds capacity.
    fn reserve(&mut self, text: TextBytes<'_>) -> TextId;
    /// Emit one ID per successful input, stopping immediately on the first error.
    ///
    /// # Errors
    /// Returns the first error from the input stream.
    fn intern_all<B, E>(
        &mut self,
        words: impl IntoIterator<Item = Result<B, E>>,
        emit: impl FnMut(TextId),
    ) -> Result<(), E>
    where
        B: AsRef<[u8]>;
}

/// Opens independent file and worker dictionaries with the composition root's instruments.
pub trait Dictionaries: Clone + Send + Sync + 'static
where
    super::types::Dictionary<Self::Instruments>: Intern,
{
    /// Measures every dictionary opened by this factory.
    type Instruments: instrumentation::Instruments;

    /// Open a writable file suffix. Clearing the suffix retains the supplied base.
    #[must_use = "use the writable layer to intern file words"]
    fn layer(&self, base: &FrozenDictionary) -> super::types::Dictionary<Self::Instruments>;

    /// Open an independent worker suffix. Clearing it also removes the seed.
    #[must_use = "use the returned dictionary for independent worker writes"]
    fn seeded(&self, words: &FrozenDictionary) -> super::types::Dictionary<Self::Instruments>;
}
