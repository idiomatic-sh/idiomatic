//! Pure layout classification, precollected request builders, and provider output helpers.
use super::super::types::{
    CachedSetReach, InVisitPart, PartSource, PopulationBuild, PopulationPart, PrecollectedPart,
    PrecollectedProviderOutput, RuleProjectRelations, VisitContext, VisitReadRequest,
};
use crate::cross_file::concepts::project_collect::types::{ProjectRowCollector, ReceiptCheck};
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{ProjectInputs, ProjectReach};
use crate::project_tables::types::FileTablesRequest;
use instrumentation::{CountAmount, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{ObservedEntries, Repository};
use ryo_language::connection::concepts::language_port::types::{
    FileNote, ProjectAnswer, ProjectToRead,
};
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::{CellKind, Count};
use ryo_tree::tree_read::types::Presence;
use std::sync::Arc;

/// Looks up a previously computed reach verdict for an identical ordered relation set.
pub(super) fn cached_set_reach(
    outcomes: &[CachedSetReach],
    relations: &[Relation],
) -> Option<ProjectReach> {
    outcomes
        .iter()
        .find(|entry| entry.relations.as_slice() == relations)
        .map(|entry| entry.reach)
}

/// Builds a [`VisitReadRequest`] from an incoming file-tables request and queued in-visit slices.
pub(super) fn visit_read_request<'a>(
    request: &FileTablesRequest<'a>,
    visit_rels: &'a [Relation],
    visit_indices: &'a [Count],
) -> VisitReadRequest<'a> {
    VisitReadRequest {
        file: request.file,
        path: request.path,
        notes: request.notes,
        language: request.language,
        visit_rels,
        visit_indices,
    }
}

/// Constructs an empty [`PopulationBuild`] seeded with `words`.
pub(super) fn new_population_build<K>(words: Dictionary) -> PopulationBuild<K>
where
    K: Send + Sync + 'static,
{
    PopulationBuild {
        words,
        parts: FxHashMap::default(),
        visit_relations: Vec::new(),
    }
}

/// Checks whether a relation has exactly one `CellKind::File` column.
pub(super) fn has_single_file_column(kinds: &[CellKind]) -> Presence {
    if kinds.iter().filter(|&&kind| kind == CellKind::File).count() == 1_usize {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Checks whether a single relation's column kinds are eligible for per-file slicing.
pub(super) fn is_sliceable_kinds(kinds: &[CellKind]) -> Presence {
    let single_file = kinds.iter().filter(|&&kind| kind == CellKind::File).count() == 1_usize
        && !kinds
            .iter()
            .any(|&kind| matches!(kind, CellKind::Node | CellKind::Span));
    if single_file {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Builds an entries probe request over `inputs` and `kept` with unwritten placeholder notes.
pub(super) fn precollected_probe_request<'a>(
    inputs: &'a ProjectInputs<'a>,
    empty_notes: &'a [FileNote],
    kept: &'a [Relation],
    observed: &'a ObservedEntries,
) -> ProjectToRead<'a> {
    ProjectToRead {
        root: inputs.root,
        repository: Repository::from(inputs),
        search_scope: inputs.scope,
        given_inventory: inputs.given_inventory,
        observed_entries: observed,
        manifests: &[],
        files: inputs.inventory,
        notes: empty_notes,
        wanted: kept,
    }
}

/// Builds a [`VisitContext`] from validated `connections` and `in_visit` relations.
pub(super) fn visit_context_for<Link>(
    inputs: &ProjectInputs<'_>,
    in_visit: &[Relation],
    connections: Vec<Arc<Link>>,
) -> VisitContext<Link> {
    VisitContext {
        root: inputs.root.clone(),
        repository: Repository::from(inputs),
        search_scope: inputs.scope.clone(),
        given_inventory: inputs.given_inventory.clone(),
        files: inputs.inventory.to_vec(),
        wanted: in_visit.to_vec(),
        connections,
    }
}

/// Verifies precollected provider receipts and builds [`PrecollectedProviderOutput`].
pub(super) fn finish_precollected_output(
    inputs: &ProjectInputs<'_>,
    observed: &ObservedEntries,
    answer: ProjectAnswer,
    collector: ProjectRowCollector,
    symbols: Symbols,
) -> Option<PrecollectedProviderOutput> {
    if ReceiptCheck::from((observed, answer.observed_entries.as_slice())) != ReceiptCheck::Matches
        || !answer.refused.is_empty()
        || !collector.partials.is_empty()
    {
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

/// Marks every selected rule in `rule_rels` as `ProjectReach::WholeProject`.
pub(super) fn refused_reach_map(
    rule_rels: &[RuleProjectRelations],
) -> FxHashMap<RuleOrdinal, ProjectReach> {
    rule_rels
        .iter()
        .map(|item| (item.rule, ProjectReach::WholeProject))
        .collect()
}

/// Formats one row-output count entry for cross-file phase leave reporting.
pub(super) fn rows_out_count(count: Count) -> [MeasurementCount; 1] {
    [MeasurementCount {
        name: CrossFileCount::RowsOut.into(),
        value: CountAmount::from(u64::try_from(usize::from(count)).unwrap_or(u64::MAX)),
    }]
}

/// Counts rules classified as per-file eligible in `reach`.
pub(super) fn count_per_file(reach: &FxHashMap<RuleOrdinal, ProjectReach>) -> Count {
    Count::from(
        reach
            .values()
            .filter(|&&verdict| verdict == ProjectReach::PerFile)
            .count(),
    )
}

/// Inserts in-visit and precollected per-file relation parts into `build`.
pub(super) fn record_built_parts<K>(
    build: &mut PopulationBuild<K>,
    in_visit: impl IntoIterator<Item = InVisitPart>,
    precollected: impl IntoIterator<Item = PrecollectedPart<K>>,
) where
    K: Send + Sync + 'static,
{
    for item in in_visit {
        if !build.visit_relations.contains(&item.relation) {
            build.visit_relations.push(item.relation);
        }
        let _entry = build
            .parts
            .entry(item.relation)
            .or_insert_with(|| PopulationPart {
                kinds: item.kinds,
                source: PartSource::InVisit,
                slices: FxHashMap::default(),
            });
    }
    for item in precollected {
        let _entry = build
            .parts
            .entry(item.slice.relation)
            .or_insert_with(|| PopulationPart {
                kinds: item.kinds,
                source: PartSource::Precollected,
                slices: item.slice.slices,
            });
    }
}
