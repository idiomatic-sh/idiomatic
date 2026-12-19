//! The `postcard` adapter's failures.

/// Why an operation of `postcard` failed: the store's bytes are no store of this build, each a cold miss, which the
/// adapter loads as nothing kept and writes anew.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CheckStorePostcardError {
    /// The bytes do not decode as a store: it is rebuilt, never migrated.
    #[error("the bytes do not decode as a store: {0}")]
    Undecodable(postcard::Error),
    /// Another build wrote the store.
    #[error("another build wrote the store")]
    OtherBuild,
    /// A row names a text or scan index the store does not hold.
    #[error("a row names a text or scan index the store does not hold")]
    Unnamed,
    /// Trailing bytes follow the store.
    #[error("trailing bytes follow the store")]
    Damaged,
}
