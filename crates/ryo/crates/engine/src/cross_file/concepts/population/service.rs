//! Per-file `ProjectPopulation` construction and `ProjectTables` implementation.

use super::schema::{
    collect_precollected_slices, probe_visit_context, read_visit_tables, selected_project_relations,
};
use super::types::{
    PartSource, PopulationCatalog, PopulationPart, PopulationState, ProjectPopulation,
};
use crate::cross_file::concepts::project_collect::schema::{write_empty_fill, write_packed_slice};
use crate::cross_file::constants::{
    CROSS_FILE_POPULATION_FILE_TABLES, CROSS_FILE_PROJECT_POPULATION, ROWS_OUT,
};
use crate::cross_file::types::{ProjectInputs, ProjectReach, ProjectRoot};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::{ProjectFileRead, WitnessAvailability};
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileLanguage;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::{Bytes, FilePath, FileProject, LanguagePort, NoteRequest, SourcePath};
use ryo_operators::RuleOrdinal;
use ryo_programs::Programs;
use ryo_relations::{Catalog, Description, FileId, Relation, RelationNotes};
use ryo_symbols::{Dictionary, FrozenDictionary};
use ryo_table::{CellKind, Count, PackTables, StoreFactory, StoredRead, TableFill, WorkerShare};

/// Builds the owned per-file [`ProjectPopulation`] for `selected` rule ordinals.
#[expect(
    clippy::too_many_arguments,
    reason = "Building a ProjectPopulation takes language, stores, catalog, description, programs, selected, inputs, and kit."
)]
pub(crate) fn build_project_population<L, F, Cat, Desc, I>(
    language: &L,
    stores: &F,
    catalog: &Cat,
    description: &Desc,
    programs: &Programs,
    selected: &[RuleOrdinal],
    inputs: &ProjectInputs<'_>,
    instruments: I,
) -> ProjectPopulation<<F::Store as PackTables>::Packed, I>
where
    L: LanguagePort,
    F: StoreFactory,
    Cat: Catalog,
    Desc: Description,
    I: Instruments,
{
    let start = instruments.enter(CROSS_FILE_PROJECT_POPULATION);
    let rule_rels = selected_project_relations(programs, selected, catalog);
    let mut reach: FxHashMap<RuleOrdinal, ProjectReach> = FxHashMap::default();

    let catalog_snapshot = PopulationCatalog::from_catalog(catalog);
    if matches!(inputs.root_check, ProjectRoot::Refused(_)) {
        for item in &rule_rels {
            let _prev = reach.insert(item.rule, ProjectReach::WholeProject);
        }
        instruments.leave(start, &[]);
        return ProjectPopulation::new(PopulationState {
            reach,
            parts: FxHashMap::default(),
            words: FrozenDictionary::default(),
            visit: None,
            catalog: catalog_snapshot,
            instruments,
        });
    }

    let mut store = stores.worker(WorkerShare(Count::from(1_usize)));
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut parts: FxHashMap<Relation, PopulationPart<<F::Store as PackTables>::Packed>> =
        FxHashMap::default();
    let mut visit_relations: Vec<Relation> = Vec::new();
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
        let verdict = evaluate_relation_set(
            language,
            &mut store,
            catalog,
            description,
            inputs,
            &rels,
            &mut words,
            &mut parts,
            &mut visit_relations,
            &instruments,
        );
        let _prev = reach.insert(ordinal, verdict);
        set_outcomes.push((rels, verdict));
    }

    let visit = if visit_relations.is_empty() {
        None
    } else {
        probe_visit_context(language, inputs, &visit_relations)
    };
    let frozen_words = ryo_symbols::intern::service::freeze(words);
    let per_file_count = reach
        .values()
        .filter(|&&verdict| verdict == ProjectReach::PerFile)
        .count();
    instruments.leave(
        start,
        &[MeasurementCount {
            name: ROWS_OUT,
            value: CountAmount::from(u64::try_from(per_file_count).unwrap_or(u64::MAX)),
        }],
    );

    ProjectPopulation::new(PopulationState {
        reach,
        parts,
        words: frozen_words,
        visit,
        catalog: catalog_snapshot,
        instruments,
    })
}

/// Evaluates one distinct ordered relation set and records its parts on `PerFile` success.
#[expect(
    clippy::too_many_arguments,
    reason = "Relation-set evaluation bridges language, store, catalog, description, inputs, words, parts, visit list, and instruments."
)]
fn evaluate_relation_set<L, S, Cat, Desc, I>(
    language: &L,
    store: &mut S,
    catalog: &Cat,
    description: &Desc,
    inputs: &ProjectInputs<'_>,
    rels: &[Relation],
    words: &mut Dictionary,
    parts: &mut FxHashMap<Relation, PopulationPart<S::Packed>>,
    visit_relations: &mut Vec<Relation>,
    instruments: &I,
) -> ProjectReach
where
    L: LanguagePort,
    S: ryo_table::Tables,
    Cat: Catalog,
    Desc: Description,
    I: Instruments,
{
    let mut in_visit = Vec::new();
    let mut kept = Vec::new();
    for &rel in rels {
        if description.needs_notes(rel) == RelationNotes::Needed {
            in_visit.push(rel);
        } else {
            kept.push(rel);
        }
    }
    for &rel in &in_visit {
        let file_cols = catalog
            .kinds(rel)
            .iter()
            .filter(|&&kind| kind == CellKind::File)
            .count();
        if file_cols != 1_usize {
            return ProjectReach::WholeProject;
        }
    }
    if !in_visit.is_empty() && probe_visit_context(language, inputs, &in_visit).is_none() {
        return ProjectReach::WholeProject;
    }
    let new_slices = if kept.is_empty() {
        Vec::new()
    } else {
        let Some(built) = collect_precollected_slices(
            language,
            store,
            catalog,
            inputs,
            &kept,
            words,
            instruments,
        ) else {
            return ProjectReach::WholeProject;
        };
        built
    };

    for &rel in &in_visit {
        if !visit_relations.contains(&rel) {
            visit_relations.push(rel);
        }
        let _entry = parts.entry(rel).or_insert_with(|| PopulationPart {
            kinds: catalog.kinds(rel),
            source: PartSource::InVisit,
            slices: FxHashMap::default(),
        });
    }
    for slice in new_slices {
        let rel = slice.relation;
        let _entry = parts.entry(rel).or_insert_with(|| PopulationPart {
            kinds: catalog.kinds(rel),
            source: PartSource::Precollected,
            slices: slice.slices,
        });
    }
    ProjectReach::PerFile
}

impl<K, I> ProjectTables for ProjectPopulation<K, I>
where
    K: StoredRead + Send + Sync + 'static,
    I: Instruments,
{
    fn reads_in_visit(&self) -> NoteRequest {
        if self.state().visit.is_some() {
            NoteRequest::Wanted
        } else {
            NoteRequest::Unwanted
        }
    }

    fn witness<W>(
        &self,
        part: Relation,
        path: SourcePath<'_>,
        file: FileId,
        words: &mut Dictionary,
        output: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        let state = self.state();
        let Some(entry) = state.parts.get(&part) else {
            return WitnessAvailability::Unavailable;
        };
        if entry.source == PartSource::InVisit {
            return WitnessAvailability::Unavailable;
        }
        let key = FilePath::from(path.as_ref().to_owned());
        let packed = entry.slices.get(&key);
        let _rows = write_packed_slice(packed, entry.kinds, &state.words, file, words, output);
        WitnessAvailability::Known
    }

    fn file_tables<W>(
        &self,
        file: FileId,
        path: SourcePath<'_>,
        observe: &dyn FileProject,
        notes: &Bytes,
        language: FileLanguage,
        wanted: &[Relation],
        words: &mut Dictionary,
        fills: &mut [W],
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        W: TableFill,
    {
        let state = self.state();
        let start = state.instruments.enter(CROSS_FILE_POPULATION_FILE_TABLES);
        let mut total_rows = 0_usize;
        let mut visit_indices = Vec::new();
        let mut visit_rels = Vec::new();
        let path_key = FilePath::from(path.as_ref().to_owned());

        for (idx, &rel) in wanted.iter().enumerate() {
            let Some(sink) = fills.get_mut(idx) else {
                continue;
            };
            match state.parts.get(&rel) {
                Some(entry) if entry.source == PartSource::Precollected => {
                    let packed = entry.slices.get(&path_key);
                    let rows =
                        write_packed_slice(packed, entry.kinds, &state.words, file, words, sink);
                    total_rows = total_rows.saturating_add(usize::from(rows));
                }
                Some(_) => {
                    visit_indices.push(Count::from(idx));
                    visit_rels.push(rel);
                }
                None => {
                    write_empty_fill(state.catalog.kinds(rel), sink);
                }
            }
        }

        let mut result = ProjectFileRead::default();
        if !visit_rels.is_empty()
            && let Some(visit) = &state.visit
        {
            match read_visit_tables(
                &state.catalog,
                visit,
                file,
                path,
                observe,
                notes,
                language,
                &visit_rels,
                &visit_indices,
                words,
                fills,
                &mut result,
            ) {
                Ok(visit_rows) => {
                    total_rows = total_rows.saturating_add(usize::from(visit_rows));
                }
                Err(err) => {
                    state.instruments.leave(start, &[]);
                    return Err(err);
                }
            }
        }

        state.instruments.leave(
            start,
            &[MeasurementCount {
                name: ROWS_OUT,
                value: CountAmount::from(u64::try_from(total_rows).unwrap_or(u64::MAX)),
            }],
        );
        Ok(result)
    }
}
