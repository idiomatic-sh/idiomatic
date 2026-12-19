//! Stream project rows and partial reports in emission order.
use super::schema::{EncodedEntry, TypedEntry};

/// Project an ordered stream without allocating an intermediate batch.
pub trait FormServicePort {
    /// Encode each input on demand. Pass a mutable iterator to resume after an early stop.
    fn project_rows<'a>(
        &self,
        batch: impl IntoIterator<Item = TypedEntry<'a>>,
    ) -> impl Iterator<Item = EncodedEntry<'a>>;
}
