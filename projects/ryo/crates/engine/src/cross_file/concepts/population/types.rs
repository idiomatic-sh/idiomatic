//! Owned project population types (`ProjectPopulation`, `ClosedPopulations`) and internal keys.
use crate::cross_file::concepts::project_collect::types::ProjectRowCollector;
use crate::cross_file::types::ClosedPopulations;
use crate::cross_file::types::{
    PartialPlace, ProjectAuthority, ProjectRoot, RequestDependencies, RequestUnread,
};
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::FileLanguage;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ProjectDependency;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::manifest::types::Refused;

use ryo_operators::prepare::types::RuleOrdinal;
use ryo_relations::catalog::types::{NameRef, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::Missing;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::{CellKind, Count};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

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

/// Snapshot of catalog relation names and column kinds captured from an injected [`ryo_relations::catalog::interface::Catalog`].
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
    /// Successfully collected population retained for this active run at this slot index.
    Active(Count),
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
    K: Send + Sync + 'static,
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

impl<K> Debug for CollectedPopulation<K>
where
    K: Send + Sync + 'static,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CollectedPopulation))
            .field(stringify!(tables), &self.tables.len())
            .field(stringify!(paths), &self.paths.len())
            .finish_non_exhaustive()
    }
}

/// One cached closed project population entry keyed by [`ClosedPopulationKey`].
pub(crate) struct CachedPopulation<K>
where
    K: Send + Sync + 'static,
{
    /// Cache key capturing root, authority, root check, scope, inventory, wanted relations, and input digest.
    pub key: ClosedPopulationKey,
    /// Successfully collected population (refusals are never cached).
    pub population: Arc<CollectedPopulation<K>>,
}

/// Whether a [`PopulationPart`] serves precollected slices or reads live notes during file visits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PartSource {
    /// Served from per-file packed slices collected upfront.
    Precollected,
    /// Read live from `ProjectEngine::file_rows` during file visits.
    InVisit,
}

impl<K> Debug for ClosedPopulations<K>
where
    K: Send + Sync + 'static,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ClosedPopulations))
            .field(stringify!(entries), &self.entries.len())
            .finish()
    }
}

impl<K> Default for ClosedPopulations<K>
where
    K: Send + Sync + 'static,
{
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

/// Shared request inputs and linked language connections retained for per-file `in_visit` reads.
#[derive(Clone, Debug)]
pub(crate) struct VisitContext<Link> {
    /// Repository root path.
    pub root: RootPath,
    /// Repository authority kind (`Given` or `Disk`).
    pub repository: Repository,
    /// Declared or undeclared search scope.
    pub search_scope: ProjectSearchScope,
    /// Host-supplied overlay inventory and completeness.
    pub given_inventory: GivenProjectInventory,
    /// Sorted repository inventory file paths.
    pub files: Vec<FilePath>,
    /// Distinct in-visit project relations requested during file visits.
    pub wanted: Vec<Relation>,
    /// Cloned linked language connections indexed by [`ryo_language::connection::concepts::language_port::types::LanguageNumber`].
    pub connections: Vec<Arc<Link>>,
}

/// Per-file in-visit project read parameters passed to [`super::service::ProjectPopulation::read_visit_tables`].
pub(crate) struct VisitReadRequest<'a, O> {
    /// Target file identifier in the active scan.
    pub file: FileId,
    /// Repository-relative path of the visited file.
    pub path: SourcePath<'a>,
    /// Live entry observer for candidate project files.
    pub observe: &'a O,
    /// Per-file notes produced by the claiming language.
    pub notes: &'a Bytes,
    /// Language claiming the visited file (or unclaimed).
    pub language: FileLanguage,
    /// Requested in-visit relations in order.
    pub visit_rels: &'a [Relation],
    /// Destination fill indices parallel to `visit_rels`.
    pub visit_indices: &'a [Count],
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
pub(crate) struct PopulationBuild<K>
where
    K: Send + Sync + 'static,
{
    /// Symbol dictionary collecting spellings from precollected tables.
    pub words: Dictionary,
    /// Per-relation population parts accumulated so far.
    pub parts: FxHashMap<Relation, PopulationPart<K>>,
    /// Distinct in-visit relations accumulated across eligible sets.
    pub visit_relations: Vec<Relation>,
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

/// One relation part inside [`super::service::ProjectPopulation`], either precollected per file or read in-visit.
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
    /// Language symbol table decoding staged symbol cells.
    pub symbols: &'a Symbols,
    /// File index in the project inventory.
    pub inventory_at: FileId,
    /// Target file identifier in the active scan.
    pub target_file: FileId,
    /// Requested in-visit relations in order.
    pub visit_rels: &'a [Relation],
    /// Destination fill indices parallel to `visit_rels`.
    pub visit_indices: &'a [Count],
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
pub struct ProjectSourceParts<L, F, Cat, Sym, I, D> {
    /// Language provider for project facts.
    pub language: Arc<L>,
    /// Worker table factory.
    pub stores: Arc<F>,
    /// Relation catalog for this request.
    pub catalog: Arc<Cat>,
    /// Language symbol decoder.
    pub symbols: Arc<Sym>,
    /// Measurement adapter for the run.
    pub instruments: I,
    /// Factory for worker dictionaries.
    pub dictionaries: D,
}

/// Dependencies for building per-file project tables.
#[derive(Debug)]
pub struct PopulationParts<L, F, Cat, Desc, Sym, I, P, D> {
    /// Shared handles for this run.
    pub sources: ProjectSourceParts<L, F, Cat, Sym, I, D>,
    /// Description metadata for project notes.
    pub description: Desc,
    /// Typed row projector.
    pub projector: P,
}
