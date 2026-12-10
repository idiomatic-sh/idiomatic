//! Erased `ProjectEngine` contract stored inside `LanguageConnection`.

use super::types::{ProjectRequest, Resolved};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::errors::ProjectError;
use crate::connection::types::Coverage;
use ryo_relations::{FileId, Relation, RowWriter};

/// Erased project engine stored inside `LanguageConnection`.
pub trait ProjectEngine: Send + Sync {
    /// Static coverage verdict for `relation` from the project reader.
    fn coverage(&self, relation: Relation) -> Coverage;

    /// Appends candidate entries needed for one file's project relations.
    fn file_entries(
        &self,
        request: &ProjectRequest,
        file: FileId,
        bytes: &Bytes,
        entries: &mut ProjectEntries,
    );

    /// Emits project rows for one file into a concrete `ProjectFileRows` sink.
    ///
    /// # Errors
    ///
    /// Returns `ProjectError` when per-file project reading is unsupported or fails.
    fn file_rows(
        &self,
        request: &ProjectRequest,
        file: FileId,
        bytes: &Bytes,
        observed: &ObservedEntries,
        symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError>;

    /// Manifest filenames recognized by this language.
    fn manifest_names(&self) -> &'static [ManifestName];

    /// Classifies an explicitly requested primary file without IO.
    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole;

    /// Resolves manifests and emits all requested project relations into `out`.
    ///
    /// # Errors
    ///
    /// Returns `ProjectError` when project resolution fails.
    fn project(
        &self,
        request: &ProjectRequest,
        symbols: &mut Symbols,
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
        out: &mut dyn RowWriter,
    ) -> Result<Resolved, ProjectError>;

    /// Appends candidate entries needed for the whole project read.
    fn project_entries(&self, request: &ProjectRequest, entries: &mut ProjectEntries);
}
