//! Project request, manifest reader, and support types.
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    ByteSlice, EntryObservation, FilePath, GivenProjectInventory, ObservedEntries,
    ProjectDependency, ProjectSearchScope, Repository, RootPath, ToolMessage,
};
use crate::connection::concepts::declared::types::Manifest;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::marker::PhantomData;
use ryo_relations::catalog::types::{CatalogMembership, Relation};
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::AbsenceCause;

/// Owned text of a repository manifest file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ManifestText(String);

impl AsRef<str> for ManifestText {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<String> for ManifestText {
    #[inline]
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl From<ManifestText> for String {
    #[inline]
    fn from(text: ManifestText) -> Self {
        text.0
    }
}

/// One manifest file belonging to a repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestFile {
    /// Repository-relative path to the manifest file.
    pub path: FilePath,
    /// UTF-8 contents of the manifest file.
    pub text: ManifestText,
}

/// Whether a language supports per-file project resolution (`file_entries` / `file_rows`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PerFileSupport {
    /// The language answers project relations for one file alone during a file visit.
    Supported,
    /// The language only resolves project relations across the whole repository.
    Unsupported,
}

/// Borrowed inputs passed to a language's project reader for a repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectRequest<'a> {
    /// Repository root directory where language tools run.
    pub root: &'a RootPath,
    /// Whether repository files live on disk or in a host-supplied snapshot.
    pub repository: Repository,
    /// Declared search roots in resolution order.
    pub search_scope: &'a ProjectSearchScope,
    /// Host-supplied inventory for an in-memory repository request.
    pub given_inventory: &'a GivenProjectInventory,
    /// Candidate observations collected once by the engine.
    pub observed_entries: &'a ObservedEntries,
    /// Manifest files supplied to the project reader.
    pub manifests: &'a [ManifestFile],
    /// Files listed in the run in file-id order.
    pub files: &'a [FilePath],
    /// Per-file notes written by this language, in `files` order.
    pub notes: &'a [ByteSlice<'a>],
    /// Project relations requested by the run.
    pub wanted: &'a [Relation],
}

/// A manifest that a language's project tools could not parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    /// Repository-relative path to the refused manifest.
    pub path: FilePath,
    /// Diagnostic sentence reported by the language tool.
    pub reason: ToolMessage,
}

/// Result of resolving a project's manifests for one language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resolved<D = ()> {
    /// Manifests refused by the language's tools.
    pub refused: Vec<Refused>,
    /// Manifests referenced by rows that were not listed in `ProjectRequest::files`.
    pub unlisted: Vec<FilePath>,
    /// Additional files consulted during project resolution and their digests.
    pub consulted: Vec<ProjectDependency>,
    /// Observation receipt echoing the engine's observed entry batch.
    pub observed_entries: Vec<EntryObservation>,
    /// Language-specific derived data handed to manifest readers for this run.
    pub derived: D,
}

/// Borrowed inputs handed to a manifest relation reader.
pub struct ManifestInput<'a, D = ()> {
    /// Project request for the current run.
    pub request: &'a ProjectRequest<'a>,
    /// Derived state computed by `ProjectUseCase::resolve`.
    pub derived: &'a D,
}

impl<D> Clone for ManifestInput<'_, D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D> Copy for ManifestInput<'_, D> {}

impl<D> Debug for ManifestInput<'_, D> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ManifestInput))
            .field(stringify!(request), &self.request)
            .finish_non_exhaustive()
    }
}

/// A single emission restricted to the selected relation.
#[derive(Debug)]
pub enum ManifestEmission<'a, R: RelationsItem>
where
    CatalogMembership: From<[R; 0]>,
{
    /// One complete row.
    Write(R::Row),
    /// A project-wide partial result.
    Partial(ReportText<'a>, Missing),
    /// A partial result restricted to one file.
    PartialAt(FileId, ReportText<'a>, Missing),
}

/// A borrowed view exposing only the declared relation, even on a multi-relation destination.
#[derive(Debug)]
pub struct ManifestSink<'a, R, Out> {
    /// Destination borrowed for one invocation.
    pub(super) out: &'a mut Out,
    /// Restricts the available writer to one relation.
    pub(super) relation: PhantomData<fn() -> R>,
}

/// A registered reader specialized to the caller’s concrete row sink.
pub struct ManifestReader<R, D, I, Out = ProjectFileRows>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    Out: Rows<R::Row>,
{
    /// Emits rows of relation `R` and interns names into `Symbols`.
    pub read: fn(&I, &ManifestInput<'_, D>, &mut Symbols, ManifestSink<'_, R, Out>),
    /// Phantom marker tying this reader to catalog relation `R`.
    pub relation: PhantomData<fn() -> R>,
}

impl<R, D, I, Out> Clone for ManifestReader<R, D, I, Out>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    Out: Rows<R::Row>,
{
    fn clone(&self) -> Self {
        *self
    }
}

impl<R, D, I, Out> Copy for ManifestReader<R, D, I, Out>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    Out: Rows<R::Row>,
{
}

impl<R, D, I, Out> Debug for ManifestReader<R, D, I, Out>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    Out: Rows<R::Row>,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ManifestReader))
            .finish_non_exhaustive()
    }
}

/// Internal representation of whether a language supports a manifest reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SupportAnswer<T> {
    /// Supported through the wrapped reader.
    Reads(T),
    /// Not supported by this language, with the static cause.
    NotInThisLanguage(AbsenceCause),
}

/// Opaque support verdict returned by manifest relation methods on `ProjectUseCase`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Support<T>(pub(super) SupportAnswer<T>);

/// Collection-member item implemented by `reads!` for a manifest relation.
pub trait ManifestItem<Worker, Out = ProjectFileRows>: Manifest
where
    CatalogMembership: From<[Self::Relation; 0]>,
    Out: Rows<<Self::Relation as RelationsItem>::Row>,
{
    /// Reader specialized for the selected worker and concrete sink.
    const READER: ManifestReader<Self::Relation, Self::Derived, Worker, Out>;
}
