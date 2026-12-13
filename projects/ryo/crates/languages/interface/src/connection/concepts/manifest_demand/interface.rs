//! Demand for the registered manifest relations.

use crate::connection::concepts::manifest::types::WantedMatch;
use crate::connection::types::Coverage;

/// Select only requests with at least one supported manifest relation.
pub trait ManifestDemand: Send + Sync {
    /// Stop at the first relation answered by this project.
    #[must_use = "use the demand verdict before resolving the project"]
    fn select(&self, requested: impl Iterator<Item = Coverage>) -> WantedMatch;
}
