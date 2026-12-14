//! Repository-level `ProjectUseCase` contract implemented by language crates.

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, EntryObservation, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries,
    SourcePath,
};
use crate::connection::concepts::manifest::types::{
    ManifestReader, PerFileSupport, ProjectRequest, Resolved, Support,
};
use crate::connection::errors::ProjectError;
use ryo_relations::{FileId, Relation, RowWriter};

/// One use of the caller’s recorder to bind a project dependency.
/// The caller can choose either production port independently of the other.
pub trait ProjectInputsServicePort {
    /// Classify a path against a provider’s manifest names.
    fn files(self) -> impl crate::FilesServicePort + Send + Sync + 'static;

    /// Interpret the host’s observations for a project.
    fn context(self) -> impl crate::ProjectContextServicePort + Send + Sync + 'static;
}

/// Generates one required manifest relation method per manifest catalog relation.
macro_rules! manifest_methods {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        $(
            #[doc = stringify!($module)]
            fn $module<Worker>(&self) -> Support<ManifestReader<::ryo_relations::$module::$variant, Self::Derived, Worker>> where Worker: instrumentation::Instruments;
        )*
    };
}

/// Optional per-file project reader implemented only by languages that can resolve
/// project relations for one file alone during a file visit.
pub trait PerFileProject: Send + Sync {
    /// Static per-file resolution support declared by this reader.
    const SUPPORT: PerFileSupport;

    /// Static project relations resolved per-file by this reader (`&[]` when unsupported).
    const RELATIONS: &'static [Relation];

    /// Appends candidate entry paths needed for one file's project relations.
    fn file_entries(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        out: &mut ProjectEntries,
    );

    /// Writes one project file's rows into `rows`.
    ///
    /// # Errors
    ///
    /// Returns `ProjectError::{Context, Manifest}` on failure.
    fn file_rows(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        observed: &ObservedEntries,
        symbols: &mut Symbols,
        rows: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError>;
}

/// Uninhabited [`PerFileProject`] marker for languages that only resolve project relations
/// across the whole repository.
///
/// Setting `type PerFile = NoPerFileProject` makes returning [`PerFileHandle::Supported`] from
/// [`ProjectUseCase::per_file`] statically impossible at compile time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPerFileProject {}

/// Static per-file project resolution capability returned by [`ProjectUseCase::per_file`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerFileHandle<'a, P: ?Sized> {
    /// Language resolves single-file project rows through the borrowed `PerFileProject` handler.
    Supported(&'a P),
    /// Language does not resolve single-file project rows.
    Unsupported,
}

/// Append extra observation paths for a repository request.
pub type EntryWriter<P> = fn(&P, &ProjectRequest<'_>, &mut ProjectEntries);

/// Whether the provider needs paths observed before project resolution.
#[derive(Debug)]
pub enum ProjectEntrySource<'p, P: ?Sized> {
    /// No paths to append. Other providers' entries stay untouched.
    Absent,
    /// A borrowed provider and its typed entry writer.
    Provider(&'p P, EntryWriter<P>),
}

/// Repository manifest and cross-file project contract implemented by a language crate.
pub trait ProjectUseCase: Send + Sync {
    /// Derived manifest state produced by `resolve` and passed to manifest readers for this run.
    type Derived: Send + Sync + 'static;

    /// Per-file project reader, or [`NoPerFileProject`] when this language only resolves
    /// project relations across all files together.
    type PerFile: PerFileProject;

    /// Returns this language's per-file project reader when supported, or
    /// [`PerFileHandle::Unsupported`] otherwise.
    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile>;

    /// Borrow the selected observation receipt, including when no requested relation needs resolution.
    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation];

    /// Manifest basenames recognized by this language.
    fn manifests(&self) -> &'static [ManifestName];

    /// Classifies an explicitly requested primary file without performing IO.
    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole;

    /// Declares how to obtain extra paths needed for repository-wide resolution.
    fn entry_source(&self) -> ProjectEntrySource<'_, Self>;

    /// Resolves repository manifests once per project request.
    ///
    /// # Errors
    ///
    /// Returns `ProjectError::Manifest` or `ProjectError::Context` if tools cannot run.
    fn resolve(
        &self,
        request: &ProjectRequest<'_>,
    ) -> Result<Resolved<Self::Derived>, ProjectError>;

    ryo_relations::each_relation!(manifest_methods);
}
