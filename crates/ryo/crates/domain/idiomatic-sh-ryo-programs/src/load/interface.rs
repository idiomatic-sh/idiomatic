//! Use-case contract for loading a compatible rule group.

use crate::load::types::{LoadRequest, LoadedRules};

/// Prepares one group of rules sharing referenced host declarations.
pub trait Load: Send + Sync {
    /// Lowers every rule of the call, preparing each accepted rule's own plan and recording refusals.
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules;
}
