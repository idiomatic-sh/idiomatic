//! Build project relations once for each unique layout and serve subsequent file visits.
use super::interface::PopulationServicePort;
use super::interface::{PopulationLayoutServicePort, PopulationReadServicePort};
use super::types::{
    PartSource, PopulationBuild, PopulationCatalog, PopulationPart, PopulationParts,
    PrecollectedProviderOutput, ProjectPopulation, ProjectSourceParts, RelationFileSlice,
    RuleProjectRelations, VisitContext, VisitReadRequest,
};
use crate::cross_file::concepts::project_collect::types::ObservedBatch;
use crate::cross_file::concepts::project_collect::types::ProjectRowCollector;
use crate::cross_file::concepts::project_collect::types::ReceiptCheck;
use crate::cross_file::concepts::project_collect::types::SliceFailure;
use crate::cross_file::concepts::project_writing::interface::{
    ProjectTablesWriterServicePort, ProjectWritingServicePort, SliceServicePort as _,
    VisitWriterServicePort as _,
};
use crate::cross_file::interface::PopulationReachServicePort;
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::CrossFilePoint;
use crate::cross_file::types::ProjectInputs;
use crate::cross_file::types::ProjectReach;
use crate::cross_file::types::ProjectRoot;
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::project_tables::interface::{FileTablesServicePort, WitnessServicePort};
use crate::project_tables::types::FileTablesRequest;
use crate::project_tables::types::ProjectFileRead;
use crate::project_tables::types::WitnessAvailability;
use crate::scan::errors::FileRefusal;
use instrumentation::CountAmount;
use instrumentation::Instruments;
use instrumentation::MeasurementCount;
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{FilePath, ObservedEntries, Repository, SourcePath};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_language::connection::concepts::language_port::types::FileNote;
use ryo_language::connection::concepts::language_port::types::ProjectToRead;
use ryo_language::connection::concepts::manifest::types::PerFileSupport;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::NoteRequest;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_programs::load::types::ProgramBasesView;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::types::NameRef;
use ryo_relations::catalog::types::Relation;
use ryo_relations::catalog::types::RelationLookup;
use ryo_relations::catalog::types::RelationNotes;
use ryo_relations::catalog::types::RowScope;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::interface::DescriptionServicePort as Description;
use ryo_relations::form::interface::FormServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::table::types::{CellKind, Count};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::sync::Arc;

/// Selected population resources or a read bound to those resources and one observer.
pub(super) struct PopulationService<A, B> {
    /// Dependencies chosen for the run.
    selected: A,
    /// Per-service writers or the current project observer.
    binding: B,
}
impl<A, B> From<(A, B)> for PopulationService<A, B> {
    fn from((selected, binding): (A, B)) -> Self {
        Self { selected, binding }
    }
}
impl<L, F, Cat, Desc, Sym, I, P, D, R>
    PopulationService<PopulationParts<L, F, Cat, Desc, Sym, P, D>, (R, I)>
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
            selected: inputs,
            binding: (selected, instruments),
        }
    }
    /// Captures relation names and column kinds from this service's injected catalog.
    fn snapshot_catalog(&self) -> PopulationCatalog {
        let mut kinds = FxHashMap::default();
        let mut names = FxHashMap::default();
        for &rel in self.selected.sources.catalog.all() {
            let _prev_k = kinds.insert(rel, self.selected.sources.catalog.kinds(rel));
            let _prev_n = names.insert(rel, self.selected.sources.catalog.name(rel));
        }
        PopulationCatalog { kinds, names }
    }

    /// Resolves each selected rule's ordered, deduplicated project-scope catalog relations.
    fn selected_project_relations(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
    ) -> Vec<RuleProjectRelations> {
        let mut out = Vec::with_capacity(selected.len());
        for &ordinal in selected {
            let mut rels = Vec::new();
            let Ok(bases) = ProgramBasesView::from((programs, ordinal)).0 else {
                continue;
            };
            for base in bases {
                if let RelationLookup::Found(rel) = self
                    .selected
                    .sources
                    .catalog
                    .relation_named(NameRef::from(base.name.as_ref()))
                    && self.selected.sources.catalog.scope_of(rel) == RowScope::Project
                    && !rels.contains(&rel)
                {
                    rels.push(rel);
                }
            }
            out.push(RuleProjectRelations {
                rule: ordinal,
                relations: rels,
            });
        }
        out
    }

    /// Builds a [`VisitContext`] when linked languages statically support per-file resolution for
    /// all `in_visit` relations.
    fn probe_visit_context(
        &self,
        inputs: &ProjectInputs<'_>,
        in_visit: &[Relation],
    ) -> Option<VisitContext<L::Project>> {
        if self.supports_in_visit(inputs.inventory, in_visit) == Presence::Absent {
            return None;
        }
        Some(VisitContext {
            root: inputs.root.clone(),
            repository: Repository::from(inputs),
            search_scope: inputs.scope.clone(),
            given_inventory: inputs.given_inventory.clone(),
            files: inputs.inventory.to_vec(),
            wanted: in_visit.to_vec(),
            connections: self
                .selected
                .sources
                .language
                .connections()
                .iter()
                .map(|connection| Arc::clone(&connection.as_ref().project))
                .collect(),
        })
    }
}
impl<L, F, Cat, Desc, Sym, I, P, D, R, O: FileProject>
    PopulationService<&PopulationService<PopulationParts<L, F, Cat, Desc, Sym, P, D>, (R, I)>, &O>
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
    /// Query the selected provider once to seed per-file lookups.
    fn query_precollected_provider(
        &self,
        inputs: &ProjectInputs<'_>,
        kept: &[Relation],
    ) -> Option<PrecollectedProviderOutput> {
        let sources = self.selected.sources();
        let kit = &self.selected.binding.1;
        let empty_notes = vec![FileNote::Unwritten; inputs.inventory.len()];
        let entry_start = kit.enter(CrossFilePoint::PopulationEntries.into());
        let probe_read = ProjectToRead {
            root: inputs.root,
            repository: Repository::from(inputs),
            search_scope: inputs.scope,
            given_inventory: inputs.given_inventory,
            observed_entries: &ObservedEntries::default(),
            manifests: &[],
            files: inputs.inventory,
            notes: &empty_notes,
            wanted: kept,
        };
        let mut entries = sources.language.project_entries(&probe_read);
        let entry_rows = u64::try_from(entries.0.len()).unwrap_or(u64::MAX);
        kit.leave(
            entry_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(entry_rows),
            }],
        );

        let obs_start = kit.enter(CrossFilePoint::PopulationObserve.into());
        let observed = ObservedBatch::from((self.binding, &mut entries)).0;
        drop(entries);
        kit.leave(obs_start, &[]);

        let read_req = ProjectToRead {
            observed_entries: &observed,
            ..probe_read
        };
        let prov_start = kit.enter(CrossFilePoint::PopulationProvider.into());
        let mut symbols = Symbols::default();
        let mut rows = ProjectFileRows::default();
        let answer_res = sources.language.project(&read_req, &mut symbols, &mut rows);
        drop(empty_notes);
        let collected = match answer_res {
            Ok(answer)
                if ReceiptCheck::from((&observed, answer.observed_entries.as_slice()))
                    == ReceiptCheck::Matches
                    && answer.refused.is_empty() =>
            {
                let collect_start = kit.enter(CrossFilePoint::PopulationCollect.into());
                let collector =
                    ProjectRowCollector::from((&self.selected.selected.projector, rows));
                kit.leave(collect_start, &[]);
                Some((answer, collector))
            }
            Ok(_) | Err(_) => None,
        };
        kit.leave(prov_start, &[]);
        let (answer, collector) = collected?;
        if !collector.partials.is_empty() {
            return None;
        }
        let mut all_paths = inputs.inventory.to_vec();
        all_paths.extend(answer.unlisted);
        Some(PrecollectedProviderOutput {
            all_paths,
            symbols,
            collector,
        })
    }
}
impl<L, F, Cat, Desc, Sym, I, P, D, R, O: FileProject, S: Tables>
    PopulationService<
        &PopulationService<PopulationParts<L, F, Cat, Desc, Sym, P, D>, (R, I)>,
        (&O, &mut S),
    >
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
    /// Collects and packs precollected relations sliced by file path for one per-file layout.
    fn collect_precollected_slices(
        self,
        inputs: &ProjectInputs<'_>,
        kept: &[Relation],
        words: &mut Dictionary,
    ) -> Result<Vec<RelationFileSlice<S::Packed>>, SliceFailure> {
        let PrecollectedProviderOutput {
            all_paths,
            symbols,
            collector,
        } = PopulationService::from((self.selected, self.binding.0))
            .query_precollected_provider(inputs, kept)
            .ok_or(SliceFailure::Unpackable)?;
        let all_sliceable = kept.iter().all(|&rel| {
            let kinds = self.selected.selected.sources.catalog.kinds(rel);
            kinds.iter().filter(|&&kind| kind == CellKind::File).count() == 1_usize
                && !kinds
                    .iter()
                    .any(|&kind| matches!(kind, CellKind::Node | CellKind::Span))
        });
        if !all_sliceable {
            return Err(SliceFailure::Unpackable);
        }

        let mut writers = R::Tables::<'_, S>::from((
            &self.selected.binding.0,
            (&mut *self.binding.1, FxHashMap::default()),
        ));
        ProjectTablesWriterServicePort::open(&mut writers, kept);
        let mut partials = Vec::new();
        if writers
            .drain_into_writers(collector, &symbols, &all_paths, words, &mut partials)
            .is_err()
            || !partials.is_empty()
        {
            writers.release(kept);
            return Err(SliceFailure::Unpackable);
        }
        writers.slice(kept, &all_paths)
    }
}
impl<L, F, Cat, Desc, Sym, I, P, D, R, O: FileProject, S: Tables> PopulationLayoutServicePort<S>
    for PopulationService<
        &PopulationService<PopulationParts<L, F, Cat, Desc, Sym, P, D>, (R, I)>,
        (&O, &mut S),
    >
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
        let sources = self.selected.sources();
        let mut in_visit = Vec::new();
        let mut kept = Vec::new();
        for &rel in rels {
            if self.selected.selected.description.needs_notes(rel) == RelationNotes::Needed {
                in_visit.push(rel);
            } else {
                kept.push(rel);
            }
        }
        for &rel in &in_visit {
            let file_cols = sources
                .catalog
                .kinds(rel)
                .iter()
                .filter(|&&kind| kind == CellKind::File)
                .count();
            if file_cols != 1_usize {
                return ProjectReach::WholeProject;
            }
        }
        if !in_visit.is_empty()
            && self.selected.supports_in_visit(inputs.inventory, &in_visit) == Presence::Absent
        {
            return ProjectReach::WholeProject;
        }
        let new_slices = if kept.is_empty() {
            Vec::new()
        } else {
            let Ok(slices) = self.collect_precollected_slices(inputs, &kept, &mut build.words)
            else {
                return ProjectReach::WholeProject;
            };
            slices
        };

        for &rel in &in_visit {
            if !build.visit_relations.contains(&rel) {
                build.visit_relations.push(rel);
            }
            let _entry = build.parts.entry(rel).or_insert_with(|| PopulationPart {
                kinds: sources.catalog.kinds(rel),
                source: PartSource::InVisit,
                slices: FxHashMap::default(),
            });
        }
        for slice in new_slices {
            let rel = slice.relation;
            let _entry = build.parts.entry(rel).or_insert_with(|| PopulationPart {
                kinds: sources.catalog.kinds(rel),
                source: PartSource::Precollected,
                slices: slice.slices,
            });
        }
        ProjectReach::PerFile
    }
}
impl<L, F, Cat, Desc, Sym, I, P, D, R, O: FileProject>
    PopulationReadServicePort<
        PopulationService<
            ProjectPopulation<F, I, P, L::Project, <F::Store as PackTablesServicePort>::Packed>,
            R,
        >,
    >
    for PopulationService<
        &PopulationService<PopulationParts<L, F, Cat, Desc, Sym, P, D>, (R, I)>,
        &O,
    >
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
    /// Builds the owned per-file [`ProjectPopulation`] for `selected` rule ordinals.
    fn build_project_population(
        self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: &ProjectInputs<'_>,
    ) -> PopulationService<
        ProjectPopulation<F, I, P, L::Project, <F::Store as PackTablesServicePort>::Packed>,
        R,
    > {
        let sources = self.selected.sources();
        let kit = &self.selected.binding.1;
        let start = kit.enter(CrossFilePoint::ProjectPopulation.into());
        let rule_rels = self.selected.selected_project_relations(programs, selected);
        let mut reach: FxHashMap<RuleOrdinal, ProjectReach> = FxHashMap::default();

        let catalog_snapshot = self.selected.snapshot_catalog();
        if matches!(inputs.root_check, ProjectRoot::Refused(_)) {
            for item in &rule_rels {
                let _prev = reach.insert(item.rule, ProjectReach::WholeProject);
            }
            kit.leave(start, &[]);
            return PopulationService::from((
                ProjectPopulation {
                    stores: Arc::clone(&sources.stores),
                    reach,
                    parts: FxHashMap::default(),
                    words: FrozenDictionary::default(),
                    visit: None,
                    catalog: catalog_snapshot,

                    projector: self.selected.selected.projector.clone(),
                    instruments: kit.clone(),
                },
                self.selected.binding.0.clone(),
            ));
        }

        let mut store = sources.stores.worker(WorkerShare(Count::from(1_usize)));
        let mut build = PopulationBuild {
            words: sources.dictionaries.layer(&FrozenDictionary::default()),
            parts: FxHashMap::default(),
            visit_relations: Vec::new(),
        };
        let mut set_outcomes: Vec<(Vec<Relation>, ProjectReach)> = Vec::new();

        for item in rule_rels {
            let ordinal = item.rule;
            let rels = item.relations;
            if rels.is_empty() {
                let _prev = reach.insert(ordinal, ProjectReach::PerFile);
                continue;
            }
            if let Some((_, cached)) = set_outcomes.iter().find(|(set, _)| set == &rels) {
                let _prev = reach.insert(ordinal, *cached);
                continue;
            }
            let verdict = <PopulationService<_, _> as PopulationServicePort>::Layout::from((
                self.selected,
                (self.binding, &mut store),
            ))
            .evaluate_relation_set(inputs, &rels, &mut build);
            let _prev = reach.insert(ordinal, verdict);
            set_outcomes.push((rels, verdict));
        }

        let visit = if build.visit_relations.is_empty() {
            None
        } else {
            self.selected
                .probe_visit_context(inputs, &build.visit_relations)
        };
        let frozen_words = sources.dictionaries.freeze(build.words);
        let per_file_count = reach
            .values()
            .filter(|&&verdict| verdict == ProjectReach::PerFile)
            .count();
        kit.leave(
            start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(per_file_count).unwrap_or(u64::MAX)),
            }],
        );

        PopulationService::from((
            ProjectPopulation {
                stores: Arc::clone(&sources.stores),
                reach,
                parts: build.parts,
                words: frozen_words,
                visit,
                catalog: catalog_snapshot,

                projector: self.selected.selected.projector.clone(),
                instruments: kit.clone(),
            },
            self.selected.binding.0.clone(),
        ))
    }
}
impl<L, F, Cat, Desc, Sym, I, P, D, R> PopulationServicePort
    for PopulationService<PopulationParts<L, F, Cat, Desc, Sym, P, D>, (R, I)>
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
    type Instruments = I;
    type Sources = ProjectSourceParts<L, F, Cat, Sym, D>;
    fn sources(&self) -> &Self::Sources {
        &self.selected.sources
    }
    type Population = PopulationService<
        ProjectPopulation<F, I, P, L::Project, <F::Store as PackTablesServicePort>::Packed>,
        R,
    >;

    type Session<'a, O>
        = PopulationService<&'a Self, &'a O>
    where
        Self: 'a,
        O: FileProject + 'a;
    type Layout<'a, O, S>
        = PopulationService<&'a Self, (&'a O, &'a mut S)>
    where
        Self: 'a,
        O: FileProject + 'a,
        S: Tables + 'a;
    fn supports_in_visit(&self, inventory: &[FilePath], in_visit: &[Relation]) -> Presence {
        if inventory.is_empty() || in_visit.is_empty() {
            return Presence::Absent;
        }
        let connections = self.selected.sources.language.connections();
        let mut any_per_file = false;
        for &rel in in_visit {
            for conn in connections {
                let engine = &conn.as_ref().project;
                let serves_per_file = engine.per_file_support() == PerFileSupport::Supported
                    && engine.per_file_relations().contains(&rel);
                if serves_per_file {
                    any_per_file = true;
                } else if engine.coverage(rel) == Coverage::Answers {
                    return Presence::Absent;
                } else {
                    // Language does not answer `rel`; skip it.
                }
            }
        }
        if any_per_file {
            Presence::Present
        } else {
            Presence::Absent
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

impl<F, I, P, R, Link: LinkedServicePort> PopulationReachServicePort
    for PopulationService<
        ProjectPopulation<F, I, P, Link, <F::Store as PackTablesServicePort>::Packed>,
        R,
    >
where
    F: StoreFactory + Send + Sync,
    I: Instruments,
    P: FormServicePort + Send + Sync,
    R: ProjectWritingServicePort<Kit = I>,
{
    fn per_file(&self, rule: RuleOrdinal) -> ProjectReach {
        ProjectReach::from((&self.selected.reach, rule))
    }
}
impl<F, I, P, R, Link: LinkedServicePort> ProjectTablesServicePort<I>
    for PopulationService<
        ProjectPopulation<F, I, P, Link, <F::Store as PackTablesServicePort>::Packed>,
        R,
    >
where
    F: StoreFactory + Send + Sync,
    I: Instruments,
    P: FormServicePort + Send + Sync,
    R: ProjectWritingServicePort<Kit = I>,
{
    type Witness<'a, W: TableFill + 'a>
        = PopulationService<&'a Self, &'a mut W>
    where
        Self: 'a;
    type File<'a, O: FileProject + 'a, W: TableFill + 'a>
        = PopulationService<&'a Self, (&'a O, &'a mut [W])>
    where
        Self: 'a;
    fn reads_in_visit(&self) -> NoteRequest {
        if self.selected.visit.is_some() {
            NoteRequest::Wanted
        } else {
            NoteRequest::Unwanted
        }
    }
}
impl<F, I, P, R, Link: LinkedServicePort, W: TableFill> WitnessServicePort
    for PopulationService<
        &PopulationService<
            ProjectPopulation<F, I, P, Link, <F::Store as PackTablesServicePort>::Packed>,
            R,
        >,
        &mut W,
    >
where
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
        let population = &self.selected.selected;
        let Some(entry) = population.parts.get(&part) else {
            return WitnessAvailability::Unavailable;
        };
        if entry.source == PartSource::InVisit {
            return WitnessAvailability::Unavailable;
        }
        let key = FilePath::from(path.as_ref().to_owned());
        let packed = entry
            .slices
            .get(&key)
            .map(|block| population.stores.packed(block));
        let _rows = R::Slice::from((&self.selected.binding, (packed.as_ref(), self.binding)))
            .write_packed_slice(entry.kinds, &population.words, file, words);
        WitnessAvailability::Known
    }
}
impl<F, I, P, R, Link: LinkedServicePort, O: FileProject, W: TableFill> FileTablesServicePort
    for PopulationService<
        &PopulationService<
            ProjectPopulation<F, I, P, Link, <F::Store as PackTablesServicePort>::Packed>,
            R,
        >,
        (&O, &mut [W]),
    >
where
    F: StoreFactory + Send + Sync,
    I: Instruments,
    P: FormServicePort + Send + Sync,
    R: ProjectWritingServicePort<Kit = I>,
{
    fn file_tables(self, request: FileTablesRequest<'_>) -> Result<ProjectFileRead, FileRefusal> {
        let population = &self.selected.selected;
        let fills = &mut *self.binding.1;
        let FileTablesRequest {
            file,
            path,
            notes,
            language,
            wanted,
            words,
        } = request;
        let start = population
            .instruments
            .enter(CrossFilePoint::PopulationFileTables.into());
        let mut total_rows = 0_usize;
        let mut visit_indices = Vec::new();
        let mut visit_rels = Vec::new();
        let path_key = FilePath::from(path.as_ref().to_owned());

        for (idx, &rel) in wanted.iter().enumerate() {
            let Some(sink) = fills.get_mut(idx) else {
                continue;
            };
            match population.parts.get(&rel) {
                Some(entry) if entry.source == PartSource::Precollected => {
                    let packed = entry
                        .slices
                        .get(&path_key)
                        .map(|block| population.stores.packed(block));
                    let rows = R::Slice::from((&self.selected.binding, (packed.as_ref(), sink)))
                        .write_packed_slice(entry.kinds, &population.words, file, words);
                    total_rows = total_rows.saturating_add(usize::from(rows));
                }
                Some(_) => {
                    visit_indices.push(Count::from(idx));
                    visit_rels.push(rel);
                }
                None => {
                    for _ in population.catalog.kinds.get(&rel).copied().unwrap_or(&[]) {
                        let mut buf = sink.take();
                        buf.clear();
                        sink.column(buf);
                    }
                }
            }
        }

        let mut result = ProjectFileRead::default();
        if !visit_rels.is_empty()
            && let Some(visit) = &population.visit
        {
            let visit_req = VisitReadRequest {
                file,
                path,
                notes,
                language,
                visit_rels: &visit_rels,
                visit_indices: &visit_indices,
            };
            match R::Visit::from((
                &self.selected.binding,
                (
                    self.binding.0,
                    fills,
                    visit,
                    &population.catalog,
                    &population.projector,
                ),
            ))
            .read_visit_tables(&visit_req, words, &mut result)
            {
                Ok(visit_rows) => {
                    total_rows = total_rows.saturating_add(usize::from(visit_rows));
                }
                Err(err) => {
                    population.instruments.leave(start, &[]);
                    return Err(err);
                }
            }
        }

        population.instruments.leave(
            start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(total_rows).unwrap_or(u64::MAX)),
            }],
        );
        Ok(result)
    }
}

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
