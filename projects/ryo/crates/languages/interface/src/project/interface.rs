//! Repository-level `ProjectUseCase` contract implemented by language crates.

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::manifest::types::{
    ManifestReader, ProjectRequest, Resolved, Support,
};
use crate::connection::errors::ProjectError;
use ryo_relations::{FileId, RowWriter};

/// Generates one required manifest relation method per manifest catalog relation.
macro_rules! manifest_methods {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        $(
            #[doc = stringify!($module)]
            fn $module(&self) -> Support<ManifestReader<::ryo_relations::$module::$variant, Self::Derived>>;
        )*
    };
}

/// Repository manifest and cross-file project contract implemented by a language crate.
pub trait ProjectUseCase: Send + Sync {
    /// Derived manifest state produced by `resolve` and passed to manifest readers for this run.
    type Derived: Send + Sync + 'static;

    /// Appends candidate entry paths needed for one file's project relations.
    fn file_entries(
        &self,
        request: &ProjectRequest,
        file: FileId,
        bytes: &Bytes,
        out: &mut ProjectEntries,
    );

    /// Writes one project file's rows into `rows`.
    ///
    /// # Errors
    ///
    /// Returns `ProjectError::Unsupported` when the language only resolves project relations
    /// across all files together, or `ProjectError::{Context, Manifest}` on failure.
    fn file_rows(
        &self,
        request: &ProjectRequest,
        file: FileId,
        bytes: &Bytes,
        observed: &ObservedEntries,
        symbols: &mut Symbols,
        rows: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError>;

    /// Manifest basenames recognized by this language.
    fn manifests(&self) -> &'static [ManifestName];

    /// Classifies an explicitly requested primary file without performing IO.
    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole;

    /// Appends candidate entry paths needed for the repository-wide project read.
    fn project_entries(&self, request: &ProjectRequest, out: &mut ProjectEntries);

    /// Resolves repository manifests once per project request.
    ///
    /// # Errors
    ///
    /// Returns `ProjectError::Manifest` or `ProjectError::Context` if tools cannot run.
    fn resolve(&self, request: &ProjectRequest) -> Result<Resolved<Self::Derived>, ProjectError>;

    ryo_relations::each_relation!(manifest_methods);
}
