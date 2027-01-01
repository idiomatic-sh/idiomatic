//! Canonical host-language query binding port trait.

use super::errors::BindingError;
use super::types::{LoadedRules, Request};

/// Contract implemented by every host-language query binding adapter.
pub trait BindingServicePort: Send + Sync {
    /// Validate and evaluate `request` into ordered typed [`LoadedRules`] definitions.
    ///
    /// # Errors
    /// Returns [`BindingError`] on malformed requests, unresolved/cyclic imports,
    /// script faults, or invalid exported query specs.
    fn load(&self, request: Request) -> Result<LoadedRules, BindingError>;
}
