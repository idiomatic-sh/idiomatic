//! Owned project population types (`ProjectPopulation`, `ClosedPopulations`) and internal keys.
use crate::cross_file::concepts::project_collect::types::ProjectRowCollector;
use crate::cross_file::types::{
    CollectedPopulation, ProjectPopulationSlot, ProjectReach, RequestDependencies, RequestUnread,
};
use crate::scan::types::FileLanguage;

use rustc_hash::FxHashMap;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;

use ryo_operators::prepare::types::RuleOrdinal;
use ryo_relations::catalog::types::{NameRef, Relation};
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::{CellKind, Count};
use std::sync::Arc;

/// Snapshot of catalog relation names and column kinds captured from an injected [`ryo_relations::catalog::interface::CatalogServicePort`].
#[derive(Clone, Debug, Default)]
pub struct PopulationCatalog {
    /// Column kinds per catalog relation.
    pub kinds: FxHashMap<Relation, &'static [CellKind]>,
    /// Relation names per catalog relation.
    pub names: FxHashMap<Relation, NameRef<'static>>,
}

/// Whether a [`PopulationPart`] serves precollected slices or reads live notes during file visits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PartSource {
    /// Served from per-file packed slices collected upfront.
    Precollected,
    /// Read live from `ProjectEngine::file_rows` during file visits.
    InVisit,
}

/// Shared request inputs and linked language connections retained for per-file `in_visit` reads.
#[derive(Clone, Debug)]
pub struct VisitContext<Link> {
    /// Repository root path.
    pub(crate) root: RootPath,
    /// Repository authority kind (`Given` or `Disk`).
    pub(crate) repository: Repository,
    /// Declared or undeclared search scope.
    pub(crate) search_scope: ProjectSearchScope,
    /// Host-supplied overlay inventory and completeness.
    pub(crate) given_inventory: GivenProjectInventory,
    /// Sorted repository inventory file paths.
    pub(crate) files: Vec<FilePath>,
    /// Distinct in-visit project relations requested during file visits.
    pub(crate) wanted: Vec<Relation>,
    /// Cloned linked language connections indexed by [`ryo_language::connection::concepts::language_port::types::LanguageNumber`].
    pub(crate) connections: Vec<Arc<Link>>,
}

/// Per-file in-visit project read parameters passed to the live project reader.
#[derive(Debug)]
pub struct VisitReadRequest<'a> {
    /// Target file identifier in the active scan.
    pub(crate) file: FileId,
    /// Repository-relative path of the visited file.
    pub(crate) path: SourcePath<'a>,
    /// Per-file notes produced by the claiming language.
    pub(crate) notes: &'a Bytes,
    /// Language claiming the visited file (or unclaimed).
    pub(crate) language: FileLanguage,
    /// Requested in-visit relations in order.
    pub(crate) visit_rels: &'a [Relation],
    /// Destination fill indices parallel to `visit_rels`.
    pub(crate) visit_indices: &'a [Count],
}

/// Raw precollected provider response bundled with resolved file paths and language symbols.
pub(crate) struct PrecollectedProviderOutput {
    /// Repository inventory followed by unlisted file paths indexed by `FileId`.
    pub all_paths: Vec<FilePath>,
    /// Language symbol table decoding `Symbol` cells in `collector`.
    pub symbols: Symbols,
    /// Staged rows and partials emitted by the language project provider.
    pub collector: ProjectRowCollector,
}

/// Mutable build accumulator threaded across relation sets during population construction.
pub struct PopulationBuild<K>
where
    K: Send + Sync + 'static,
{
    /// Symbol dictionary collecting spellings from precollected tables.
    pub(crate) words: Dictionary,
    /// Per-relation population parts accumulated so far.
    pub(crate) parts: FxHashMap<Relation, PopulationPart<K>>,
    /// Distinct in-visit relations accumulated across eligible sets.
    pub(crate) visit_relations: Vec<Relation>,
}

/// Staged project-population build passed to [`super::interface::PopulationServicePort::finish_population`].
pub enum PopulationStaging<K>
where
    K: Send + Sync + 'static,
{
    /// Built per-file slices and visit relations ready to freeze.
    Built(PopulationBuild<K>),
    /// Root check refused before building any relation sets.
    Refused,
}

/// Ordered, deduplicated project-scope catalog relations read by one selected rule.
#[derive(Debug)]
pub struct RuleProjectRelations {
    /// Selected rule ordinal.
    pub rule: RuleOrdinal,
    /// Project-scope catalog relations read by `rule`.
    pub relations: Vec<Relation>,
}

/// Ordered per-rule project-scope relation lists for the selected rules.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct SelectedProjectRelations(pub Vec<RuleProjectRelations>);

impl core::ops::Deref for SelectedProjectRelations {
    type Target = Vec<RuleProjectRelations>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for SelectedProjectRelations {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[RuleProjectRelations]> for SelectedProjectRelations {
    fn as_ref(&self) -> &[RuleProjectRelations] {
        &self.0
    }
}

impl IntoIterator for SelectedProjectRelations {
    type Item = RuleProjectRelations;
    type IntoIter = std::vec::IntoIter<RuleProjectRelations>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a SelectedProjectRelations {
    type Item = &'a RuleProjectRelations;
    type IntoIter = core::slice::Iter<'a, RuleProjectRelations>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Per-rule project reach verdicts keyed by [`RuleOrdinal`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleReachMap(pub FxHashMap<RuleOrdinal, ProjectReach>);

impl core::ops::Deref for RuleReachMap {
    type Target = FxHashMap<RuleOrdinal, ProjectReach>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for RuleReachMap {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<FxHashMap<RuleOrdinal, ProjectReach>> for RuleReachMap {
    fn from(value: FxHashMap<RuleOrdinal, ProjectReach>) -> Self {
        Self(value)
    }
}

impl FromIterator<(RuleOrdinal, ProjectReach)> for RuleReachMap {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (RuleOrdinal, ProjectReach)>,
    {
        Self(iter.into_iter().collect())
    }
}

/// Ordered per-file relation slices produced by `ProjectTablesWriterServicePort::slice`.
#[repr(transparent)]
#[derive(Debug)]
pub struct RelationFileSlices<K>(pub Vec<RelationFileSlice<K>>);

impl<K> Default for RelationFileSlices<K> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<K> core::ops::Deref for RelationFileSlices<K> {
    type Target = Vec<RelationFileSlice<K>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<K> core::ops::DerefMut for RelationFileSlices<K> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<K> IntoIterator for RelationFileSlices<K> {
    type Item = RelationFileSlice<K>;
    type IntoIter = std::vec::IntoIter<RelationFileSlice<K>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// Cached reach decision for one ordered project-relation set during population building.
#[derive(Debug)]
pub(crate) struct CachedSetReach {
    /// Ordered project-scope relations evaluated together.
    pub relations: Vec<Relation>,
    /// Computed project reach verdict for `relations`.
    pub reach: ProjectReach,
}

/// Project-scope relations partitioned into in-visit note readers and precollected kept sets.
pub(crate) struct PartitionedRelations {
    /// Relations requiring per-file parser notes during visits.
    pub in_visit: Vec<Relation>,
    /// Relations eligible for precollection and per-file slicing.
    pub kept: Vec<Relation>,
}

/// One in-visit relation and its schema column kinds queued into [`PopulationBuild`].
pub(crate) struct InVisitPart {
    /// Target in-visit catalog relation.
    pub relation: Relation,
    /// Schema column kinds of `relation`.
    pub kinds: &'static [CellKind],
}

/// One precollected per-file relation slice and its schema column kinds queued into [`PopulationBuild`].
pub(crate) struct PrecollectedPart<K> {
    /// Pre-sliced packed blocks keyed by file path.
    pub slice: RelationFileSlice<K>,
    /// Schema column kinds of `slice.relation`.
    pub kinds: &'static [CellKind],
}

/// Per-file packed relation blocks for one catalog relation.
#[derive(Debug)]
pub struct RelationFileSlice<K> {
    /// Catalog relation served by these per-file slices.
    pub(crate) relation: Relation,
    /// Packed blocks keyed by repository-relative file path.
    pub(crate) slices: FxHashMap<FilePath, K>,
}

/// One relation part inside `ProjectPopulation`, either precollected per file or read in-visit.
#[derive(Debug)]
pub(crate) struct PopulationPart<K>
where
    K: Send + Sync + 'static,
{
    /// Column cell kinds in declared catalog order.
    pub kinds: &'static [CellKind],
    /// Whether this relation is precollected or reads live file notes during `file_tables`.
    pub source: PartSource,
    /// Precollected packed blocks keyed by repository-relative file path (empty when `InVisit`).
    pub slices: FxHashMap<FilePath, K>,
}

/// Target file and slot mapping for draining in-visit project rows into `TableFill` sinks.
pub(crate) struct VisitDrainTarget<'a> {
    /// Snapshot of catalog relation names and column kinds.
    pub catalog: &'a PopulationCatalog,
    /// File index in the project inventory.
    pub inventory_at: FileId,
    /// Requested in-visit relations in order.
    pub visit_rels: &'a [Relation],
}

/// Collected closed project population slots, active handles, dependencies, and unread files.
pub(crate) struct CollectedRequests<K>
where
    K: Send + Sync + 'static,
{
    /// Run-local handles keeping every population collected in this call alive across evictions.
    pub active_populations: Vec<Arc<CollectedPopulation<K>>>,
    /// Closed population resolution per request index.
    pub pop_slots: Vec<ProjectPopulationSlot>,
    /// Per-request consulted and observed dependency metadata.
    pub dependencies: Vec<RequestDependencies>,
    /// Per-request unread files encountered during closed population collection.
    pub unread: Vec<RequestUnread>,
}

/// Collaborators shared between project population and cross-file collection.
#[derive(Debug)]
pub struct ProjectSourceParts<L, F, Cat, Sym, D> {
    /// Language provider for project facts.
    pub language: Arc<L>,
    /// Worker table factory.
    pub stores: Arc<F>,
    /// Relation catalog for this request.
    pub catalog: Arc<Cat>,
    /// Language symbol decoder.
    pub symbols: Arc<Sym>,
    /// Factory for worker dictionaries.
    pub dictionaries: D,
}

/// Dependencies for building per-file project tables.
#[derive(Debug)]
pub struct PopulationParts<L, F, Cat, Desc, Sym, P, D> {
    /// Shared handles for this run.
    pub sources: ProjectSourceParts<L, F, Cat, Sym, D>,
    /// Description metadata for project notes.
    pub description: Desc,
    /// Typed row projector.
    pub projector: P,
}

/// Owned per-file project population returned by `CrossFileServicePort::project_population` and lent to
/// per-file scanning through `ProjectTablesServicePort`.
#[derive(Debug)]
pub struct ProjectPopulation<F, I, P, Link, K>
where
    K: Send + Sync + 'static,
{
    /// Read shared blocks without allocating a new worker.
    pub(crate) stores: Arc<F>,
    /// Per-rule reachability decision (`PerFile` vs `WholeProject`).
    pub(crate) reach: FxHashMap<RuleOrdinal, ProjectReach>,
    /// Relation parts across all per-file-eligible selected layouts.
    pub(crate) parts: FxHashMap<Relation, PopulationPart<K>>,
    /// Frozen symbol dictionary decoding `Symbol` cells stored in precollected packed blocks.
    pub(crate) words: FrozenDictionary,
    /// Present when at least one eligible part reads live notes during file visits.
    pub(crate) visit: Option<VisitContext<Link>>,
    /// Snapshot of relation names and column kinds captured from the injected catalog.
    pub(crate) catalog: PopulationCatalog,
    /// Encoder bound once for all live typed batches on this population.
    pub(crate) projector: P,
    /// Measuring adapter retained for `ProjectTablesServicePort::file_tables`.
    pub(crate) instruments: I,
}
