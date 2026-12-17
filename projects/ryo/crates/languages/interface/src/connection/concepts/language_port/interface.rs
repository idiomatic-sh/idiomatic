//! Outbound `LanguagePort` trait consumed by engine project, lint, and validation paths.
use crate::connection::concepts::language_connection::interface::WalkEngineServicePort;
use crate::connection::concepts::project_engine::interface::ProjectEngineServicePort;

use super::errors::LanguageError;
use super::types::{ManifestReading, ProjectAnswer, ProjectToRead};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{FilePath, ProjectEntries};
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::concepts::vocabulary::types::{LinkedNames, UnknownReasons};
use instrumentation::Instruments;
use ryo_relations::description::types::KindVocabularies;

/// Outbound contract exposing all linked languages to the engine.
pub trait LanguagePortServicePort: Send + Sync {
    /// Walk engine retained for each language.
    type Walk: WalkEngineServicePort;
    /// Project engine retained for each language.
    type Project: ProjectEngineServicePort;
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: Instruments;
    /// Returns every linked language in link order.
    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>];

    /// Returns the static kind, field, and fixed-name vocabularies of all linked languages.
    fn kind_vocabularies(&self) -> KindVocabularies;

    /// Returns the display names and build versions of all linked languages.
    fn linked(&self) -> LinkedNames;

    /// Reads one repository project through every linked language in link order.
    /// Appends rows and partial reports only after every language succeeds and receipts agree.
    ///
    /// # Errors
    ///
    /// Returns `LanguageError::Manifest` when a language fails to resolve, alters the
    /// observation receipt, or conflicts with another language's unlisted manifests.
    fn project(
        &self,
        project: &ProjectToRead<'_>,
        symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError>;

    /// Returns deduplicated candidate project entries requested by all linked languages.
    fn project_entries(&self, project: &ProjectToRead<'_>) -> ProjectEntries;

    /// Reports whether any linked language reads `path` as a manifest.
    fn reads_manifest(&self, path: &FilePath) -> ManifestReading;

    /// Returns deduplicated unknown-name reasons declared across all linked languages.
    fn unknown_reasons(&self) -> UnknownReasons;
}
