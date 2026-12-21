//! What the `check_store` port asks of the outside, in the core's own vocabulary.

use super::errors::CheckStoreError;
use super::types::Stored;

/// What every `check_store` adapter implements.
pub trait CheckStorePort: std::fmt::Debug + Send + Sync {
    /// What the product's store keeps, read whole; nothing when there is no store, it cannot be read, or another build
    /// wrote it.
    fn load(&self) -> Stored;

    /// Withdraw the previous report before running tools. Only this check may reuse its contents.
    ///
    /// # Errors
    ///
    /// `Unwritable` if the previous report cannot be withdrawn. The check must stop before measuring.
    fn take(&self) -> Result<Stored, CheckStoreError>;

    /// Publish diagnostics first, then atomically install `stored` as the report for `up` and `down`.
    ///
    /// # Errors
    ///
    /// `Unwritable` when the store's directory cannot be written.
    fn keep(&self, stored: &Stored) -> Result<(), CheckStoreError>;
}
