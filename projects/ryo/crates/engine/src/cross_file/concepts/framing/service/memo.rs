//! Pure memo, path-partitioning, and split-crossing preparation helpers for framing.
use super::super::types::CarriedNodeSet;
use super::super::types::FileSourceMap;
use super::super::types::MissingFiles;
use super::super::types::{
    AcceptedFileSlices, CacheAdmission, CarriedInputNode, FactBindInput, FileSource,
    FrameEntryInput, FramedEval, FramedParts, HostBindRequest, RawWorkEntry, ShardTableCache,
    SplitCarried, WorkEntry, WorkGroupKey,
};
use crate::cross_file::concepts::joined::types::InventoryPresence;
use crate::cross_file::concepts::last_reader::types::{RepeatEligibility, WorkScope};
use crate::cross_file::concepts::repeats::types::{CarriedMemoTable, HostedMemoTable};
use crate::cross_file::constants::MAX_SHARD_CACHED_CELLS;
use crate::cross_file::types::{ProjectPopulationSlot, RequestFile};
use crate::scan::types::{RequestPlace, ScanBinding};
use rustc_hash::FxHashMap;
use ryo_language::author::types::{FilePath, SourcePath};
use ryo_operators::prepare::types::{HostedNumber, InputNumber};
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::partition::types::Cut;
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::TableOrdinal;
use ryo_table::{
    table::types::{Count, RowCount},
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use std::collections::BTreeMap;

impl<S> ShardTableCache<S>
where
    S: Tables,
{
    /// Charges `cells` against the shard cache budget if it fits within [`MAX_SHARD_CACHED_CELLS`].
    pub(super) fn try_reserve_cells(&mut self, cells: Count) -> CacheAdmission {
        let Some(next) = usize::from(self.cached_cells).checked_add(usize::from(cells)) else {
            return CacheAdmission::OverBudget;
        };
        if next > MAX_SHARD_CACHED_CELLS {
            return CacheAdmission::OverBudget;
        }
        self.cached_cells = Count::from(next);
        CacheAdmission::Admitted
    }
}

/// Filters out syntax-rejected request files only when `skipped` is non-empty.
pub(super) fn filter_skipped_opt<'r>(
    files: &[RequestFile<'r>],
    skipped: &[FilePath],
) -> Option<Vec<RequestFile<'r>>> {
    if skipped.is_empty() {
        return None;
    }
    Some(
        files
            .iter()
            .filter(|&req_file| {
                skipped
                    .binary_search_by(|skip| skip.as_ref().cmp(SourcePath::from(req_file).as_ref()))
                    .is_err()
            })
            .cloned()
            .collect(),
    )
}

/// Builds a [`HostBindRequest`] for one work entry without borrowing caller locals directly.
pub(super) fn host_bind_request<'a, S, H, O>(
    input: &'a FrameEntryInput<'a, S, H, O>,
    inv_numbers: &'a [FileId],
) -> HostBindRequest<'a, H>
where
    S: Tables,
{
    HostBindRequest {
        request_index: input.entry.request_index,
        binding: input.binding,
        hosted_suppliers: input.req.hosted,
        inv_numbers,
    }
}

/// Extracts absent file IDs and source descriptors from accepted request files.
pub(super) fn partition_accepted_files<'a>(
    accepted: &[RequestFile<'a>],
    admitted_files: &[FileId],
) -> AcceptedFileSlices<'a> {
    let mut missing_ids = MissingFiles::default();
    let mut file_sources = FileSourceMap::default();
    for (req_file, &joined_id) in accepted.iter().zip(admitted_files.iter()) {
        match req_file {
            RequestFile::Absent { .. } => {
                let _ins = missing_ids.0.insert(joined_id);
            }
            RequestFile::Read { bytes, .. } => {
                let _prev = file_sources
                    .0
                    .insert(joined_id, FileSource::Resident(*bytes));
            }
            RequestFile::OnDisk { path, .. } => {
                let _prev = file_sources.0.insert(joined_id, FileSource::OnDisk(*path));
            }
            RequestFile::Unread { .. } => {}
        }
    }
    AcceptedFileSlices {
        missing_ids,
        file_sources,
    }
}

/// Collects bound host tables in sorted `HostedNumber` order for repeat and node-reuse memos.
pub(super) fn collect_hosted_for_memo<T>(
    binding: &ScanBinding,
    hosted: &FxHashMap<HostedNumber, T>,
) -> Vec<HostedMemoTable<T>>
where
    T: Clone,
{
    let mut out: Vec<HostedMemoTable<T>> = Vec::with_capacity(hosted.len());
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
pub(super) fn collect_carried_for_memo<T>(
    frontiers: &FxHashMap<InputNumber, T>,
) -> Vec<CarriedMemoTable<T>>
where
    T: Clone,
{
    let mut out: Vec<CarriedMemoTable<T>> = frontiers
        .iter()
        .map(|(&input, table)| CarriedMemoTable {
            input,
            table: table.clone(),
        })
        .collect();
    out.sort_by_key(|item| item.input);
    out
}

/// Collects carried input-to-node pairs and the carried node set from `split_cut`.
pub(super) fn collect_split_carried(split_cut: &Cut) -> SplitCarried {
    let mut pairs = Vec::with_capacity(split_cut.crossing.len());
    let mut nodes = CarriedNodeSet::default();
    for (cross_idx, crossing) in split_cut.crossing.iter().enumerate() {
        let node = PlanNodeId::from(TableOrdinal::from_index(usize::from(crossing.step)).0);
        let _ins = nodes.0.insert(node);
        pairs.push(CarriedInputNode {
            input: InputNumber::from(cross_idx),
            node,
        });
    }
    SplitCarried { pairs, nodes }
}

/// Bundles pure data parameters needed to bind request facts inside `EvaluateSetup`.
pub(super) fn build_fact_bind_input<'a, S, H, O>(
    input: &'a FrameEntryInput<'a, S, H, O>,
    admitted_files: &'a [FileId],
    missing_ids: &'a MissingFiles,
) -> FactBindInput<'a, S>
where
    S: Tables,
{
    let population_slot = match input.entry.project_slot {
        ProjectPopulationSlot::Active(slot) => Some(slot),
        ProjectPopulationSlot::None | ProjectPopulationSlot::Refused(_) => None,
    };
    FactBindInput {
        programs: input.req.programs,
        rule: input.entry.rule,
        admitted_files,
        missing_ids,
        inventory_state: InventoryPresence::from(input.req.inputs.inventory),
        population_slot,
        population: input.population,
    }
}

/// Assembles [`FramedEval`] once closed-plan validation, frontier seeding, and fact binding complete.
pub(super) fn build_framed_eval<'r, S>(
    parts: FramedParts<'r, S>,
    binding: &ScanBinding,
) -> FramedEval<'r, S>
where
    S: Tables,
{
    let carried_for_memo = collect_carried_for_memo(&parts.frontiers);
    let hosted_for_memo = collect_hosted_for_memo(binding, &parts.hosted);
    FramedEval {
        plan: parts.plan,
        emit: parts.emit,
        carried_nodes: parts.carried_nodes,
        admitted_files: parts.admitted_files,
        hosted: parts.hosted,
        frontiers: parts.frontiers,
        facts: parts.bound_facts.facts,
        project_for_memo: parts.bound_facts.project_for_memo,
        carried_for_memo,
        hosted_for_memo,
        file_sources: parts.file_sources,
    }
}

/// Computes cell budget weight (`rows * max(width, 1)`) for shard table caching.
pub(super) fn table_cell_count(rows: RowCount, width: Count) -> Count {
    Count::from(usize::from(rows).saturating_mul(usize::from(width).max(1_usize)))
}

/// Extracts owned paths from one request's file slice.
pub(super) fn request_paths(files: &[RequestFile<'_>]) -> Vec<FilePath> {
    files
        .iter()
        .map(|req_file| FilePath::from(SourcePath::from(req_file).as_ref().to_owned()))
        .collect()
}

/// Extracts file identifiers from one request's file slice.
pub(super) fn request_file_ids(files: &[RequestFile<'_>]) -> Vec<FileId> {
    files.iter().map(AsRef::as_ref).copied().collect()
}

/// Groups raw request entries by `(load, rule, binding)` after last-reader scope tracking.
pub(super) fn group_work_plan(
    request_places: &[RequestPlace],
    raw_entries: Vec<RawWorkEntry>,
    scopes: &[WorkScope],
    repeat_flags: &[RepeatEligibility],
) -> Vec<Vec<WorkEntry>> {
    let mut grouped_map: BTreeMap<WorkGroupKey, Vec<WorkEntry>> = BTreeMap::new();
    for (idx, raw) in raw_entries.into_iter().enumerate() {
        if let (Some(&request), Some(&scope), Some(&repeat)) = (
            request_places.get(raw.req_index.0),
            scopes.get(idx),
            repeat_flags.get(idx),
        ) {
            let key = WorkGroupKey {
                load: raw.load,
                rule: raw.closed_rule.rule,
                binding: raw.closed_rule.binding,
            };
            grouped_map.entry(key).or_default().push(WorkEntry {
                order: raw.order,
                request_index: raw.req_index,
                request,
                binding: raw.closed_rule.binding,
                rule: raw.closed_rule.rule,
                rows: raw.closed_rule.rows,
                scope,
                repeat,
                project_slot: raw.pop_slot,
            });
        }
    }
    grouped_map.into_values().collect()
}
