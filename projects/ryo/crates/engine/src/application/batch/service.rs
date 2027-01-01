//! Application service orchestrating warm cache, LPT worker scheduling, multi-language extraction, and Stage 2.

use super::constants::{PULL_STREAM_WINDOW_BYTES, PULL_STREAM_WINDOW_FILES, SCREEN_DOMAIN_TAG};
use super::errors::BatchError;
use super::interface::BatchServicePort;
use super::types::{
    BatchCompleteness, BatchCorpusEntry, BatchDiagnosticEntry, BatchFileCount, BatchFileHits,
    BatchFilesSchemaNames, BatchInMemoryReport, BatchInMemoryRequest, BatchMultiReport,
    BatchMultiRequest, BatchPathKey, BatchPoint, BatchPullItem, BatchPullRequest, BatchPullSummary,
    BatchRejectedEntry, BatchRejectedPolicy, BatchRuleOrdinal, BatchSingleCounts,
    BatchStreamReport, BatchStreamRequest, BatchUnifiedSource, BatchWindowLimit,
    CacheSessionHandle, CacheTokenSlot, CollectedMultiWorkers, CollectedSingleWorkers,
    DiskWorkItem, ExtractedRelationKey, MultiAccumData, MultiFileMetaRow, MultiPullData,
    MultiRecordHits, MultiWorkBatch, MultiWorkerRecord, MultiWorkerSummary, PreparedWork,
    RetainedSinglePayload, ScreeningStrategy, SingleAccumData, SingleOpenInput, SinglePullData,
    SingleWorkBatch, SingleWorkSource, SingleWorkerRecord, SingleWorkerSummary, WorkerCacheOrigin,
    WorkerErrorSlot, WorkerProfileState,
};
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    CacheEntryPath, CacheOpenRequest, CacheOpenStatus, CacheProgramDigest,
};
use crate::outbound::scheduler::interface::{SchedulerOutboundPort, WorkerOutput};
use crate::outbound::scheduler::types::{EstimatedBytes, ItemIndex, ScheduleEntry, SchedulePlan};
use instrumentation::{Instruments, PointName};
use ryo_language::{Flag, SyntaxAcceptance};
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::schema::{EvalCell, EvalHit, EvalRow, RelationSet};
use ryo_operators::direct_match::schema::RuleOrdinal;
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

impl WorkerOutput for SingleWorkerSummary {}
impl WorkerOutput for MultiWorkerSummary {}

/// Collaborator environment required by [`BatchService`].
pub(super) trait BatchEnv: Send + Sync {
    type Cache: CacheOutboundPort + Send + Sync;
    type SingleScheduler: SchedulerOutboundPort<SingleWorkBatch, Output = SingleWorkerSummary>
        + Send
        + Sync;
    type MultiScheduler: SchedulerOutboundPort<MultiWorkBatch, Output = MultiWorkerSummary>
        + Send
        + Sync;
    type Compare: CompareServicePort + Send + Sync;
    type Instruments: Instruments + Send + Sync;
}

impl WorkerProfileState {
    fn fold(&mut self, next: Self) {
        if let Self::Detailed(src) = next {
            match self {
                Self::Detailed(acc) => *acc.as_mut() += src.as_ref(),
                Self::Quiet => *self = Self::Detailed(src),
            }
        }
    }
}

impl WorkerErrorSlot {
    fn merge(&mut self, next: Self) {
        if let Self::Failed { index, error } = next
            && !matches!(self, Self::Failed { index: prev, .. } if index.0 >= prev.0)
        {
            *self = Self::Failed { index, error };
        }
    }
}

fn collect_single_workers(
    summaries: Vec<SingleWorkerSummary>,
) -> Result<CollectedSingleWorkers, BatchError> {
    let (mut panicked, mut earliest) = (Flag::Lowered, WorkerErrorSlot::Clear);
    let mut profile = WorkerProfileState::Quiet;
    let mut records = Vec::with_capacity(summaries.iter().map(|s| s.single_records.len()).sum());
    for s in summaries {
        if s.single_panicked == Flag::Raised {
            panicked = Flag::Raised;
        }
        earliest.merge(s.single_error);
        profile.fold(s.single_profile);
        records.extend(s.single_records);
    }
    if panicked == Flag::Raised {
        return Err(BatchError::WorkerPanicked);
    }
    if let WorkerErrorSlot::Failed { error, .. } = earliest {
        return Err(error);
    }
    records.sort_unstable_by_key(|rec| rec.index);
    Ok(CollectedSingleWorkers { records, profile })
}

fn collect_multi_workers(
    summaries: Vec<MultiWorkerSummary>,
) -> Result<CollectedMultiWorkers, BatchError> {
    let (mut panicked, mut earliest) = (Flag::Lowered, WorkerErrorSlot::Clear);
    let mut profile = WorkerProfileState::Quiet;
    let mut records = Vec::with_capacity(summaries.iter().map(|s| s.multi_records.len()).sum());
    for s in summaries {
        if s.multi_panicked == Flag::Raised {
            panicked = Flag::Raised;
        }
        earliest.merge(s.multi_error);
        profile.fold(s.multi_profile);
        records.extend(s.multi_records);
    }
    if panicked == Flag::Raised {
        return Err(BatchError::WorkerPanicked);
    }
    if let WorkerErrorSlot::Failed { error, .. } = earliest {
        return Err(error);
    }
    records.sort_unstable_by_key(|rec| rec.index);
    Ok(CollectedMultiWorkers { records, profile })
}

fn build_files_table(
    records: &[MultiFileMetaRow],
    additional: &[BatchCorpusEntry],
    schema: &BatchFilesSchemaNames,
) -> Result<RelationSet, BatchError> {
    let mut seen: BTreeSet<BatchPathKey<'_>> = BTreeSet::new();
    let mut rows = Vec::with_capacity(records.len().saturating_add(additional.len()));
    let live = records.iter().map(|r| {
        (
            r.path.0.as_str(),
            r.line_count.0,
            r.byte_len.0,
            r.acceptance,
        )
    });
    let extra = additional.iter().map(|e| {
        (
            e.corpus_path.0.as_str(),
            e.line_count.0,
            e.byte_len.0,
            SyntaxAcceptance::Accepted,
        )
    });
    for (path, lines, bytes, acc) in live.chain(extra) {
        if !seen.insert(BatchPathKey(path)) {
            return Err(BatchError::DuplicateFilePath);
        }
        if acc != SyntaxAcceptance::Rejected {
            let len = i64::try_from(bytes).map_err(|_| BatchError::EncodingOverflow)?;
            let ln = i64::try_from(lines).map_err(|_| BatchError::EncodingOverflow)?;
            rows.push(EvalRow {
                cells: Box::from([
                    EvalCell::File(Box::from(path)),
                    EvalCell::Number(ln),
                    EvalCell::Number(len),
                ]),
            });
        }
    }
    Ok(RelationSet {
        name: schema.files_relation.0.clone(),
        columns: Box::from([
            schema.files_path_col.0.clone(),
            schema.files_lines_col.0.clone(),
            schema.files_bytes_col.0.clone(),
        ]),
        rows,
    })
}

fn merge_relation_tables(
    tables: Vec<RelationSet>,
    files_table: RelationSet,
    reserved: BatchPathKey<'_>,
) -> Result<Vec<RelationSet>, BatchError> {
    let mut merged: BTreeMap<ExtractedRelationKey, RelationSet> = BTreeMap::new();
    for table in tables {
        let name = table.name.as_ref();
        if name == reserved.0 {
            return Err(BatchError::ReservedRelationName);
        }
        let key = ExtractedRelationKey(Box::from(name));
        match merged.get_mut(&key) {
            Some(existing) if existing.columns != table.columns => {
                return Err(BatchError::DuplicateRelationName);
            }
            Some(existing) => existing.rows.extend(table.rows),
            None => drop(merged.insert(key, table)),
        }
    }
    let mut all: Vec<RelationSet> = merged.into_values().collect();
    all.push(files_table);
    Ok(all)
}

fn finalize_compare_hits(
    mut hits: Vec<EvalHit>,
    ordinals: &[BatchRuleOrdinal],
) -> Result<Vec<EvalHit>, BatchError> {
    for hit in &mut hits {
        let &mapped = ordinals
            .get(hit.rule.0)
            .ok_or(BatchError::EncodingOverflow)?;
        hit.rule = RuleOrdinal(mapped.0);
    }
    hits.sort_unstable();
    hits.dedup();
    Ok(hits)
}

fn window_take_count(
    schedule: &VecDeque<ScheduleEntry>,
    limit: BatchWindowLimit,
) -> BatchFileCount {
    if matches!(limit, BatchWindowLimit::Unbounded) {
        return BatchFileCount(schedule.len());
    }
    let mut taken = 0_usize;
    let mut acc_bytes = EstimatedBytes(0_u64);
    for entry in schedule.iter().take(PULL_STREAM_WINDOW_FILES) {
        let next_bytes = acc_bytes.0.saturating_add(entry.estimated_bytes.0);
        if taken > 0_usize && next_bytes > PULL_STREAM_WINDOW_BYTES {
            break;
        }
        acc_bytes = EstimatedBytes(next_bytes);
        taken += 1_usize;
    }
    BatchFileCount(taken)
}

impl SingleAccumData {
    fn push(&mut self, rec: SingleWorkerRecord) -> BatchFileHits {
        match rec.origin {
            WorkerCacheOrigin::Live => self.live_indices.push(rec.index),
            WorkerCacheOrigin::Replayed => self.replayed_indices.push(rec.index),
        }
        if rec.readable == Flag::Lowered {
            self.unreadable_indices.push(rec.index);
        }
        let (direct_hits, diag_spans) = match rec.payload {
            RetainedSinglePayload::Collected { hits, diagnostics } => (hits, diagnostics),
            RetainedSinglePayload::Streamed => (Vec::new(), Vec::new()),
        };
        if !diag_spans.is_empty() {
            self.diagnostics.push(BatchDiagnosticEntry {
                diag_index: rec.index,
                diag_path: rec.path.clone(),
                diag_spans: diag_spans.iter().copied().collect(),
            });
        }
        if rec.acceptance == SyntaxAcceptance::Rejected {
            if rec.origin == WorkerCacheOrigin::Live {
                self.rejected_live = BatchFileCount(self.rejected_live.0.saturating_add(1_usize));
            }
            self.rejected.push(BatchRejectedEntry {
                rejected_index: rec.index,
                rejected_path: rec.path.clone(),
                rejected_spans: diag_spans,
            });
        }
        BatchFileHits {
            entry_index: rec.index,
            entry_path: rec.path,
            direct_hits,
        }
    }

    fn take_summary(
        &mut self,
        cache_status: CacheOpenStatus,
        profile: WorkerProfileState,
    ) -> BatchPullSummary {
        let counts = BatchSingleCounts {
            executed_live: BatchFileCount(self.live_indices.len()),
            replayed_cache: BatchFileCount(self.replayed_indices.len()),
            rejected_total: BatchFileCount(self.rejected.len()),
            rejected_live: self.rejected_live,
        };
        BatchPullSummary {
            rejected: std::mem::take(&mut self.rejected),
            diagnostics: std::mem::take(&mut self.diagnostics),
            live_indices: std::mem::take(&mut self.live_indices),
            replayed_indices: std::mem::take(&mut self.replayed_indices),
            unreadable_indices: std::mem::take(&mut self.unreadable_indices),
            completeness: BatchCompleteness::Complete,
            counts,
            cache_status,
            profile,
        }
    }
}

impl MultiAccumData {
    fn push(&mut self, rec: MultiWorkerRecord) -> Result<MultiRecordHits, BatchError> {
        self.live_indices.push(rec.index);
        if rec.readable == Flag::Lowered {
            self.unreadable_indices.push(rec.index);
        }
        self.file_meta.push(MultiFileMetaRow {
            path: rec.path.clone(),
            line_count: rec.line_count,
            byte_len: rec.byte_len,
            acceptance: rec.acceptance,
        });
        if rec.acceptance == SyntaxAcceptance::Rejected {
            if self.rejected_policy == BatchRejectedPolicy::FailComparison {
                return Err(BatchError::IncompleteStageOne);
            }
            self.rejected.push(BatchRejectedEntry {
                rejected_index: rec.index,
                rejected_path: rec.path.clone(),
                rejected_spans: rec.rejected_diagnostics,
            });
        } else {
            rec.extracted_rows.into_iter().for_each(|tagged| {
                if let Some(bucket) = self.rows_by_slot.get_mut(tagged.slot_index.0) {
                    bucket.push(tagged.row);
                }
            });
        }
        Ok(match rec.payload {
            RetainedSinglePayload::Collected { hits, diagnostics } => {
                if !diagnostics.is_empty() {
                    self.diagnostics.push(BatchDiagnosticEntry {
                        diag_index: rec.index,
                        diag_path: rec.path.clone(),
                        diag_spans: diagnostics,
                    });
                }
                MultiRecordHits::Collected(BatchFileHits {
                    entry_index: rec.index,
                    entry_path: rec.path,
                    direct_hits: hits,
                })
            }
            RetainedSinglePayload::Streamed => MultiRecordHits::Streamed,
        })
    }

    fn take_summary(&mut self, profile: WorkerProfileState) -> BatchPullSummary {
        let completeness = if self.rejected.is_empty() {
            BatchCompleteness::Complete
        } else {
            BatchCompleteness::PartialExcludedRejected {
                excluded_count: BatchFileCount(self.rejected.len()),
            }
        };
        let counts = BatchSingleCounts {
            executed_live: BatchFileCount(self.live_indices.len()),
            replayed_cache: BatchFileCount(0_usize),
            rejected_total: BatchFileCount(self.rejected.len()),
            rejected_live: BatchFileCount(self.rejected.len()),
        };
        BatchPullSummary {
            rejected: std::mem::take(&mut self.rejected),
            diagnostics: std::mem::take(&mut self.diagnostics),
            live_indices: std::mem::take(&mut self.live_indices),
            replayed_indices: Vec::new(),
            unreadable_indices: std::mem::take(&mut self.unreadable_indices),
            completeness,
            counts,
            cache_status: CacheOpenStatus::Disabled,
            profile,
        }
    }
}

enum PullCursorMode<'a, E: BatchEnv> {
    Single {
        cache: &'a E::Cache,
        scheduler: &'a E::SingleScheduler,
        data: Box<SinglePullData>,
    },
    Multi {
        scheduler: &'a E::MultiScheduler,
        compare_svc: &'a E::Compare,
        data: Box<MultiPullData>,
    },
    Finished,
}

struct BatchPullStream<'a, E: BatchEnv> {
    mode: PullCursorMode<'a, E>,
}

impl<E: BatchEnv> Drop for BatchPullStream<'_, E> {
    fn drop(&mut self) {
        if let PullCursorMode::Single { cache, data, .. } = &mut self.mode
            && let CacheTokenSlot::Open(token) = data.open_token
        {
            data.open_token = CacheTokenSlot::Closed;
            cache.discard_batch(token);
        }
    }
}

impl<E: BatchEnv> BatchPullStream<'_, E> {
    fn next_step(&mut self) -> Result<BatchPullItem, BatchError> {
        match &mut self.mode {
            PullCursorMode::Finished => Err(BatchError::EmptyFiles),
            PullCursorMode::Single {
                cache,
                scheduler,
                data,
            } => {
                let take = window_take_count(&data.schedule, data.window).0;
                if take == 0_usize {
                    if let CacheTokenSlot::Open(token) = data.open_token {
                        data.open_token = CacheTokenSlot::Closed;
                        cache.flush_batch(token)?;
                    }
                    let prof = std::mem::replace(&mut data.profile, WorkerProfileState::Quiet);
                    return Ok(BatchPullItem::Done {
                        compare_hits: Vec::new(),
                        summary: Box::new(data.acc.take_summary(data.cache_status, prof)),
                    });
                }
                let entries = data.schedule.drain(..take).collect();
                let summaries = scheduler.run_batch(SchedulePlan { entries }, &data.batch).0;
                let collected = collect_single_workers(summaries)?;
                data.profile.fold(collected.profile);
                let hits = collected
                    .records
                    .into_iter()
                    .map(|rec| data.acc.push(rec))
                    .collect();
                Ok(BatchPullItem::Window(hits))
            }
            PullCursorMode::Multi {
                scheduler,
                compare_svc,
                data,
            } => {
                let take = window_take_count(&data.schedule, data.window).0;
                if take == 0_usize {
                    let files_table = build_files_table(
                        &data.acc.file_meta,
                        &data.additional_files,
                        &data.files_schema,
                    )?;
                    let mut extracted = Vec::new();
                    let rows_by_slot = std::mem::take(&mut data.acc.rows_by_slot);
                    for (slot, rows) in data.work.languages.iter().zip(rows_by_slot) {
                        if slot.has_extract == Flag::Raised {
                            extracted
                                .extend(compare_svc.build_relation_sets(&slot.extract, &rows)?.0);
                        }
                    }
                    let all_tables = merge_relation_tables(
                        extracted,
                        files_table,
                        BatchPathKey(data.files_schema.files_relation.0.as_ref()),
                    )?;
                    let compare_clauses = compare_svc.clause_count(&data.compare).0;
                    let raw_hits = if compare_clauses == 0_usize {
                        Vec::new()
                    } else {
                        compare_svc.execute(&data.compare, &all_tables)?.0
                    };
                    let compare_hits =
                        finalize_compare_hits(raw_hits, &data.compare_rule_ordinals)?;
                    let prof = std::mem::replace(&mut data.profile, WorkerProfileState::Quiet);
                    return Ok(BatchPullItem::Done {
                        compare_hits,
                        summary: Box::new(data.acc.take_summary(prof)),
                    });
                }
                let entries = data.schedule.drain(..take).collect();
                let summaries = scheduler.run_batch(SchedulePlan { entries }, &data.work).0;
                let collected = collect_multi_workers(summaries)?;
                data.profile.fold(collected.profile);
                let mut hits = Vec::with_capacity(collected.records.len());
                for rec in collected.records {
                    if let MultiRecordHits::Collected(fh) = data.acc.push(rec)? {
                        hits.push(fh);
                    }
                }
                Ok(BatchPullItem::Window(hits))
            }
        }
    }

    fn drain_single(mut self) -> Result<BatchInMemoryReport, BatchError> {
        let BatchPullItem::Window(file_hits) = self.next().ok_or(BatchError::EmptyFiles)?? else {
            return Err(BatchError::EmptyFiles);
        };
        let BatchPullItem::Done { summary: d, .. } =
            self.next().ok_or(BatchError::EmptyFiles)??
        else {
            return Err(BatchError::EmptyFiles);
        };
        Ok(BatchInMemoryReport {
            file_hits,
            rejected: d.rejected,
            diagnostics: d.diagnostics,
            live_indices: d.live_indices,
            replayed_indices: d.replayed_indices,
            unreadable_indices: d.unreadable_indices,
            counts: d.counts,
            cache_status: d.cache_status,
            profile: d.profile,
        })
    }

    fn drain_multi(mut self) -> Result<BatchMultiReport, BatchError> {
        let mut file_hits = Vec::new();
        for item in &mut self {
            match item? {
                BatchPullItem::Window(hits) => file_hits = hits,
                BatchPullItem::Done {
                    compare_hits,
                    summary: s,
                } => {
                    return Ok(BatchMultiReport {
                        file_hits,
                        rejected: s.rejected,
                        diagnostics: s.diagnostics,
                        live_indices: s.live_indices,
                        unreadable_indices: s.unreadable_indices,
                        compare_hits,
                        completeness: s.completeness,
                        counts: s.counts,
                        profile: s.profile,
                    });
                }
            }
        }
        Err(BatchError::EmptyFiles)
    }
}

impl<E: BatchEnv> Iterator for BatchPullStream<'_, E> {
    type Item = Result<BatchPullItem, BatchError>;

    fn next(&mut self) -> Option<Self::Item> {
        if matches!(self.mode, PullCursorMode::Finished) {
            return None;
        }
        let step = self.next_step();
        if step.is_err()
            && let PullCursorMode::Single { cache, data, .. } = &mut self.mode
            && let CacheTokenSlot::Open(token) = data.open_token
        {
            data.open_token = CacheTokenSlot::Closed;
            cache.discard_batch(token);
        }
        if matches!(&step, Err(_) | Ok(BatchPullItem::Done { .. })) {
            self.mode = PullCursorMode::Finished;
        }
        Some(step)
    }
}

/// Application service executing single-file, streaming, and unified multi-language batches.
pub(super) struct BatchService<E: BatchEnv> {
    cache: E::Cache,
    single_scheduler: E::SingleScheduler,
    multi_scheduler: E::MultiScheduler,
    compare: E::Compare,
    instruments: E::Instruments,
}

impl<E: BatchEnv> BatchService<E> {
    pub(super) const fn new(
        cache: E::Cache,
        single_scheduler: E::SingleScheduler,
        multi_scheduler: E::MultiScheduler,
        compare: E::Compare,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            cache,
            single_scheduler,
            multi_scheduler,
            compare,
            instruments,
        }
    }

    fn prepare_unified_source(
        &self,
        source: BatchUnifiedSource,
    ) -> Result<PreparedWork, BatchError> {
        let mut seen: BTreeSet<BatchPathKey<'_>> = BTreeSet::new();
        match source {
            BatchUnifiedSource::InMemory(entries) => {
                let mut schedule = Vec::with_capacity(entries.len());
                for (idx, e) in entries.iter().enumerate() {
                    if !seen.insert(BatchPathKey(e.entry_path.0.as_str())) {
                        return Err(BatchError::DuplicateFilePath);
                    }
                    let len = u64::try_from(e.entry_bytes.0.len())
                        .map_err(|_| BatchError::EncodingOverflow)?;
                    schedule.push(ScheduleEntry {
                        index: ItemIndex(idx),
                        estimated_bytes: EstimatedBytes(len),
                    });
                }
                Ok(PreparedWork {
                    schedule,
                    source: SingleWorkSource::InMemory(entries),
                })
            }
            BatchUnifiedSource::Disk { root, entries } => {
                let mut schedule = Vec::with_capacity(entries.len());
                for (idx, item) in entries.iter().enumerate() {
                    let (path_str, est) = match item {
                        DiskWorkItem::OnDisk { path, .. } => (
                            path.0.as_str(),
                            self.cache
                                .stat_disk_bytes(&root, &CacheEntryPath(Arc::from(path.0.as_str())))
                                .0,
                        ),
                        DiskWorkItem::Override(e) => (
                            e.entry_path.0.as_str(),
                            u64::try_from(e.entry_bytes.0.len())
                                .map_err(|_| BatchError::EncodingOverflow)?,
                        ),
                    };
                    if !seen.insert(BatchPathKey(path_str)) {
                        return Err(BatchError::DuplicateFilePath);
                    }
                    schedule.push(ScheduleEntry {
                        index: ItemIndex(idx),
                        estimated_bytes: EstimatedBytes(est),
                    });
                }
                Ok(PreparedWork {
                    schedule,
                    source: SingleWorkSource::Disk { root, entries },
                })
            }
            BatchUnifiedSource::Stream(entries) => {
                let mut schedule = Vec::with_capacity(entries.len());
                for (idx, e) in entries.iter().enumerate() {
                    if !seen.insert(BatchPathKey(e.stream_path.0.as_str())) {
                        return Err(BatchError::DuplicateFilePath);
                    }
                    schedule.push(ScheduleEntry {
                        index: ItemIndex(idx),
                        estimated_bytes: EstimatedBytes(e.estimated_len.0),
                    });
                }
                let paths = entries.into_iter().map(|e| e.stream_path).collect();
                Ok(PreparedWork {
                    schedule,
                    source: SingleWorkSource::Stream(paths),
                })
            }
        }
    }

    fn open_single_stream(
        &self,
        open: SingleOpenInput,
        window: BatchWindowLimit,
    ) -> Result<BatchPullStream<'_, E>, BatchError> {
        let prepared = self.prepare_unified_source(open.source)?;
        if prepared.schedule.is_empty() {
            return Err(BatchError::EmptyFiles);
        }
        let tag: u8 = match open.screening {
            ScreeningStrategy::Screened => 0_u8,
            ScreeningStrategy::Diagnosed => 1_u8,
        };
        let mut hasher = Sha256::new();
        hasher.update(SCREEN_DOMAIN_TAG);
        hasher.update(open.digest.0);
        hasher.update([tag]);
        let fingerprint = CacheProgramDigest(hasher.finalize().into());
        let opened =
            self.instruments
                .measure(PointName::from(BatchPoint::WarmCacheLoad), || {
                    self.cache
                        .open_batch(CacheOpenRequest {
                            fingerprint,
                            domain: open.domain,
                        })
                        .map_err(BatchError::from)
                })?;
        let cache_session = if opened.active == Flag::Raised {
            CacheSessionHandle::Active(opened.token)
        } else {
            CacheSessionHandle::Disabled
        };
        Ok(BatchPullStream {
            mode: PullCursorMode::Single {
                cache: &self.cache,
                scheduler: &self.single_scheduler,
                data: Box::new(SinglePullData {
                    batch: SingleWorkBatch {
                        program: open.program,
                        source: prepared.source,
                        cache_session,
                        screening: open.screening,
                        capture: open.capture,
                    },
                    schedule: VecDeque::from(prepared.schedule),
                    window,
                    acc: SingleAccumData {
                        rejected: Vec::new(),
                        diagnostics: Vec::new(),
                        live_indices: Vec::new(),
                        replayed_indices: Vec::new(),
                        unreadable_indices: Vec::new(),
                        rejected_live: BatchFileCount(0_usize),
                    },
                    profile: WorkerProfileState::Quiet,
                    cache_status: opened.status,
                    open_token: CacheTokenSlot::Open(opened.token),
                }),
            },
        })
    }

    fn open_multi_stream(
        &self,
        req: BatchMultiRequest,
        window: BatchWindowLimit,
    ) -> Result<BatchPullStream<'_, E>, BatchError> {
        let prepared = self.prepare_unified_source(req.source)?;
        if prepared.schedule.is_empty() && req.additional_files.is_empty() {
            return Err(BatchError::EmptyFiles);
        }
        let slot_count = req.languages.len();
        Ok(BatchPullStream {
            mode: PullCursorMode::Multi {
                scheduler: &self.multi_scheduler,
                compare_svc: &self.compare,
                data: Box::new(MultiPullData {
                    work: MultiWorkBatch {
                        languages: req.languages,
                        source: prepared.source,
                        screening: req.screening,
                        multi_capture: req.capture,
                    },
                    schedule: VecDeque::from(prepared.schedule),
                    window,
                    acc: MultiAccumData {
                        rejected: Vec::new(),
                        diagnostics: Vec::new(),
                        live_indices: Vec::new(),
                        unreadable_indices: Vec::new(),
                        rows_by_slot: (0_usize..slot_count).map(|_| Vec::new()).collect(),
                        file_meta: Vec::new(),
                        rejected_policy: req.rejected_policy,
                    },
                    profile: WorkerProfileState::Quiet,
                    compare: req.compare,
                    compare_rule_ordinals: req.compare_rule_ordinals,
                    files_schema: req.files_schema,
                    additional_files: req.additional_files,
                }),
            },
        })
    }
}

impl<E: BatchEnv> BatchServicePort for BatchService<E> {
    fn run_in_memory(&self, r: BatchInMemoryRequest) -> Result<BatchInMemoryReport, BatchError> {
        self.instruments
            .measure(PointName::from(BatchPoint::RunSingle), || {
                self.open_single_stream(SingleOpenInput::from(r), BatchWindowLimit::Unbounded)?
                    .drain_single()
            })
    }

    fn run_stream(&self, r: BatchStreamRequest) -> Result<BatchStreamReport, BatchError> {
        self.instruments
            .measure(PointName::from(BatchPoint::RunSingle), || {
                self.open_single_stream(SingleOpenInput::from(r), BatchWindowLimit::Unbounded)?
                    .drain_single()
                    .map(BatchStreamReport::from)
            })
    }

    fn run_multi(&self, request: BatchMultiRequest) -> Result<BatchMultiReport, BatchError> {
        self.instruments
            .measure(PointName::from(BatchPoint::RunMulti), || {
                self.open_multi_stream(request, BatchWindowLimit::Unbounded)?
                    .drain_multi()
            })
    }

    fn open_pull_stream(
        &self,
        request: BatchPullRequest,
    ) -> Result<impl Iterator<Item = Result<BatchPullItem, BatchError>> + '_, BatchError> {
        match request {
            BatchPullRequest::Single(r) => {
                self.open_single_stream(SingleOpenInput::from(*r), BatchWindowLimit::Bounded)
            }
            BatchPullRequest::Multi(r) => self.open_multi_stream(*r, BatchWindowLimit::Bounded),
        }
    }
}
