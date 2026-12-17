//! Stop at the first requested relation supported by the language.
use crate::connection::concepts::declared::types::WantedMatch;
use crate::connection::types::Coverage;

/// Stop at the first requested relation supported by the language.
pub trait ManifestServicePort {
    /// Stop at the first requested relation supported by the language.
    fn select(&self, requested: impl Iterator<Item = Coverage>) -> WantedMatch;
}
