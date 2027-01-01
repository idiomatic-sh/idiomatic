//! Inbound `load` use-case contract evaluating authored Starlark packs into typed Ryo rules.

use super::errors::LoadError;
use super::types::{PackReport, PackRequest};

/// Inbound use case validating and evaluating Starlark query packs into ordered [`PackReport`] rules.
pub trait LoadUseCase: Send + Sync {
    /// Validate and evaluate `request` into ordered typed rules.
    ///
    /// # Errors
    /// Returns [`LoadError`] on malformed requests, unresolved/cyclic imports,
    /// script faults, or invalid exported query specifications.
    fn load(&self, request: PackRequest) -> Result<PackReport, LoadError>;
}
