//! Register the checked language identity with its selected workers.
use super::types::{LanguageBuild, LanguageConnection};
use ryo_relations::description::types::LanguageName;
/// Bind the two selected engines to a checked language identity.
pub trait ConnectionServicePort {
    /// Worker engine selected for this registration.
    type Walk;
    /// Project implementation from the same registration.
    type Project;
    /// Retain shared engine ownership for the lifetime of the registration.
    fn connect(
        self,
        name: LanguageName,
        build: LanguageBuild,
    ) -> LanguageConnection<Self::Walk, Self::Project>;
}
