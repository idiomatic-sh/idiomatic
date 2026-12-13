//! Repository-level `ProjectUseCase` contract implemented by language crates.

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::manifest::types::{
    ManifestReader, PerFileSupport, ProjectRequest, Resolved, Support,
};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::errors::ProjectError;
use ryo_relations::{FileId, Relation, RowWriter};

/// Generates one required manifest relation method per manifest catalog relation.
macro_rules! manifest_methods {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        $(
            #[doc = stringify!($module)]
            fn $module<Worker>(&self) -> Support<ManifestReader<::ryo_relations::$module::$variant, Self::Derived, Self::Worker<Worker>>> where Worker: instrumentation::Instruments;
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

/// One file resolved through the typed project row buffer.
type FileRowsWriter<P> = fn(
    &P,
    &ProjectRequest<'_>,
    FileId,
    &Bytes,
    &ObservedEntries,
    &mut Symbols,
    &mut ProjectFileRows,
) -> Result<Resolved, ProjectError>;

/// Typed callbacks available only on a supported per-file reader.
#[derive(Debug)]
pub struct FileWriters<P> {
    /// Collect the observation paths for this file.
    pub(super) entries: fn(&P, &ProjectRequest<'_>, FileId, &Bytes, &mut ProjectEntries),
    /// Resolve this file using its observed paths.
    pub(super) rows: FileRowsWriter<P>,
}

/// Static capability of a project's optional per-file reader. Only an inhabited
/// reader has to implement the file operations themselves.
pub trait PerFileCapability: Send + Sync + Sized {
    /// Whether the provider can process individual files.
    const SUPPORT: PerFileSupport;
    /// Relations available on individual files.
    const RELATIONS: &'static [Relation];
    /// Bind the file writers for a supported handle.
    fn writers(&self) -> FileWriters<Self>;
}

/// Uninhabited marker for languages that only resolve project relations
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

/// A project and its observation requests share the same provider instance.
pub trait ProjectEntryCollector: Send + Sync {
    /// Provider that answers requests after observations are collected.
    type Project: ProjectUseCase;

    /// Borrow the same project for coverage, resolution and row dispatch.
    fn provider(&self) -> &Self::Project;

    /// Preserve previously collected paths and append any requested paths.
    fn collect(&self, request: &ProjectRequest<'_>, entries: &mut ProjectEntries);
}

/// Repository manifest and cross-file project contract implemented by a language crate.
pub trait ProjectUseCase: Send + Sync {
    /// Worker bound to manifest items at registration. A project without
    /// specialized row policies uses its linked instruments directly.
    /// A provider with specialized policies constructs `Worker<Kit>` alongside
    /// the project, using the same kit for any measured operations, then
    /// supplies that value to `link!` through the `readers` argument.
    type Worker<Kit: instrumentation::Instruments>: Send + Sync;

    /// Derived manifest state produced by `resolve` and passed to manifest readers for this run.
    type Derived: Send + Sync + 'static;

    /// Per-file project reader, or [`NoPerFileProject`] when this language only resolves
    /// project relations across all files together.
    type PerFile: PerFileCapability;

    /// Returns this language's per-file project reader when supported, or
    /// [`PerFileHandle::Unsupported`] otherwise.
    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile>;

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
