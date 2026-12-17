//! Ordered language registrations.
use crate::author::types::SourcePath;
use crate::connection::concepts::language_connection::interface::WalkEngineServicePort;
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::project_engine::interface::ProjectEngineServicePort;
use crate::connection::concepts::vocabulary::types::SkippedDirectory;
use crate::connection::types::Recognition;
use ryo_relations::description::types::{KindVocabularies, LanguageName};
use std::collections::BTreeMap;

/// Query the registrations chosen by the owner.
pub trait LanguagesServicePort: Send + Sync {
    /// Walk engine shared by each connection.
    type Walk: WalkEngineServicePort;
    /// Project engine shared by each connection.
    type Project: ProjectEngineServicePort;
    /// Return the original registration order.
    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>];
    /// Test a path against the registered languages.
    fn reads(&self, path: SourcePath<'_>) -> Recognition;
    /// Collect owners for each skipped directory.
    fn skipped(&self) -> BTreeMap<SkippedDirectory, Vec<&LanguageName>>;
    /// Export indexed vocabulary slots in registration order.
    fn collect(&self) -> KindVocabularies;
}
