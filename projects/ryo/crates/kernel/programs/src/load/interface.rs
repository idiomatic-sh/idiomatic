//! Load compatible packs into one set of prepared programs.

use super::types::{LoadRequest, LoadedRules};

/// Load compatible packs into one set of prepared programs.
pub trait LoadServicePort: Send + Sync {
    /// Lower all rules, preparing the accepted ones and recording the refusals.
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules;
}
