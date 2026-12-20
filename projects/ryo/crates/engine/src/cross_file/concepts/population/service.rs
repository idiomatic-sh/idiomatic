//! Build project relations once for each unique layout and serve subsequent file visits.
use super::interface::{
    PopulationLayoutServicePort, PopulationReadServicePort, PopulationServicePort,
};
use super::types::RuleReachMap;
use super::types::SelectedProjectRelations;
use super::types::{
    CachedSetReach, InVisitPart, PartSource, PartitionedRelations, PopulationBuild,
    PopulationCatalog, PopulationParts, PopulationStaging, PrecollectedPart,
    PrecollectedProviderOutput, ProjectPopulation, ProjectSourceParts, RelationFileSlice,
    RuleProjectRelations,
};
use crate::cross_file::concepts::project_collect::types::{ObservedBatch, ProjectRowCollector};
use crate::cross_file::concepts::project_writing::interface::{
    ProjectTablesWriterServicePort, ProjectWritingServicePort, SliceServicePort as _,
    VisitWriterServicePort as _,
};
use crate::cross_file::concepts::project_writing::types::CollectedPartials;
use crate::cross_file::interface::PopulationReachServicePort;
use crate::cross_file::types::{CrossFilePoint, ProjectInputs, ProjectReach, ProjectRoot};
use crate::project_tables::interface::{
    FileTablesServicePort, ProjectTablesServicePort, WitnessServicePort,
};
use crate::project_tables::types::{FileTablesRequest, ProjectFileRead, WitnessAvailability};
use crate::scan::errors::FileRefusal;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{FilePath, ObservedEntries, ProjectEntries, SourcePath};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_language::connection::concepts::language_port::types::FileNote;
use ryo_language::connection::concepts::manifest::types::PerFileSupport;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::types::{Coverage, NoteRequest};
use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_programs::load::types::{ProgramBasesView, Programs};
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::types::{NameRef, Relation, RelationLookup, RelationNotes, RowScope};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::interface::DescriptionServicePort as Description;
use ryo_relations::form::interface::FormServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::table::types::Count;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;
use std::sync::Arc;

mod catalog;

impl From<(&FxHashMap<RuleOrdinal, ProjectReach>, RuleOrdinal)> for ProjectReach {
    fn from((reach, rule): (&FxHashMap<RuleOrdinal, ProjectReach>, RuleOrdinal)) -> Self {
        reach.get(&rule).copied().unwrap_or(Self::WholeProject)
    }
}
impl<K: Send + Sync + 'static> Debug for PopulationBuild<K> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(PopulationBuild))
            .finish_non_exhaustive()
    }
}
impl<K: Send + Sync + 'static> Debug for PopulationStaging<K> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Built(build) => f.debug_tuple(stringify!(Built)).field(build).finish(),
            Self::Refused => f.write_str(stringify!(Refused)),
        }
    }
}
impl<L, F, Cat, Sym, D: Clone> Clone for ProjectSourceParts<L, F, Cat, Sym, D> {
    fn clone(&self) -> Self {
        Self {
            language: Arc::clone(&self.language),
            stores: Arc::clone(&self.stores),
            catalog: Arc::clone(&self.catalog),
            symbols: Arc::clone(&self.symbols),
            dictionaries: self.dictionaries.clone(),
        }
    }
}

/// Population planning service owning shared project sources, row projector, writers, and instruments.
pub(super) struct PopulationService<L, F, Cat, Desc, Sym, I, P, D, R> {
    /// Shared project provider, stores, catalog, symbols, and dictionaries.
    sources: ProjectSourceParts<L, F, Cat, Sym, D>,
    /// Description metadata for project relations.
    description: Desc,
    /// Typed row projector.
    projector: P,
    /// Selected project-table writers.
    writers: R,
    /// Measurement observer for population construction.
    instruments: I,
}

/// Owned [`ProjectPopulation`] specialized for language port `L` and store factory `F`.
type OwnedPopulation<F, I, P, L> = ProjectPopulation<
    F,
    I,
    P,
    <L as LanguagePort>::Project,
    <<F as StoreFactory>::Store as PackTablesServicePort>::Packed,
>;

/// Owned per-file project population paired with the configured project-table writers.
pub(super) struct ProjectPopulationReader<F, I, P, L, R>
where
    L: LanguagePort,
    F: StoreFactory + Send + Sync,
{
    /// Built per-file population slices, reach map, and visit context.
    population: OwnedPopulation<F, I, P, L>,
    /// Selected project-table writers for serving witness and file reads.
    writers: R,
}

/// Session constructing one owned [`ProjectPopulationReader`] against a live entry observer.
pub(super) struct PopulationReadReader<'a, Owner, O> {
    /// Owning population service.
    owner: &'a Owner,
    /// Live entry observer for validating provider receipts.
    observe: &'a O,
}

/// Session classifying and slicing one ordered project-relation set into `PopulationBuild`.
pub(super) struct PopulationLayoutWriter<'a, Owner, O, S> {
    /// Owning population service.
    owner: &'a Owner,
    /// Live entry observer for validating provider receipts.
    observe: &'a O,
    /// Coordinator worker table store for packing slices.
    store: &'a mut S,
}

/// Witness reader serving precollected project slices to screening.
pub(super) struct PopulationWitnessWriter<'a, Pop, W> {
    /// Owned per-file project population reader.
    population: &'a Pop,
    /// Destination column fill sink.
    fill: &'a mut W,
}

/// File-visit project tables reader serving precollected and live in-visit tables.
pub(super) struct PopulationFileTablesReader<'a, Pop, O, W> {
    /// Owned per-file project population reader.
    population: &'a Pop,
    /// Live entry observer for in-visit receipt verification.
    observe: &'a O,
    /// Destination column fill sinks indexed by requested relation position.
    fills: &'a mut [W],
}

impl<F, I, P, L, R> ProjectPopulationReader<F, I, P, L, R>
where
    L: LanguagePort,
    F: StoreFactory + Send + Sync,
{
    /// Binds a built project population with its configured project-table writers.
    pub(super) const fn with(population: OwnedPopulation<F, I, P, L>, writers: R) -> Self {
        Self {
            population,
            writers,
        }
    }
}
impl<F, I, P, L, R> From<(OwnedPopulation<F, I, P, L>, R)>
    for ProjectPopulationReader<F, I, P, L, R>
where
    L: LanguagePort,
    F: StoreFactory + Send + Sync,
{
    fn from((population, writers): (OwnedPopulation<F, I, P, L>, R)) -> Self {
        Self::with(population, writers)
    }
}
impl<'a, Owner, O> PopulationReadReader<'a, Owner, O> {
    /// Binds owning population service and live entry observer.
    pub(super) const fn with(owner: &'a Owner, observe: &'a O) -> Self {
        Self { owner, observe }
    }
}
impl<'a, Owner, O> From<(&'a Owner, &'a O)> for PopulationReadReader<'a, Owner, O> {
    fn from((owner, observe): (&'a Owner, &'a O)) -> Self {
        Self::with(owner, observe)
    }
}
impl<'a, Owner, O, S> PopulationLayoutWriter<'a, Owner, O, S> {
    /// Binds owning population service, live entry observer, and packing store.
    pub(super) const fn with(owner: &'a Owner, observe: &'a O, store: &'a mut S) -> Self {
        Self {
            owner,
            observe,
            store,
        }
    }
}
impl<'a, Owner, O, S> From<(&'a Owner, (&'a O, &'a mut S))>
    for PopulationLayoutWriter<'a, Owner, O, S>
{
    fn from((owner, (observe, store)): (&'a Owner, (&'a O, &'a mut S))) -> Self {
        Self::with(owner, observe, store)
    }
}
impl<'a, Pop, W> PopulationWitnessWriter<'a, Pop, W> {
    /// Binds owned project population reader and destination witness fill sink.
    pub(super) const fn with(population: &'a Pop, fill: &'a mut W) -> Self {
        Self { population, fill }
    }
}
impl<'a, Pop, W> From<(&'a Pop, &'a mut W)> for PopulationWitnessWriter<'a, Pop, W> {
    fn from((population, fill): (&'a Pop, &'a mut W)) -> Self {
        Self::with(population, fill)
    }
}
impl<'a, Pop, O, W> PopulationFileTablesReader<'a, Pop, O, W> {
    /// Binds owned project population reader, live entry observer, and destination fill sinks.
    pub(super) const fn with(population: &'a Pop, observe: &'a O, fills: &'a mut [W]) -> Self {
        Self {
            population,
            observe,
            fills,
        }
    }
}
impl<'a, Pop, O, W> From<(&'a Pop, (&'a O, &'a mut [W]))>
    for PopulationFileTablesReader<'a, Pop, O, W>
{
    fn from((population, (observe, fills)): (&'a Pop, (&'a O, &'a mut [W]))) -> Self {
        Self::with(population, observe, fills)
    }
}

impl<L, F, Cat, Desc, Sym, I, P, D, R> PopulationService<L, F, Cat, Desc, Sym, I, P, D, R>
where
    L: LanguagePort<Instruments = I>,
    F: StoreFactory + Send + Sync,
    Cat: Catalog,
    Desc: Description,
    Sym: SymbolTable + Send + Sync,
    P: FormServicePort + Send + Sync + Clone,
    D: InternServicePort<Instruments = I>,
    R: ProjectWritingServicePort<Kit = I>,
    I: Instruments + Clone,
{
    /// Install the current recorder and writers at construction.
    pub(super) fn new(
        inputs: PopulationParts<L, F, Cat, Desc, Sym, P, D>,
        writers: impl FnOnce(&ProjectSourceParts<L, F, Cat, Sym, D>, I) -> R,
        instruments: I,
    ) -> Self {
        let selected = writers(&inputs.sources, instruments.clone());
        Self {
            sources: inputs.sources,
            description: inputs.description,
            projector: inputs.projector,
            writers: selected,
            instruments,
        }
    }

    /// Queries precollected provider entries for `inputs` and `kept`.
    fn probe_precollected_entries(
        &self,
        inputs: &ProjectInputs<'_>,
        kept: &[Relation],
    ) -> ProjectEntries {
        let empty_notes = vec![FileNote::Unwritten; inputs.inventory.len()];
        let observed = ObservedEntries::default();
        let start = self
            .instruments
            .enter(CrossFilePoint::PopulationEntries.into());
        let probe = catalog::precollected_probe_request(inputs, &empty_notes, kept, &observed);
        let entries = self.sources.language.project_entries(&probe);
        self.instruments.leave(
            start,
            &catalog::rows_out_count(Count::from(entries.0.len())),
        );
        entries
    }

    /// Queries the precollected provider with verified `observed` entries and collects rows.
    fn finish_precollected_query(
        &self,
        inputs: &ProjectInputs<'_>,
        kept: &[Relation],
        observed: &ObservedEntries,
    ) -> Option<PrecollectedProviderOutput> {
        let empty_notes = vec![FileNote::Unwritten; inputs.inventory.len()];
        let read_req = catalog::precollected_probe_request(inputs, &empty_notes, kept, observed);
        let start = self
            .instruments
            .enter(CrossFilePoint::PopulationProvider.into());
        let (mut symbols, mut rows) = (Symbols::default(), ProjectFileRows::default());
        let collected = match self
            .sources
            .language
            .project(&read_req, &mut symbols, &mut rows)
        {
            Ok(answer) => {
                let col = self
                    .instruments
                    .enter(CrossFilePoint::PopulationCollect.into());
                let collector = ProjectRowCollector::from((&self.projector, rows));
                self.instruments.leave(col, &[]);
                catalog::finish_precollected_output(inputs, observed, answer, collector, symbols)
            }
            Err(_) => None,
        };
        self.instruments.leave(start, &[]);
        collected
    }

    /// Splits `rels` into note-dependent in-visit relations and precollected kept relations, validating file column counts.
    fn partition_visit_and_kept(&self, rels: &[Relation]) -> Option<PartitionedRelations> {
        let (mut in_visit, mut kept) = (Vec::new(), Vec::new());
        for &rel in rels {
            if self.description.needs_notes(rel) == RelationNotes::Needed {
                if catalog::has_single_file_column(self.sources.catalog.kinds(rel))
                    == Presence::Absent
                {
                    return None;
                }
                in_visit.push(rel);
            } else {
                kept.push(rel);
            }
        }
        Some(PartitionedRelations { in_visit, kept })
    }
}

impl<L, F, Cat, Desc, Sym, I, P, D, R, O: FileProject, S: Tables> PopulationLayoutServicePort<S>
    for PopulationLayoutWriter<'_, PopulationService<L, F, Cat, Desc, Sym, I, P, D, R>, O, S>
where
    L: LanguagePort<Instruments = I>,
    F: StoreFactory + Send + Sync,
    Cat: Catalog,
    Desc: Description,
    Sym: SymbolTable + Send + Sync,
    P: FormServicePort + Send + Sync + Clone,
    D: InternServicePort<Instruments = I>,
    R: ProjectWritingServicePort<Kit = I>,
    I: Instruments + Clone,
{
    /// Evaluates one distinct ordered relation set and records its parts on `PerFile` success.
    fn evaluate_relation_set(
        self,
        inputs: &ProjectInputs<'_>,
        rels: &[Relation],
        build: &mut PopulationBuild<S::Packed>,
    ) -> ProjectReach {
        let sources = self.owner.sources();
        let Some(PartitionedRelations { in_visit, kept }) =
            self.owner.partition_visit_and_kept(rels)
        else {
            return ProjectReach::WholeProject;
        };
        if !in_visit.is_empty()
            && self.owner.supports_in_visit(inputs.inventory, &in_visit) == Presence::Absent
        {
            return ProjectReach::WholeProject;
        }
        let new_slices: Vec<RelationFileSlice<S::Packed>> = if kept.is_empty() {
            Vec::new()
        } else {
            let mut entries = self.owner.probe_precollected_entries(inputs, &kept);
            let obs = self
                .owner
                .instruments
                .enter(CrossFilePoint::PopulationObserve.into());
            let observed = ObservedBatch::from((self.observe, &mut entries)).0;
            drop(entries);
            self.owner.instruments.leave(obs, &[]);
            let Some(out) = self
                .owner
                .finish_precollected_query(inputs, &kept, &observed)
            else {
                return ProjectReach::WholeProject;
            };
            if !kept.iter().all(|&rel| {
                catalog::is_sliceable_kinds(sources.catalog.kinds(rel)) == Presence::Present
            }) {
                return ProjectReach::WholeProject;
            }
            let mut writers = R::Tables::<'_, S>::from((
                &self.owner.writers,
                (&mut *self.store, FxHashMap::default()),
            ));
            ProjectTablesWriterServicePort::open(&mut writers, &kept);
            let mut partials = CollectedPartials::default();
            let drained = writers.drain_into_writers(
                out.collector,
                &out.symbols,
                &out.all_paths,
                &mut build.words,
                &mut partials,
            );
            if drained.is_err() || !partials.0.is_empty() {
                writers.release(&kept);
                return ProjectReach::WholeProject;
            }
            let Ok(slices) = writers.slice(&kept, &out.all_paths) else {
                return ProjectReach::WholeProject;
            };
            slices.0
        };

        catalog::record_built_parts(
            build,
            in_visit.iter().map(|&rel| InVisitPart {
                relation: rel,
                kinds: sources.catalog.kinds(rel),
            }),
            new_slices.into_iter().map(|slice| {
                let kinds = sources.catalog.kinds(slice.relation);
                PrecollectedPart { slice, kinds }
            }),
        );
        ProjectReach::PerFile
    }
}

impl<Owner, O, L, F, Cat, Sym, D, I> PopulationReadReader<'_, Owner, O>
where
    Owner: PopulationServicePort<
            Sources = ProjectSourceParts<L, F, Cat, Sym, D>,
            Packed = <F::Store as PackTablesServicePort>::Packed,
            Instruments = I,
        >,
    L: LanguagePort<Instruments = I>,
    F: StoreFactory + Send + Sync,
    Cat: Catalog,
    Sym: SymbolTable + Send + Sync,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
    O: FileProject,
{
    /// Builds the owned per-file `Owner::Population` through `Owner::Layout` and `finish_population`.
    fn build_with(
        self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: &ProjectInputs<'_>,
    ) -> Owner::Population {
        let sources = self.owner.sources();
        let kit = self.owner.instruments();
        let start = kit.enter(CrossFilePoint::ProjectPopulation.into());
        let rule_rels = self.owner.selected_project_relations(programs, selected);
        let catalog_snapshot = self.owner.snapshot_catalog();
        let (reach, staging) = if matches!(inputs.root_check, ProjectRoot::Refused(_)) {
            kit.leave(start, &[]);
            (
                RuleReachMap(catalog::refused_reach_map(&rule_rels.0)),
                PopulationStaging::Refused,
            )
        } else {
            let mut reach = RuleReachMap::default();
            let mut store = sources.stores.worker(WorkerShare(Count::from(1_usize)));
            let mut build = catalog::new_population_build(
                sources.dictionaries.layer(&FrozenDictionary::default()),
            );
            let mut set_outcomes: Vec<CachedSetReach> = Vec::new();
            for RuleProjectRelations { rule, relations } in rule_rels.0 {
                let verdict = if relations.is_empty() {
                    ProjectReach::PerFile
                } else if let Some(cached) = catalog::cached_set_reach(&set_outcomes, &relations) {
                    cached
                } else {
                    let evaluated = Owner::Layout::from((self.owner, (self.observe, &mut store)))
                        .evaluate_relation_set(inputs, &relations, &mut build);
                    set_outcomes.push(CachedSetReach {
                        relations,
                        reach: evaluated,
                    });
                    evaluated
                };
                let _prev = reach.0.insert(rule, verdict);
            }
            kit.leave(
                start,
                &catalog::rows_out_count(catalog::count_per_file(&reach.0)),
            );
            (reach, PopulationStaging::Built(build))
        };
        self.owner
            .finish_population(inputs, reach, staging, catalog_snapshot)
    }
}

impl<L, F, Cat, Desc, Sym, I, P, D, R, O> PopulationReadServicePort
    for PopulationReadReader<'_, PopulationService<L, F, Cat, Desc, Sym, I, P, D, R>, O>
where
    L: LanguagePort<Instruments = I>,
    F: StoreFactory + Send + Sync,
    Cat: Catalog,
    Desc: Description,
    Sym: SymbolTable + Send + Sync,
    P: FormServicePort + Send + Sync + Clone,
    D: InternServicePort<Instruments = I>,
    R: ProjectWritingServicePort<Kit = I>,
    I: Instruments + Clone,
    O: FileProject,
{
    type Population = ProjectPopulationReader<F, I, P, L, R>;

    fn build_project_population(
        self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: &ProjectInputs<'_>,
    ) -> Self::Population {
        self.build_with(programs, selected, inputs)
    }
}

impl<L, F, Cat, Desc, Sym, I, P, D, R> PopulationServicePort
    for PopulationService<L, F, Cat, Desc, Sym, I, P, D, R>
where
    L: LanguagePort<Instruments = I>,
    F: StoreFactory + Send + Sync,
    Cat: Catalog,
    Desc: Description,
    Sym: SymbolTable + Send + Sync,
    P: FormServicePort + Send + Sync + Clone,
    D: InternServicePort<Instruments = I>,
    R: ProjectWritingServicePort<Kit = I>,
    I: Instruments + Clone,
{
    type Sources = ProjectSourceParts<L, F, Cat, Sym, D>;
    fn sources(&self) -> &Self::Sources {
        &self.sources
    }
    type Packed = <F::Store as PackTablesServicePort>::Packed;
    type Project = L::Project;
    type Population = ProjectPopulationReader<F, I, P, L, R>;
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.instruments
    }

    type Session<'a, O>
        = PopulationReadReader<'a, Self, O>
    where
        Self: 'a,
        O: FileProject + 'a;
    type Layout<'a, O, S>
        = PopulationLayoutWriter<'a, Self, O, S>
    where
        Self: 'a,
        O: FileProject + 'a,
        S: Tables + 'a;
    fn supports_in_visit(&self, inventory: &[FilePath], in_visit: &[Relation]) -> Presence {
        if inventory.is_empty() || in_visit.is_empty() {
            return Presence::Absent;
        }
        let connections = self.sources.language.connections();
        let mut any_per_file = false;
        for &rel in in_visit {
            for conn in connections {
                let engine = &conn.as_ref().project;
                if engine.per_file_support() == PerFileSupport::Supported
                    && engine.per_file_relations().contains(&rel)
                {
                    any_per_file = true;
                } else if engine.coverage(rel) == Coverage::Answers {
                    return Presence::Absent;
                } else {
                    // Language does not answer `rel`.
                }
            }
        }
        if any_per_file {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    fn snapshot_catalog(&self) -> PopulationCatalog {
        let catalog = &self.sources.catalog;
        let (mut kinds, mut names) = (FxHashMap::default(), FxHashMap::default());
        for &rel in catalog.all() {
            let _k = kinds.insert(rel, catalog.kinds(rel));
            let _n = names.insert(rel, catalog.name(rel));
        }
        PopulationCatalog { kinds, names }
    }

    fn selected_project_relations(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
    ) -> SelectedProjectRelations {
        let catalog = &self.sources.catalog;
        let mut out = Vec::with_capacity(selected.len());
        for &rule in selected {
            let Ok(bases) = ProgramBasesView::from((programs, rule)).0 else {
                continue;
            };
            let mut relations = Vec::new();
            for base in bases {
                if let RelationLookup::Found(rel) =
                    catalog.relation_named(NameRef::from(base.name.as_ref()))
                    && catalog.scope_of(rel) == RowScope::Project
                    && !relations.contains(&rel)
                {
                    relations.push(rel);
                }
            }
            out.push(RuleProjectRelations { rule, relations });
        }
        SelectedProjectRelations(out)
    }

    fn finish_population(
        &self,
        inputs: &ProjectInputs<'_>,
        reach: RuleReachMap,
        build: PopulationStaging<Self::Packed>,
        catalog: PopulationCatalog,
    ) -> Self::Population {
        let (parts, words, visit) = match build {
            PopulationStaging::Built(staged) => {
                let visit = (!staged.visit_relations.is_empty()
                    && self.supports_in_visit(inputs.inventory, &staged.visit_relations)
                        == Presence::Present)
                    .then(|| {
                        let conns = self.sources.language.connections().iter();
                        let linked = conns
                            .map(|conn| Arc::clone(&conn.as_ref().project))
                            .collect();
                        catalog::visit_context_for(inputs, &staged.visit_relations, linked)
                    });
                (
                    staged.parts,
                    self.sources.dictionaries.freeze(staged.words),
                    visit,
                )
            }
            PopulationStaging::Refused => (FxHashMap::default(), FrozenDictionary::default(), None),
        };
        From::from((
            ProjectPopulation {
                stores: Arc::clone(&self.sources.stores),
                reach: reach.0,
                parts,
                words,
                visit,
                catalog,
                projector: self.projector.clone(),
                instruments: self.instruments.clone(),
            },
            self.writers.clone(),
        ))
    }
}

impl<F, I, P, L, R> PopulationReachServicePort for ProjectPopulationReader<F, I, P, L, R>
where
    L: LanguagePort,
    F: StoreFactory + Send + Sync,
    I: Instruments,
    P: FormServicePort + Send + Sync,
    R: ProjectWritingServicePort<Kit = I>,
{
    fn per_file(&self, rule: RuleOrdinal) -> ProjectReach {
        ProjectReach::from((&self.population.reach, rule))
    }
}

impl<F, I, P, L, R> ProjectTablesServicePort<I> for ProjectPopulationReader<F, I, P, L, R>
where
    L: LanguagePort,
    F: StoreFactory + Send + Sync,
    I: Instruments,
    P: FormServicePort + Send + Sync,
    R: ProjectWritingServicePort<Kit = I>,
{
    type Witness<'a, W: TableFill + 'a>
        = PopulationWitnessWriter<'a, Self, W>
    where
        Self: 'a;
    type File<'a, O: FileProject + 'a, W: TableFill + 'a>
        = PopulationFileTablesReader<'a, Self, O, W>
    where
        Self: 'a;
    fn reads_in_visit(&self) -> NoteRequest {
        if self.population.visit.is_some() {
            NoteRequest::Wanted
        } else {
            NoteRequest::Unwanted
        }
    }
}

impl<F, I, P, L, R, W: TableFill> WitnessServicePort
    for PopulationWitnessWriter<'_, ProjectPopulationReader<F, I, P, L, R>, W>
where
    L: LanguagePort,
    F: StoreFactory + Send + Sync,
    I: Instruments,
    P: FormServicePort + Send + Sync,
    R: ProjectWritingServicePort<Kit = I>,
{
    fn witness(
        self,
        part: Relation,
        path: SourcePath<'_>,
        file: FileId,
        words: &mut Dictionary,
    ) -> WitnessAvailability {
        let pop = &self.population.population;
        let Some(entry) = pop.parts.get(&part) else {
            return WitnessAvailability::Unavailable;
        };
        if entry.source == PartSource::InVisit {
            return WitnessAvailability::Unavailable;
        }
        let key = FilePath::from(path.as_ref().to_owned());
        let packed = entry.slices.get(&key).map(|blk| pop.stores.packed(blk));
        let _rows = R::Slice::from((&self.population.writers, (packed.as_ref(), self.fill)))
            .write_packed_slice(entry.kinds, &pop.words, file, words);
        WitnessAvailability::Known
    }
}

impl<F, I, P, L, R, O: FileProject, W: TableFill> FileTablesServicePort
    for PopulationFileTablesReader<'_, ProjectPopulationReader<F, I, P, L, R>, O, W>
where
    L: LanguagePort,
    F: StoreFactory + Send + Sync,
    I: Instruments,
    P: FormServicePort + Send + Sync,
    R: ProjectWritingServicePort<Kit = I>,
{
    fn file_tables(self, request: FileTablesRequest<'_>) -> Result<ProjectFileRead, FileRefusal> {
        let pop = &self.population.population;
        let fills = self.fills;
        let start = pop
            .instruments
            .enter(CrossFilePoint::PopulationFileTables.into());
        let (mut total_rows, mut visit_indices, mut visit_rels) = (0_usize, Vec::new(), Vec::new());
        let path_key = FilePath::from(request.path.as_ref().to_owned());
        for (idx, &rel) in request.wanted.iter().enumerate() {
            let Some(sink) = fills.get_mut(idx) else {
                continue;
            };
            match pop.parts.get(&rel) {
                Some(entry) if entry.source == PartSource::Precollected => {
                    let packed = entry
                        .slices
                        .get(&path_key)
                        .map(|blk| pop.stores.packed(blk));
                    let rows = R::Slice::from((&self.population.writers, (packed.as_ref(), sink)))
                        .write_packed_slice(entry.kinds, &pop.words, request.file, request.words);
                    total_rows = total_rows.saturating_add(usize::from(rows));
                }
                Some(_) => {
                    visit_indices.push(Count::from(idx));
                    visit_rels.push(rel);
                }
                None => {
                    for _ in pop.catalog.kinds.get(&rel).copied().unwrap_or(&[]) {
                        let mut buf = sink.take();
                        buf.0.clear();
                        sink.column(buf);
                    }
                }
            }
        }
        let mut result = ProjectFileRead::default();
        if !visit_rels.is_empty()
            && let Some(visit) = &pop.visit
        {
            let visit_req = catalog::visit_read_request(&request, &visit_rels, &visit_indices);
            let visit_args = (self.observe, fills, visit, &pop.catalog, &pop.projector);
            let read_res = R::Visit::from((&self.population.writers, visit_args))
                .read_visit_tables(&visit_req, request.words, &mut result);
            match read_res {
                Ok(visit_rows) => total_rows = total_rows.saturating_add(usize::from(visit_rows)),
                Err(err) => {
                    pop.instruments.leave(start, &[]);
                    return Err(err);
                }
            }
        }
        pop.instruments
            .leave(start, &catalog::rows_out_count(Count::from(total_rows)));
        Ok(result)
    }
}
