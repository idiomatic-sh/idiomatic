//! Application service orchestrating warm cache, LPT worker scheduling, hosted validation, and Stage 2.

use super::constants::SCREEN_DOMAIN_TAG;
use super::errors::BatchError;
use super::interface::BatchServicePort;
use super::types::{
    BatchClauseCount, BatchCompleteness, BatchCorpusEntry, BatchDiagnosticEntry, BatchDigest,
    BatchExpectedHosted, BatchExtractedRows, BatchFileCount, BatchFileHits, BatchFileIndex,
    BatchFilesSchemaNames, BatchHostedNullability, BatchInMemoryEntry, BatchInMemoryReport,
    BatchInMemoryRequest, BatchMultiCounts, BatchMultiReport, BatchMultiRequest, BatchPoint,
    BatchRejectedEntry, BatchRejectedPolicy, BatchRuleOrdinal, BatchSingleCounts,
    BatchStreamReport, BatchStreamRequest, CacheSessionHandle, MultiWorkBatch, MultiWorkerRecord,
    MultiWorkerSummary, ProfileCapture, RetainedSinglePayload, ScreeningStrategy, SingleWorkBatch,
    SingleWorkSource, SingleWorkerRecord, SingleWorkerSummary, WorkerCacheOrigin, WorkerErrorSlot,
    WorkerProfileState,
};
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    CacheDomainBounds, CacheOpenRequest, CacheOpenStatus, CacheProgramDigest,
};
use crate::outbound::scheduler::interface::{SchedulerOutboundPort, WorkerOutput};
use crate::outbound::scheduler::types::{EstimatedBytes, ItemIndex, ScheduleEntry, SchedulePlan};
use instrumentation::{Instruments, PointName};
use ryo_language::{Flag, SyntaxAcceptance};
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::schema::{CompareCell, CompareRow, ExtractedRow, RelationSet};
use ryo_operators::direct_match::schema::{DirectProgram, ExecutionProfile, RuleOrdinal};
use ryo_plan::compare_plan::types::CompareCellType;
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};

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

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct TextKey<'a>(&'a str);

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct HostedRelationKey(Box<str>);

#[derive(Clone, Copy, PartialEq, Eq)]
struct AcceptedByteLen(u64);

struct ProfileMerger {
    state: WorkerProfileState,
}

impl ProfileMerger {
    fn fold(&mut self, next: WorkerProfileState) {
        let WorkerProfileState::Detailed(src) = next else {
            return;
        };
        if let WorkerProfileState::Detailed(acc) = &mut self.state {
            *acc.as_mut() += src.as_ref();
        } else {
            self.state = WorkerProfileState::Detailed(src);
        }
    }
}

struct CollectedMultiWorkers {
    records: Vec<MultiWorkerRecord>,
    profile: WorkerProfileState,
}

struct CorpusRelationContext<'a> {
    files_table: RelationSet,
    accepted_lens: BTreeMap<TextKey<'a>, AcceptedByteLen>,
    rejected_paths: BTreeSet<TextKey<'a>>,
}

fn screen_partitioned_digest(
    fingerprint: BatchDigest,
    screening: ScreeningStrategy,
) -> CacheProgramDigest {
    let tag: u8 = match screening {
        ScreeningStrategy::Screened => 0_u8,
        ScreeningStrategy::Diagnosed => 1_u8,
    };
    let mut hasher = Sha256::new();
    hasher.update(SCREEN_DOMAIN_TAG);
    hasher.update(fingerprint.0);
    hasher.update([tag]);
    CacheProgramDigest(hasher.finalize().into())
}

fn collect_multi_workers(
    summaries: Vec<MultiWorkerSummary>,
    capture: ProfileCapture,
) -> Result<CollectedMultiWorkers, BatchError> {
    let mut panicked = Flag::Lowered;
    let mut earliest = WorkerErrorSlot::Clear;
    let mut merger = ProfileMerger {
        state: match capture {
            ProfileCapture::Quiet => WorkerProfileState::Quiet,
            ProfileCapture::Detailed => {
                WorkerProfileState::Detailed(Box::new(ExecutionProfile::empty()))
            }
        },
    };
    let mut records = Vec::with_capacity(summaries.iter().map(|s| s.multi_records.len()).sum());
    for s in summaries {
        if s.multi_panicked == Flag::Raised {
            panicked = Flag::Raised;
        }
        if let WorkerErrorSlot::Failed { index, error } = s.multi_error
            && !matches!(&earliest, WorkerErrorSlot::Failed { index: prev, .. } if index.0 >= prev.0)
        {
            earliest = WorkerErrorSlot::Failed { index, error };
        }
        merger.fold(s.multi_profile);
        records.extend(s.multi_records);
    }
    if panicked == Flag::Raised {
        return Err(BatchError::WorkerPanicked);
    }
    if let WorkerErrorSlot::Failed { error, .. } = earliest {
        return Err(error);
    }
    records.sort_unstable_by_key(|rec| rec.index);
    Ok(CollectedMultiWorkers {
        records,
        profile: merger.state,
    })
}

fn build_corpus_context<'a>(
    entries: &'a [BatchInMemoryEntry],
    records: &[MultiWorkerRecord],
    additional: &'a [BatchCorpusEntry],
    files_schema: &BatchFilesSchemaNames,
) -> Result<CorpusRelationContext<'a>, BatchError> {
    let mut rejected_paths: BTreeSet<TextKey<'a>> = BTreeSet::new();
    let mut accepted_lens: BTreeMap<TextKey<'a>, AcceptedByteLen> = BTreeMap::new();
    let mut rows = Vec::with_capacity(entries.len().saturating_add(additional.len()));
    for record in records {
        let entry = entries
            .get(record.index.0)
            .ok_or(BatchError::LoaderFailed)?;
        let path_str = entry.entry_path.0.as_str();
        let key = TextKey(path_str);
        if rejected_paths.contains(&key) || accepted_lens.contains_key(&key) {
            return Err(BatchError::DuplicateFilePath);
        }
        if record.acceptance == SyntaxAcceptance::Rejected {
            if !rejected_paths.insert(key) {
                return Err(BatchError::DuplicateFilePath);
            }
            continue;
        }
        let raw = &entry.entry_bytes.0;
        let len_u64 = u64::try_from(raw.len()).map_err(|_| BatchError::EncodingOverflow)?;
        let len_i64 = i64::try_from(raw.len()).map_err(|_| BatchError::EncodingOverflow)?;
        let nl = raw.iter().filter(|&&b| b == b'\n').count();
        let lines = match raw.last() {
            None => 0_usize,
            Some(&b'\n') => nl,
            Some(_) => nl
                .checked_add(1_usize)
                .ok_or(BatchError::EncodingOverflow)?,
        };
        let lines_i64 = i64::try_from(lines).map_err(|_| BatchError::EncodingOverflow)?;
        if accepted_lens
            .insert(key, AcceptedByteLen(len_u64))
            .is_some()
        {
            return Err(BatchError::DuplicateFilePath);
        }
        rows.push(CompareRow {
            cells: Box::from([
                CompareCell::File(Box::from(path_str)),
                CompareCell::Number(lines_i64),
                CompareCell::Number(len_i64),
            ]),
        });
    }
    for extra in additional {
        let path_str = extra.corpus_path.0.as_str();
        let key = TextKey(path_str);
        let len_u64 = u64::try_from(extra.byte_len.0).map_err(|_| BatchError::EncodingOverflow)?;
        let len_i64 = i64::try_from(extra.byte_len.0).map_err(|_| BatchError::EncodingOverflow)?;
        let lines_i64 =
            i64::try_from(extra.line_count.0).map_err(|_| BatchError::EncodingOverflow)?;
        if rejected_paths.contains(&key)
            || accepted_lens
                .insert(key, AcceptedByteLen(len_u64))
                .is_some()
        {
            return Err(BatchError::DuplicateFilePath);
        }
        rows.push(CompareRow {
            cells: Box::from([
                CompareCell::File(Box::from(path_str)),
                CompareCell::Number(lines_i64),
                CompareCell::Number(len_i64),
            ]),
        });
    }
    let files_table = RelationSet {
        name: files_schema.files_relation.0.clone(),
        columns: Box::from([
            files_schema.files_path_col.0.clone(),
            files_schema.files_lines_col.0.clone(),
            files_schema.files_bytes_col.0.clone(),
        ]),
        rows,
    };
    Ok(CorpusRelationContext {
        files_table,
        accepted_lens,
        rejected_paths,
    })
}

fn validate_hosted_row(
    row: &CompareRow,
    spec: &BatchExpectedHosted,
    corpus: &CorpusRelationContext<'_>,
) -> Result<Flag, BatchError> {
    if row.cells.len() != spec.rel_columns.len() {
        return Err(BatchError::InvalidHostedRelation);
    }
    let mut rejected = Flag::Lowered;
    for (cell, col) in row.cells.iter().zip(spec.rel_columns.iter()) {
        match cell {
            CompareCell::Absent if col.col_nullability == BatchHostedNullability::NonNull => {
                return Err(BatchError::HostedSchemaMismatch);
            }
            CompareCell::Text(_) if col.col_type != CompareCellType::Text => {
                return Err(BatchError::HostedSchemaMismatch);
            }
            CompareCell::Number(_) if col.col_type != CompareCellType::Number => {
                return Err(BatchError::HostedSchemaMismatch);
            }
            CompareCell::File(path) => {
                if col.col_type != CompareCellType::File || path.trim().is_empty() {
                    return Err(BatchError::HostedSchemaMismatch);
                }
                if corpus.rejected_paths.contains(&TextKey(path.as_ref())) {
                    rejected = Flag::Raised;
                }
            }
            CompareCell::Span { file, start, end } => {
                if col.col_type != CompareCellType::Span
                    || file.trim().is_empty()
                    || start.0 > end.0
                {
                    return Err(BatchError::HostedSchemaMismatch);
                }
                if corpus.rejected_paths.contains(&TextKey(file.as_ref())) {
                    rejected = Flag::Raised;
                } else if let Some(limit) = corpus.accepted_lens.get(&TextKey(file.as_ref())) {
                    if u64::from(end.0) > limit.0 {
                        return Err(BatchError::HostedSchemaMismatch);
                    }
                } else {
                    return Err(BatchError::HostedSchemaMismatch);
                }
            }
            CompareCell::Absent | CompareCell::Text(_) | CompareCell::Number(_) => {}
        }
    }
    Ok(if rejected == Flag::Raised {
        Flag::Lowered
    } else {
        Flag::Raised
    })
}

fn validate_hosted_tables(
    hosted_tables: Vec<RelationSet>,
    expected_hosted: &[BatchExpectedHosted],
    extracted_names: &BTreeSet<TextKey<'_>>,
    corpus: &CorpusRelationContext<'_>,
    reserved_relation: TextKey<'_>,
) -> Result<Vec<RelationSet>, BatchError> {
    let expected_map: BTreeMap<TextKey<'_>, &BatchExpectedHosted> = expected_hosted
        .iter()
        .map(|spec| (TextKey(spec.rel_name.0.as_ref()), spec))
        .collect();
    let mut seen_hosted: BTreeSet<HostedRelationKey> = BTreeSet::new();
    let validated: Result<Vec<RelationSet>, BatchError> = hosted_tables
        .into_iter()
        .map(|table| {
            let name_ref = table.name.as_ref();
            if name_ref == reserved_relation.0 {
                return Err(BatchError::ReservedRelationName);
            }
            if extracted_names.get(&TextKey(name_ref)).is_some()
                || !seen_hosted.insert(HostedRelationKey(Box::from(name_ref)))
            {
                return Err(BatchError::DuplicateRelationName);
            }
            let Some(&spec) = expected_map.get(&TextKey(name_ref)) else {
                return Err(BatchError::HostedSchemaMismatch);
            };
            if table.columns.len() != spec.rel_columns.len() {
                return Err(BatchError::HostedSchemaMismatch);
            }
            let mut seen_cols: BTreeSet<TextKey<'_>> = BTreeSet::new();
            for (actual, expected) in table.columns.iter().zip(spec.rel_columns.iter()) {
                if actual.trim().is_empty() || !seen_cols.insert(TextKey(actual.as_ref())) {
                    return Err(BatchError::InvalidHostedRelation);
                }
                if actual.as_ref() != expected.col_name.0.as_ref() {
                    return Err(BatchError::HostedSchemaMismatch);
                }
            }
            let kept_rows: Result<Vec<CompareRow>, BatchError> = table
                .rows
                .into_iter()
                .filter_map(|row| match validate_hosted_row(&row, spec, corpus) {
                    Ok(Flag::Raised) => Some(Ok(row)),
                    Ok(Flag::Lowered) => None,
                    Err(err) => Some(Err(err)),
                })
                .collect();
            Ok(RelationSet {
                name: table.name,
                columns: table.columns,
                rows: kept_rows?,
            })
        })
        .collect();
    let validated = validated?;
    if validated.len() != expected_map.len() {
        return Err(BatchError::HostedSchemaMismatch);
    }
    Ok(validated)
}

fn assemble_in_memory_report(
    records: Vec<SingleWorkerRecord>,
    cache_status: CacheOpenStatus,
    profile: WorkerProfileState,
) -> BatchInMemoryReport {
    let live_indices: Vec<BatchFileIndex> = records
        .iter()
        .filter(|r| r.origin == WorkerCacheOrigin::Live)
        .map(|r| r.index)
        .collect();
    let replayed_indices: Vec<BatchFileIndex> = records
        .iter()
        .filter(|r| r.origin == WorkerCacheOrigin::Replayed)
        .map(|r| r.index)
        .collect();
    let rejected_live = records
        .iter()
        .filter(|r| {
            r.acceptance == SyntaxAcceptance::Rejected && r.origin == WorkerCacheOrigin::Live
        })
        .count();
    let diagnostics: Vec<BatchDiagnosticEntry> = records
        .iter()
        .filter_map(|r| match &r.payload {
            RetainedSinglePayload::Collected { diagnostics, .. } if !diagnostics.is_empty() => {
                Some(BatchDiagnosticEntry {
                    diag_index: r.index,
                    diag_path: r.path.clone(),
                    diag_spans: diagnostics.iter().copied().collect(),
                })
            }
            RetainedSinglePayload::Collected { .. } | RetainedSinglePayload::Streamed => None,
        })
        .collect();
    let rejected: Vec<BatchRejectedEntry> = records
        .iter()
        .filter(|r| r.acceptance == SyntaxAcceptance::Rejected)
        .map(|r| BatchRejectedEntry {
            rejected_index: r.index,
            rejected_path: r.path.clone(),
            rejected_spans: match &r.payload {
                RetainedSinglePayload::Collected { diagnostics, .. } => {
                    diagnostics.iter().copied().collect()
                }
                RetainedSinglePayload::Streamed => Vec::new(),
            },
        })
        .collect();
    let counts = BatchSingleCounts {
        executed_live: BatchFileCount(live_indices.len()),
        replayed_cache: BatchFileCount(replayed_indices.len()),
        rejected_total: BatchFileCount(rejected.len()),
        rejected_live: BatchFileCount(rejected_live),
    };
    let file_hits: Vec<BatchFileHits> = records
        .into_iter()
        .map(|r| BatchFileHits {
            entry_index: r.index,
            direct_hits: match r.payload {
                RetainedSinglePayload::Collected { hits, .. } => hits,
                RetainedSinglePayload::Streamed => Vec::new(),
            },
        })
        .collect();
    BatchInMemoryReport {
        file_hits,
        rejected,
        diagnostics,
        live_indices,
        replayed_indices,
        counts,
        cache_status,
        profile,
    }
}

struct MultiStageOneOutput {
    file_hits: Vec<BatchFileHits>,
    rejected: Vec<BatchRejectedEntry>,
    diagnostics: Vec<BatchDiagnosticEntry>,
    extracted_rows: Vec<ExtractedRow>,
    completeness: BatchCompleteness,
}

fn collect_stage_one_output(
    records: Vec<MultiWorkerRecord>,
    match_map: &[BatchRuleOrdinal],
    rejected_policy: BatchRejectedPolicy,
) -> Result<MultiStageOneOutput, BatchError> {
    let diagnostics: Vec<BatchDiagnosticEntry> = records
        .iter()
        .filter(|r| !r.diagnostics.is_empty())
        .map(|r| BatchDiagnosticEntry {
            diag_index: r.index,
            diag_path: r.path.clone(),
            diag_spans: r.diagnostics.iter().copied().collect(),
        })
        .collect();
    let rejected: Vec<BatchRejectedEntry> = records
        .iter()
        .filter(|r| r.acceptance == SyntaxAcceptance::Rejected)
        .map(|r| BatchRejectedEntry {
            rejected_index: r.index,
            rejected_path: r.path.clone(),
            rejected_spans: r.diagnostics.iter().copied().collect(),
        })
        .collect();
    if !rejected.is_empty() && rejected_policy == BatchRejectedPolicy::FailComparison {
        return Err(BatchError::IncompleteStageOne);
    }
    let completeness = if rejected.is_empty() {
        BatchCompleteness::Complete
    } else {
        BatchCompleteness::PartialExcludedRejected {
            excluded_count: BatchFileCount(rejected.len()),
        }
    };
    let cap: usize = records
        .iter()
        .filter(|r| r.acceptance != SyntaxAcceptance::Rejected)
        .map(|r| r.extracted_rows.len())
        .sum();
    let mut extracted_rows = Vec::with_capacity(cap);
    let file_hits: Vec<BatchFileHits> = records
        .into_iter()
        .map(|rec| {
            if rec.acceptance != SyntaxAcceptance::Rejected {
                extracted_rows.extend(rec.extracted_rows);
            }
            let direct_hits = rec
                .hits
                .into_iter()
                .map(|mut hit| {
                    let &mapped = match_map
                        .get(hit.rule.0)
                        .ok_or(BatchError::EncodingOverflow)?;
                    hit.rule = RuleOrdinal(mapped.0);
                    Ok(hit)
                })
                .collect::<Result<Vec<_>, BatchError>>()?;
            Ok(BatchFileHits {
                entry_index: rec.index,
                direct_hits,
            })
        })
        .collect::<Result<Vec<_>, BatchError>>()?;
    Ok(MultiStageOneOutput {
        file_hits,
        rejected,
        diagnostics,
        extracted_rows,
        completeness,
    })
}

fn in_memory_schedule(entries: &[BatchInMemoryEntry]) -> Result<Vec<ScheduleEntry>, BatchError> {
    entries
        .iter()
        .enumerate()
        .map(|(idx, entry)| {
            let len = u64::try_from(entry.entry_bytes.0.len())
                .map_err(|_| BatchError::EncodingOverflow)?;
            Ok(ScheduleEntry {
                index: ItemIndex(idx),
                estimated_bytes: EstimatedBytes(len),
            })
        })
        .collect()
}

struct SingleBatchArgs {
    digest: BatchDigest,
    domain: CacheDomainBounds,
    entries: Vec<ScheduleEntry>,
    program: DirectProgram,
    source: SingleWorkSource,
    screening: ScreeningStrategy,
    capture: ProfileCapture,
}

/// Application service executing single-file, streaming, and 2-stage multi-file batches.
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

    fn execute_single_batch(
        &self,
        args: SingleBatchArgs,
    ) -> Result<BatchInMemoryReport, BatchError> {
        let opened =
            self.instruments
                .measure(PointName::from(BatchPoint::WarmCacheLoad), || {
                    self.cache
                        .open_batch(CacheOpenRequest {
                            fingerprint: screen_partitioned_digest(args.digest, args.screening),
                            domain: args.domain,
                        })
                        .map_err(BatchError::from)
                })?;
        let cache_session = if opened.active == Flag::Raised {
            CacheSessionHandle::Active(opened.token)
        } else {
            CacheSessionHandle::Disabled
        };
        let batch = SingleWorkBatch {
            program: args.program,
            source: args.source,
            cache_session,
            screening: args.screening,
            capture: args.capture,
        };
        let plan = SchedulePlan {
            entries: args.entries,
        };
        let summaries = self.single_scheduler.run_batch(plan, &batch).0;
        let (mut panicked, mut earliest) = (Flag::Lowered, WorkerErrorSlot::Clear);
        let mut merger = ProfileMerger {
            state: match args.capture {
                ProfileCapture::Quiet => WorkerProfileState::Quiet,
                ProfileCapture::Detailed => {
                    WorkerProfileState::Detailed(Box::new(ExecutionProfile::empty()))
                }
            },
        };
        let mut records =
            Vec::with_capacity(summaries.iter().map(|s| s.single_records.len()).sum());
        for s in summaries {
            if s.single_panicked == Flag::Raised {
                panicked = Flag::Raised;
            }
            if let WorkerErrorSlot::Failed { index, error } = s.single_error
                && !matches!(&earliest, WorkerErrorSlot::Failed { index: prev, .. } if index.0 >= prev.0)
            {
                earliest = WorkerErrorSlot::Failed { index, error };
            }
            merger.fold(s.single_profile);
            records.extend(s.single_records);
        }
        if panicked == Flag::Raised {
            self.cache.discard_batch(opened.token);
            return Err(BatchError::WorkerPanicked);
        }
        if let WorkerErrorSlot::Failed { error, .. } = earliest {
            self.cache.discard_batch(opened.token);
            return Err(error);
        }
        records.sort_unstable_by_key(|rec| rec.index);
        self.cache.flush_batch(opened.token)?;
        Ok(assemble_in_memory_report(
            records,
            opened.status,
            merger.state,
        ))
    }
}

impl<E: BatchEnv> BatchServicePort for BatchService<E> {
    fn run_in_memory(
        &self,
        request: BatchInMemoryRequest,
    ) -> Result<BatchInMemoryReport, BatchError> {
        self.instruments
            .measure(PointName::from(BatchPoint::RunSingle), || {
                if request.in_mem_entries.is_empty() {
                    return Err(BatchError::EmptyFiles);
                }
                let entries = in_memory_schedule(&request.in_mem_entries)?;
                self.execute_single_batch(SingleBatchArgs {
                    digest: request.in_mem_digest,
                    domain: request.in_mem_domain,
                    entries,
                    program: request.in_mem_program,
                    source: SingleWorkSource::InMemory(request.in_mem_entries),
                    screening: request.in_mem_screening,
                    capture: request.in_mem_capture,
                })
            })
    }

    fn run_stream(&self, request: BatchStreamRequest) -> Result<BatchStreamReport, BatchError> {
        self.instruments
            .measure(PointName::from(BatchPoint::RunSingle), || {
                if request.stream_entries.is_empty() {
                    return Err(BatchError::EmptyFiles);
                }
                let entries: Vec<ScheduleEntry> = request
                    .stream_entries
                    .iter()
                    .enumerate()
                    .map(|(idx, e)| ScheduleEntry {
                        index: ItemIndex(idx),
                        estimated_bytes: EstimatedBytes(e.estimated_len.0),
                    })
                    .collect();
                let paths = request
                    .stream_entries
                    .into_iter()
                    .map(|e| e.stream_path)
                    .collect();
                let report = self.execute_single_batch(SingleBatchArgs {
                    digest: request.stream_digest,
                    domain: request.stream_domain,
                    entries,
                    program: request.stream_program,
                    source: SingleWorkSource::Stream(paths),
                    screening: request.stream_screening,
                    capture: request.stream_capture,
                })?;
                Ok(BatchStreamReport {
                    live_indices: report.live_indices,
                    replayed_indices: report.replayed_indices,
                    counts: report.counts,
                    cache_status: report.cache_status,
                    profile: report.profile,
                })
            })
    }

    fn run_multi(&self, request: BatchMultiRequest) -> Result<BatchMultiReport, BatchError> {
        self.instruments
            .measure(PointName::from(BatchPoint::RunMulti), || {
                let plan_entries = in_memory_schedule(&request.entries)?;
                let has_extract = match self.compare.extract_is_empty(&request.extract) {
                    Flag::Raised => Flag::Lowered,
                    Flag::Lowered => Flag::Raised,
                };
                let work = MultiWorkBatch {
                    has_match_program: request.has_match_program,
                    match_program: request.match_program,
                    has_extract,
                    extract: request.extract,
                    multi_entries: request.entries,
                    multi_capture: request.capture,
                };
                let summaries = if plan_entries.is_empty() {
                    Vec::new()
                } else {
                    let plan = SchedulePlan {
                        entries: plan_entries,
                    };
                    self.multi_scheduler.run_batch(plan, &work).0
                };
                let collected = collect_multi_workers(summaries, request.capture)?;
                let corpus = build_corpus_context(
                    &work.multi_entries,
                    &collected.records,
                    &request.additional_files,
                    &request.files_schema,
                )?;
                let s1 = collect_stage_one_output(
                    collected.records,
                    &request.match_rule_ordinals,
                    request.rejected_policy,
                )?;
                let extracted_count = s1.extracted_rows.len();
                let extracted = self
                    .compare
                    .build_relation_sets(&work.extract, &s1.extracted_rows)?;
                let extracted_tables = extracted.0;
                let extracted_names: BTreeSet<TextKey<'_>> = extracted_tables
                    .iter()
                    .map(|t| TextKey(t.name.as_ref()))
                    .collect();
                let hosted_tables = validate_hosted_tables(
                    request.hosted_tables,
                    &request.expected_hosted,
                    &extracted_names,
                    &corpus,
                    TextKey(request.files_schema.files_relation.0.as_ref()),
                )?;
                let n = extracted_tables.len().saturating_add(hosted_tables.len());
                let mut all_tables = Vec::with_capacity(n.saturating_add(1_usize));
                all_tables.extend(extracted_tables);
                all_tables.extend(hosted_tables);
                all_tables.push(corpus.files_table);
                let compare_clauses = self.compare.clause_count(&request.compare).0;
                let mut compare_hits = if compare_clauses == 0_usize {
                    Vec::new()
                } else {
                    self.compare.execute(&request.compare, &all_tables)?.0
                };
                for hit in &mut compare_hits {
                    let &mapped = request
                        .compare_rule_ordinals
                        .get(hit.rule.0)
                        .ok_or(BatchError::EncodingOverflow)?;
                    hit.rule = RuleOrdinal(mapped.0);
                }
                compare_hits.sort_unstable();
                compare_hits.dedup();
                let files = work.multi_entries.len();
                let exec =
                    usize::from(work.has_match_program == Flag::Raised).saturating_mul(files);
                let ext = usize::from(has_extract == Flag::Raised).saturating_mul(files);
                let rejected_len = s1.rejected.len();
                Ok(BatchMultiReport {
                    file_hits: s1.file_hits,
                    rejected: s1.rejected,
                    diagnostics: s1.diagnostics,
                    compare_hits,
                    completeness: s1.completeness,
                    counts: BatchMultiCounts {
                        executed_files: BatchFileCount(exec),
                        extracted_files: BatchFileCount(ext),
                        rejected_files: BatchFileCount(rejected_len),
                        extracted_rows: BatchExtractedRows(extracted_count),
                        compare_clauses: BatchClauseCount(compare_clauses),
                    },
                    profile: collected.profile,
                })
            })
    }
}
