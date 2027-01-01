//! Pure query-DSL global environment service port independent of any host script VM.

use super::types::DslGlobalCatalog;

/// Domain service exposing the canonical Ryo query-DSL global binding catalog.
pub(crate) trait DslServicePort: Send + Sync {
    /// Return all top-level native DSL global bindings (`select`, `query`, modifiers, helpers).
    fn globals(&self) -> DslGlobalCatalog;
}
