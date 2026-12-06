//! Add ordinary or reserved entries to a dictionary.

use crate::lookup::{
    interface::Lookup,
    types::{TextBytes, TextId},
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
        mut emit: impl FnMut(TextId),
    ) -> Result<(), E>
    where
        B: AsRef<[u8]>,
    {
        for word in words {
            emit(self.intern(TextBytes::from(word?.as_ref())));
        }
        Ok(())
    }
}
