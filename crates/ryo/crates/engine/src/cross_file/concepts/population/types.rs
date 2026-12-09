//! Owned project population types (`ProjectPopulation`, `ClosedPopulations`) and internal keys.

use crate::cross_file::types::{PartialPlace, ProjectAuthority, ProjectReach, ProjectRoot};
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::FileLanguage;
use core::fmt;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::{
    Bytes, EntryObservation, FilePath, GivenProjectInventory, LanguageConnection,
    ProjectDependency, ProjectRequest, ProjectSearchScope, Refused, RootPath, SourcePath,
};
use ryo_operators::RuleOrdinal;
use ryo_relations::{FileId, Missing, NameRef, Relation};
use ryo_symbols::FrozenDictionary;
use ryo_table::{CellKind, Count, StoredRead};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Owned repository authority key used to match retained closed populations across calls.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum OwnedAuthority {
    /// Host-supplied in-memory project.
    Given,
    /// Native disk base path.
    Disk(PathBuf),
}

impl From<ProjectAuthority<'_>> for OwnedAuthority {
    fn from(authority: ProjectAuthority<'_>) -> Self {
        match authority {
            ProjectAuthority::Given => Self::Given,
            ProjectAuthority::Disk(path) => Self::Disk(path.to_path_buf()),
        }
    }
}

/// Deterministic 128-bit digest of inventory read states, per-file notes, and manifests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct InventoryInputsDigest(pub [u64; 2]);

/// Snapshot of catalog relation names and column kinds captured from an injected [`ryo_relations::Catalog`].
#[derive(Clone, Debug, Default)]
pub(crate) struct PopulationCatalog {
    /// Column kinds per catalog relation.
    pub kinds: FxHashMap<Relation, &'static [CellKind]>,
    /// Relation names per catalog relation.
    pub names: FxHashMap<Relation, NameRef<'static>>,
}

/// Full cache key matching a retained closed population across lint calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClosedPopulationKey {
    /// Repository root path.
    pub root: RootPath,
    /// Owned authority (`Given` or native base path).
    pub authority: OwnedAuthority,
    /// Caller's pre-checked root usability verdict.
    pub root_check: ProjectRoot,
    /// Declared or undeclared search scope and ordered roots.
    pub scope: ProjectSearchScope,
    /// Host overlay inventory and completeness.
    pub given_inventory: GivenProjectInventory,
    /// Ordered repository inventory paths.
    pub inventory: Vec<FilePath>,
    /// Sorted deduplicated union of wanted project relations.
    pub wanted: Vec<Relation>,
    /// Digest of inventory read states, per-file notes, and manifests.
    pub inputs_digest: InventoryInputsDigest,
}

/// Per-request closed project population resolution carried within a single `cross_file` call.
#[derive(Clone, Debug)]
pub(crate) enum ProjectPopulationSlot {
    /// Request or rule reads no project relations.
    None,
    /// Successfully collected population retained in [`ClosedPopulations`] under this key.
    Cached(ClosedPopulationKey),
    /// Closed collection refused during this call (never stored in [`ClosedPopulations`]).
    Refused(FileRefusal),
}

/// One partial read recorded during closed project collection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CollectedPartial {
    /// Relation reported partial.
    pub relation: Relation,
    /// Repository or file path scope of the partial read.
    pub at: PartialPlace,
    /// Explanatory diagnostic cause.
    pub cause: PartialCause,
    /// Scope of rows that may be missing.
    pub lacking: Missing,
}

/// Packed closed project tables, word snapshot, path numbering, partials, refusals, and proof.
pub(crate) struct CollectedPopulation<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    /// Packed project tables keyed by catalog [`Relation`].
    pub tables: BTreeMap<Relation, K>,
    /// Frozen symbol dictionary decoding `Symbol` cells in `tables`.
    pub words: FrozenDictionary,
    /// Repository and unlisted file paths indexed by `File` cells in `tables`.
    pub paths: Vec<FilePath>,
    /// Partial reads recorded during collection.
    pub partials: Vec<CollectedPartial>,
    /// Refused manifests and unreadable inventory files.
    pub refused: Vec<Refused>,
    /// Consulted project dependencies including unlisted paths.
    pub consulted: Vec<ProjectDependency>,
    /// Observed entry states recorded during collection.
    pub observed: Vec<EntryObservation>,
}

/// One cached closed project population entry keyed by [`ClosedPopulationKey`].
pub(crate) struct CachedPopulation<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    /// Cache key capturing root, authority, root check, scope, inventory, wanted relations, and input digest.
    pub key: ClosedPopulationKey,
    /// Successfully collected population (refusals are never cached).
    pub population: CollectedPopulation<K>,
}

/// Whether a [`PopulationPart`] serves precollected slices or reads live notes during file visits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PartSource {
    /// Served from per-file packed slices collected upfront.
    Precollected,
    /// Read live from `ProjectEngine::file_rows` during file visits.
    InVisit,
}

/// Internal backing storage for [`ClosedPopulations`].
pub(crate) struct ClosedPopulationsState<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    /// Retained collection entries matched by [`ClosedPopulationKey`].
    pub entries: Vec<CachedPopulation<K>>,
}

/// Retained closed project populations kept by the caller across calls and matched by full
/// authority, scope, inventory, and wanted relation set.
pub struct ClosedPopulations<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    /// Internal retained collection state.
    inner: ClosedPopulationsState<K>,
}

impl<K> fmt::Debug for ClosedPopulations<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ClosedPopulations))
            .field(stringify!(entries), &self.inner.entries.len())
            .finish()
    }
}

impl<K> Default for ClosedPopulations<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    fn default() -> Self {
        Self {
            inner: ClosedPopulationsState {
                entries: Vec::new(),
            },
        }
    }
}

impl<K> From<ClosedPopulationsState<K>> for ClosedPopulations<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    fn from(inner: ClosedPopulationsState<K>) -> Self {
        Self { inner }
    }
}

impl<K> AsRef<ClosedPopulationsState<K>> for ClosedPopulations<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    fn as_ref(&self) -> &ClosedPopulationsState<K> {
        &self.inner
    }
}

impl<K> AsMut<ClosedPopulationsState<K>> for ClosedPopulations<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    fn as_mut(&mut self) -> &mut ClosedPopulationsState<K> {
        &mut self.inner
    }
}

/// Shared request and linked language connections retained for per-file `in_visit` reads.
#[derive(Clone, Debug)]
pub(crate) struct VisitContext {
    /// Base project request shared across every file visit (full inventory, no notes/manifests).
    pub request: ProjectRequest,
    /// Cloned linked language connections indexed by [`ryo_language::LanguageNumber`].
    pub connections: Vec<LanguageConnection>,
}

/// Per-file in-visit project read parameters passed to [`super::service::read_visit_tables`].
pub(crate) struct VisitReadRequest<'a, P: ?Sized> {
    /// Target file identifier in the active scan.
    pub file: FileId,
    /// Repository-relative path of the visited file.
    pub path: SourcePath<'a>,
    /// Live entry observer for candidate project files.
    pub observe: &'a P,
    /// Per-file notes produced by the claiming language.
    pub notes: &'a Bytes,
    /// Language claiming the visited file (or unclaimed).
    pub language: FileLanguage,
    /// Requested in-visit relations in order.
    pub visit_rels: &'a [Relation],
    /// Destination fill indices parallel to `visit_rels`.
    pub visit_indices: &'a [Count],
}

/// Ordered, deduplicated project-scope catalog relations read by one selected rule.
pub(crate) struct RuleProjectRelations {
    /// Selected rule ordinal.
    pub rule: RuleOrdinal,
    /// Project-scope catalog relations read by `rule`.
    pub relations: Vec<Relation>,
}

/// Per-file packed relation blocks for one catalog relation.
pub(crate) struct RelationFileSlice<K> {
    /// Catalog relation served by these per-file slices.
    pub relation: Relation,
    /// Packed blocks keyed by repository-relative file path.
    pub slices: FxHashMap<FilePath, K>,
}

/// One relation part inside [`ProjectPopulation`], either precollected per file or read in-visit.
pub(crate) struct PopulationPart<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    /// Column cell kinds in declared catalog order.
    pub kinds: &'static [CellKind],
    /// Whether this relation is precollected or reads live file notes during `file_tables`.
    pub source: PartSource,
    /// Precollected packed blocks keyed by repository-relative file path (empty when `InVisit`).
    pub slices: FxHashMap<FilePath, K>,
}

/// Internal state of [`ProjectPopulation`].
pub(crate) struct PopulationState<K, I>
where
    K: StoredRead + Send + Sync + 'static,
    I: Instruments,
{
    /// Per-rule reachability decision (`PerFile` vs `WholeProject`).
    pub reach: FxHashMap<RuleOrdinal, ProjectReach>,
    /// Relation parts across all per-file-eligible selected layouts.
    pub parts: FxHashMap<Relation, PopulationPart<K>>,
    /// Frozen symbol dictionary decoding `Symbol` cells stored in precollected packed blocks.
    pub words: FrozenDictionary,
    /// Present when at least one eligible part reads live notes during file visits.
    pub visit: Option<VisitContext>,
    /// Snapshot of relation names and column kinds captured from the injected catalog.
    pub catalog: PopulationCatalog,
    /// Measuring adapter retained for `ProjectTables::file_tables`.
    pub instruments: I,
}

/// Owned per-file project population returned by `CrossFile::project_population` and lent to
/// per-file scanning through `ProjectTables`.
pub struct ProjectPopulation<K, I>
where
    K: StoredRead + Send + Sync + 'static,
    I: Instruments,
{
    /// Internal population state.
    inner: PopulationState<K, I>,
}

impl<K, I> fmt::Debug for ProjectPopulation<K, I>
where
    K: StoredRead + Send + Sync + 'static,
    I: Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ProjectPopulation))
            .field(stringify!(reach), &self.inner.reach.len())
            .field(stringify!(parts), &self.inner.parts.len())
            .field(stringify!(has_visit), &self.inner.visit.is_some())
            .finish_non_exhaustive()
    }
}

impl<K, I> From<PopulationState<K, I>> for ProjectPopulation<K, I>
where
    K: StoredRead + Send + Sync + 'static,
    I: Instruments,
{
    fn from(inner: PopulationState<K, I>) -> Self {
        Self { inner }
    }
}

impl<K, I> AsRef<PopulationState<K, I>> for ProjectPopulation<K, I>
where
    K: StoredRead + Send + Sync + 'static,
    I: Instruments,
{
    fn as_ref(&self) -> &PopulationState<K, I> {
        &self.inner
    }
}
