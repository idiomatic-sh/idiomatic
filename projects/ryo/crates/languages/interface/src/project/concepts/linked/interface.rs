//! Linked `ProjectEngine` contract stored inside `LanguageConnection`.

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::manifest::types::{PerFileSupport, ProjectRequest, Resolved};
use crate::connection::concepts::manifest_item::interface::ManifestRoute;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::errors::ProjectError;
use crate::connection::types::Coverage;
use crate::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_relations::{catalog::types::Relation, cells::types::FileId};

/// Linked project engine stored inside `LanguageConnection`.
pub trait LinkedServicePort: Send + Sync {
    /// Static coverage verdict for `relation` from the project reader.
    fn coverage(&self, relation: Relation) -> Coverage;

    /// Static per-file project resolution capability of this language.
    fn per_file_support(&self) -> PerFileSupport;

    /// Static project relations this language resolves per-file (`&[]` when unsupported).
    fn per_file_relations(&self) -> &'static [Relation];

    /// Appends candidate entries needed for one file's project relations.
    fn file_entries(
        &self,
        request: &ProjectRequest<'_>,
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
        request: &ProjectRequest<'_>,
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

    /// Resolves manifests and appends requested rows and partial reports to `out` in order.
    /// This is raw engine output. A provider can emit before failing. The language port
    /// stages all providers in a private batch and publishes it only after every read
    /// succeeds and its observation receipt matches the request.
    ///
    /// # Errors
    ///
    /// Returns `ProjectError` when project resolution fails.
    fn project(
        &self,
        request: &ProjectRequest<'_>,
        symbols: &mut Symbols,
        out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError>;

    /// Appends candidate entries needed for the whole project read.
    fn project_entries(&self, request: &ProjectRequest<'_>, entries: &mut ProjectEntries);
}

/// Require every catalog route to accept the owning project's derived model.
macro_rules! manifest_plan {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        /// A statically checked routing plan for one project implementation.
        pub trait ManifestPlan<P: ProjectUseCase,I>: Send + Sync {
            $(
                #[doc = stringify!($module)]
                type $variant:ManifestRoute<ryo_relations::catalog::schema::$variant,P::Derived,I>;
            )*
        }
        impl<P:ProjectUseCase,I,D:ManifestPlan<P,I>> ManifestPlan<P,I> for core::marker::PhantomData<D>{
            $(type $variant=D::$variant;)*
        }
    }
}

ryo_relations::each_relation!(manifest_plan);
