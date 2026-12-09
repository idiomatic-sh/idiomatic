//! Work-group planning across requests and per-entry input framing for cross-file evaluation.

use super::schema::{
    bind_request_facts, bind_request_hosts, bound_emit_for_rule, number_inventory,
    project_relations_for_rule,
};
use super::types::{
    FramedEval, LoadIndex, RequestIndex, ShardContext, ShardScratch, WorkEntry, WorkGroupKey,
    WorkPlan,
};
use crate::cross_file::concepts::budget::interface::RuleBudget;
use crate::cross_file::concepts::joined::service::{InventoryPresence, build_joined_frontiers};
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::last_reader::service::{ReaderItem, count_readers};
use crate::cross_file::concepts::population::types::{CollectedPopulation, ProjectPopulationSlot};
use crate::cross_file::concepts::readiness::schema::{
    request_file_id, request_file_path, resolve_admitted_paths, validate_closed_plan,
};
use crate::cross_file::concepts::repeats::types::{CarriedMemoTable, HostedMemoTable};
use crate::cross_file::constants::{CROSS_FILE_EVALUATE_SETUP, CROSS_FILE_JOINED_NUMBER, ROWS_IN};
use crate::cross_file::types::{CrossFileRequest, CrossFileRun, RequestFile};
use crate::scan::concepts::completeness::types::IncompleteRead;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, ScanBinding};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::FilePath;
use ryo_operators::{PlanNodeId, Run};
use ryo_plan::RuleCut;
use ryo_relations::{Catalog, FileId};
use ryo_table::{Count, Tables};
use ryo_tree::Locate;
use std::collections::{BTreeMap, BTreeSet};

/// Identity key for deduplicating `Programs` references while assigning deterministic `LoadIndex` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ProgramsPtr(usize);

/// Gathers flat work entries, counts frontier/block readers, and groups deterministically by
/// `(load_index, rule, binding)`.
pub(crate) fn plan_work_groups<S, H, Cat, I>(
    catalog: &Cat,
    run: &CrossFileRun<'_, H>,
    request_pop_slots: &[ProjectPopulationSlot],
    joined: &JoinedHandovers<S>,
    instruments: &I,
) -> WorkPlan
where
    S: Tables,
    Cat: Catalog,
    I: Instruments,
{
    let mut raw_entries = Vec::new();
    let mut frontier_file_lists: Vec<Vec<FileId>> = Vec::new();
    let mut file_path_lists: Vec<Vec<FilePath>> = Vec::new();
    let mut load_indices: FxHashMap<ProgramsPtr, LoadIndex> = FxHashMap::default();
    let mut next_load = 0_usize;

    for (req_idx, req) in run.requests.iter().enumerate() {
        let addr = ProgramsPtr(std::ptr::from_ref(req.programs).addr());
        let load = *load_indices.entry(addr).or_insert_with(|| {
            let assigned = LoadIndex(next_load);
            next_load = next_load.saturating_add(1_usize);
            assigned
        });
        let paths: Vec<FilePath> = req
            .files
            .iter()
            .map(|req_file| FilePath::from(request_file_path(req_file).as_ref().to_owned()))
            .collect();
        let file_ids: Vec<FileId> = req.files.iter().map(request_file_id).collect();
        for closed_rule in req.rules {
            let order = Count::from(raw_entries.len());
            let cut = ryo_programs::program_cut(req.programs, closed_rule.rule);
            let reads_frontiers = matches!(cut, RuleCut::Split(_));
            let rule_needs_project =
                !project_relations_for_rule(catalog, req.programs, closed_rule.rule).is_empty();
            let pop_slot = if rule_needs_project {
                request_pop_slots
                    .get(req_idx)
                    .cloned()
                    .unwrap_or(ProjectPopulationSlot::None)
            } else {
                ProjectPopulationSlot::None
            };
            frontier_file_lists.push(if reads_frontiers {
                file_ids.clone()
            } else {
                Vec::new()
            });
            file_path_lists.push(paths.clone());
            raw_entries.push((order, req_idx, load, *closed_rule, pop_slot));
        }
    }

    let reader_items: Vec<ReaderItem<'_>> = raw_entries
        .iter()
        .enumerate()
        .filter_map(|(idx, &(_, req_idx, _, closed_rule, _))| {
            let req = run.requests.get(req_idx)?;
            let files = file_path_lists.get(idx).map_or(&[][..], Vec::as_slice);
            let frontier_files = frontier_file_lists.get(idx).map_or(&[][..], Vec::as_slice);
            Some(ReaderItem {
                binding: closed_rule.binding,
                request: req.request,
                inventory: req.inputs.inventory,
                files,
                frontier_files,
            })
        })
        .collect();
    let tracker = count_readers(&reader_items, joined, instruments);

    let mut grouped_map: BTreeMap<WorkGroupKey, Vec<WorkEntry>> = BTreeMap::new();
    for (idx, (order, req_idx, load, closed_rule, project_slot)) in
        raw_entries.into_iter().enumerate()
    {
        let Some(req) = run.requests.get(req_idx) else {
            continue;
        };
        let Some(&scope) = tracker.scopes.get(idx) else {
            continue;
        };
        let repeat = tracker.may_repeat(scope);
        let group_key = WorkGroupKey {
            load,
            rule: closed_rule.rule,
            binding: closed_rule.binding,
        };
        grouped_map.entry(group_key).or_default().push(WorkEntry {
            order,
            request_index: RequestIndex(req_idx),
            request: req.request,
            binding: closed_rule.binding,
            rule: closed_rule.rule,
            rows: closed_rule.rows,
            scope,
            repeat,
            project_slot,
        });
    }
    WorkPlan {
        tracker,
        groups: grouped_map.into_values().collect(),
    }
}

/// Absent file IDs and read byte slices extracted from accepted request files.
struct AcceptedFileSlices<'a> {
    /// Joined file IDs that are absent on disk.
    missing_ids: BTreeSet<FileId>,
    /// Joined file IDs mapped to their read source bytes.
    file_bytes: FxHashMap<FileId, FileBytes<'a>>,
}

/// Extracts absent file IDs and read byte slices from accepted request files.
fn partition_accepted_files<'a>(
    accepted: &[RequestFile<'a>],
    admitted_files: &[FileId],
) -> AcceptedFileSlices<'a> {
    let mut missing_ids = BTreeSet::new();
    let mut file_bytes: FxHashMap<FileId, FileBytes<'a>> = FxHashMap::default();
    for (req_file, &joined_id) in accepted.iter().zip(admitted_files.iter()) {
        match req_file {
            RequestFile::Absent { .. } => {
                let _ins = missing_ids.insert(joined_id);
            }
            RequestFile::Read { bytes, .. } => {
                let _prev = file_bytes.insert(joined_id, *bytes);
            }
            RequestFile::Unread { .. } => {}
        }
    }
    AcceptedFileSlices {
        missing_ids,
        file_bytes,
    }
}

/// Collects bound host tables in sorted `HostedNumber` order for repeat and node-reuse memos.
fn collect_hosted_for_memo<S>(
    binding: &ScanBinding,
    hosted: &FxHashMap<ryo_operators::HostedNumber, S::Table>,
) -> Vec<HostedMemoTable<S::Table>>
where
    S: Tables,
{
    let mut out: Vec<HostedMemoTable<S::Table>> = Vec::with_capacity(hosted.len());
    for &source in &binding.hosted {
        if out.iter().any(|item| item.number == source.table) {
            continue;
        }
        if let Some(table) = hosted.get(&source.table) {
            out.push(HostedMemoTable {
                number: source.table,
                table: table.clone(),
            });
        }
    }
    out.sort_by_key(|item| item.number);
    out
}

/// Collects joined frontier tables in sorted `InputNumber` order for repeat memo comparison.
fn collect_carried_for_memo<S>(
    frontiers: &FxHashMap<ryo_operators::InputNumber, S::Table>,
) -> Vec<CarriedMemoTable<S::Table>>
where
    S: Tables,
{
    let mut out: Vec<CarriedMemoTable<S::Table>> = frontiers
        .iter()
        .map(|(&input, table)| CarriedMemoTable {
            input,
            table: table.clone(),
        })
        .collect();
    out.sort_by_key(|item| item.input);
    out
}

/// Numbers inventory, validates admitted paths, binds hosts/frontiers/facts, and validates plan.
///
/// # Errors
///
/// Returns [`FileRefusal`] if path validation, host/frontier/fact binding, or plan verification fails.
#[expect(
    clippy::too_many_arguments,
    reason = "Framing binds inventory, admitted paths, hosts, frontiers, and facts from shard context and request."
)]
pub(crate) fn frame_ready_entry<'a, S, H, Cat, R, L, B, I>(
    ctx: &ShardContext<'_, S, H, Cat, R, L, B, I>,
    entry: &WorkEntry,
    req: &'a CrossFileRequest<'a, H>,
    binding: &ScanBinding,
    cut: &RuleCut,
    population: Option<&CollectedPopulation<S::Packed>>,
    skipped: &[FilePath],
    incomplete: &[IncompleteRead],
    scratch: &mut ShardScratch<S, L>,
) -> Result<FramedEval<'a, S>, FileRefusal>
where
    S: Tables,
    H: HostTables,
    Cat: Catalog,
    R: Run<S>,
    L: Locate + Clone,
    B: RuleBudget,
    I: Instruments,
{
    let num_start = ctx.instruments.enter(CROSS_FILE_JOINED_NUMBER);
    let inv_result = number_inventory(
        req.inputs.inventory,
        &mut scratch.paths,
        &mut scratch.path_ids,
    );
    let inv_count = inv_result.as_ref().map_or(0_usize, Vec::len);
    ctx.instruments.leave(
        num_start,
        &[MeasurementCount {
            name: ROWS_IN,
            value: CountAmount::from(u64::try_from(inv_count).unwrap_or(u64::MAX)),
        }],
    );
    let inv_numbers = inv_result?;

    let accepted: Vec<RequestFile<'a>> = req
        .files
        .iter()
        .filter(|req_file| {
            skipped
                .binary_search_by(|skip| skip.as_ref().cmp(request_file_path(req_file).as_ref()))
                .is_err()
        })
        .cloned()
        .collect();
    let admitted_files = resolve_admitted_paths(&accepted, req.inputs.inventory, &inv_numbers)?;
    let hosted = bind_request_hosts(
        binding,
        req.hosted,
        &mut scratch.buffers,
        &mut scratch.words,
        ctx.instruments,
    )?;
    let frontiers = match cut {
        RuleCut::Split(split_cut) => {
            let file_ids: Vec<FileId> = accepted.iter().map(request_file_id).collect();
            build_joined_frontiers(
                split_cut,
                &file_ids,
                entry.binding,
                entry.request,
                ctx.joined,
                &mut scratch.buffers,
            )?
        }
        RuleCut::FileLocal | RuleCut::ProjectOnly => FxHashMap::default(),
    };

    let setup_start = ctx.instruments.enter(CROSS_FILE_EVALUATE_SETUP);
    let plan = ryo_programs::program_plan(req.programs, entry.rule);
    let emit = bound_emit_for_rule(req.programs, entry.rule);
    let mut carried_nodes = FxHashSet::default();
    if let RuleCut::Split(split_cut) = cut {
        for crossing in &split_cut.crossing {
            let _ins = carried_nodes.insert(PlanNodeId::from(
                u32::try_from(usize::from(crossing.step)).unwrap_or(u32::MAX),
            ));
        }
    }
    let carried_vec: Vec<PlanNodeId> = carried_nodes.iter().copied().collect();
    ryo_operators::run::service::protect(&mut scratch.buffers, &carried_vec);
    validate_closed_plan(plan, emit.node, &carried_nodes, incomplete)?;

    let accepted_slices = partition_accepted_files(&accepted, &admitted_files);
    let inventory_state = if req.inputs.inventory.is_empty() {
        InventoryPresence::Empty
    } else {
        InventoryPresence::NonEmpty
    };
    let bound_facts = bind_request_facts(
        ctx.catalog,
        req.programs,
        entry.rule,
        &admitted_files,
        &accepted_slices.missing_ids,
        inventory_state,
        population,
        &mut scratch.paths,
        &mut scratch.path_ids,
        &mut scratch.words,
        &mut scratch.buffers,
    )?;
    ctx.instruments.leave(setup_start, &[]);

    let carried_for_memo = collect_carried_for_memo::<S>(&frontiers);
    let hosted_for_memo = collect_hosted_for_memo::<S>(binding, &hosted);

    Ok(FramedEval {
        plan,
        emit,
        carried_nodes,
        admitted_files,
        hosted,
        frontiers,
        facts: bound_facts.facts,
        project_for_memo: bound_facts.project_for_memo,
        carried_for_memo,
        hosted_for_memo,
        file_bytes: accepted_slices.file_bytes,
    })
}
