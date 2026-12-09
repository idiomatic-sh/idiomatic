//! Owned project population types (`ProjectPopulation`, `ClosedPopulations`) and internal keys.

use crate::cross_file::types::{PartialPlace, ProjectAuthority, ProjectReach};
use crate::scan::errors::{FileRefusal, PartialCause};
use core::fmt;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::{
    EntryObservation, FilePath, GivenProjectInventory, LanguageConnection, ProjectDependency,
    ProjectRequest, ProjectSearchScope, Refused, RootPath,
};
use ryo_operators::RuleOrdinal;
use ryo_relations::{Missing, Relation};
use ryo_symbols::FrozenDictionary;
use ryo_table::{CellKind, StoredRead};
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

/// Full cache key matching a retained closed population across lint calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClosedPopulationKey {
    /// Repository root path.
    pub root: RootPath,
    /// Owned authority (`Given` or native base path).
    pub authority: OwnedAuthority,
    /// Declared or undeclared search scope and ordered roots.
    pub scope: ProjectSearchScope,
    /// Host overlay inventory and completeness.
    pub given_inventory: GivenProjectInventory,
    /// Ordered repository inventory paths.
    pub inventory: Vec<FilePath>,
    /// Sorted deduplicated union of wanted project relations.
    pub wanted: Vec<Relation>,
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
    /// Cache key capturing root, authority, scope, inventory, and wanted relations.
    pub key: ClosedPopulationKey,
    /// Collected population or cached refusal.
    pub result: Result<CollectedPopulation<K>, FileRefusal>,
}

/// Whether a [`PopulationPart`] serves precollected slices or reads live notes during file visits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PartSource {
    /// Served from per-file packed slices collected upfront.
    Precollected,
    /// Read live from `ProjectEngine::file_rows` during file visits.
    InVisit,
}

/// Retained closed project populations kept by the caller across calls and matched by full
/// authority, scope, inventory, and wanted relation set.
pub struct ClosedPopulations<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    /// Retained collection entries matched by [`ClosedPopulationKey`].
    entries: Vec<CachedPopulation<K>>,
}

impl<K> fmt::Debug for ClosedPopulations<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ClosedPopulations))
            .field(stringify!(entries), &self.entries.len())
            .finish()
    }
}

impl<K> Default for ClosedPopulations<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<K> ClosedPopulations<K>
where
    K: StoredRead + Send + Sync + 'static,
{
    /// Starts an empty retained collection set.
    #[must_use = "Pass ClosedPopulations to CrossFile::cross_file to retain validated closed reads across calls."]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Looks up a previously collected population matching `key`.
    pub(crate) fn find(
        &self,
        key: &ClosedPopulationKey,
    ) -> Option<&Result<CollectedPopulation<K>, FileRefusal>> {
        self.entries
            .iter()
            .find(|entry| &entry.key == key)
            .map(|entry| &entry.result)
    }

    /// Stores or replaces a collected population under `key`.
    pub(crate) fn insert(
        &mut self,
        key: ClosedPopulationKey,
        value: Result<CollectedPopulation<K>, FileRefusal>,
    ) {
        if let Some(existing) = self.entries.iter_mut().find(|entry| entry.key == key) {
            existing.result = value;
        } else {
            self.entries.push(CachedPopulation { key, result: value });
        }
    }

    /// Returns the number of retained closed collections.
    #[cfg(test)]
    pub(crate) fn len(&self) -> ryo_table::Count {
        ryo_table::Count::from(self.entries.len())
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

impl<K, I> ProjectPopulation<K, I>
where
    K: StoredRead + Send + Sync + 'static,
    I: Instruments,
{
    /// Constructs a [`ProjectPopulation`] from its internal state.
    pub(crate) const fn new(inner: PopulationState<K, I>) -> Self {
        Self { inner }
    }

    /// Borrows the internal population state.
    pub(crate) const fn state(&self) -> &PopulationState<K, I> {
        &self.inner
    }

    /// Answers whether `rule` may read the project per file (`PerFile`) or only in the cross-file
    /// run (`WholeProject`).
    #[must_use = "Use ProjectReach to route rules between per-file scan and cross_file."]
    pub fn per_file(&self, rule: RuleOrdinal) -> ProjectReach {
        self.inner
            .reach
            .get(&rule)
            .copied()
            .unwrap_or(ProjectReach::WholeProject)
    }
}
