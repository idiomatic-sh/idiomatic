//! Multi-file 2-stage batch query orchestration (single-session Stage-1 + Stage-2 comparison).

mod worker;

use self::worker::{
    MergedStageOneOutput, MultiWorkerAccum, MultiWorkerFailure, MultiWorkerOutput, ValidationOrigin,
};
use super::errors::QueryError;
use super::hosted_validate::{
    build_accepted_files_table, filter_hosted_for_rejected, validate_relations,
};
use super::sealed::{
    ObservedProvider, SealedMultiFileQuery, TreeOpenStatus, build_direct_match, build_worker_engine,
};
use super::types::{
    ActiveProfileRecorder, DiagnosticStage, ExecutionWorkers, FileDiagnostic, FileFindings,
    FileIndex, ProfileRecorder, ProfileRecording, QueryPoint, QuietProfileRecorder,
    RecordedProfile, RejectedFile, SourceFile,
};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::FileInput;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::{ByteSpan, Flag, NameText, SyntaxAcceptance};
use ryo_operators::compare::errors::CompareExecError;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::schema::{CompareHit, ExtractedRow, RelationTable};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{ExtractPlan, FileContext};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// Files at or above this byte length are stolen individually so giant files never stall a chunk.
const LARGE_FILE_BYTES: usize = 32_768;
/// Chunk size stolen by a worker when processing small files.
const SMALL_CHUNK_FILES: usize = 8;
/// Reserved built-in relation name populated from the accepted input file list.
pub(super) const BUILTIN_FILES_RELATION: &str = "files";

/// Stage-1 work selection controlling whether ordinary rule matching runs alongside extraction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageOneMode {
    /// Run ordinary Stage-1 matching and, if non-empty, Stage-1 row extraction in one session.
    MatchAndExtract,
    /// Skip ordinary Stage-1 matching and run only Stage-1 row extraction.
    ExtractOnly,
}

/// Explicit Stage-2 comparison policy when one or more Stage-1 files were syntax-rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RejectedFilePolicy {
    /// Exclude syntax-rejected files from the built-in `files` table so missing extracted rows
    /// can never trigger false negative Stage-2 matches.
    ExcludeFromComparison,
    /// Fail Stage-2 comparison with [`MultiFileError::IncompleteStageOne`] if any input file
    /// was syntax-rejected in Stage 1.
    FailComparison,
}

/// Explicit completeness status of Stage-1 data supplied to Stage-2 comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComparisonCompleteness {
    /// Every input file was accepted in Stage 1.
    Complete,
    /// One or more syntax-rejected files were excluded from `files` and extracted relations.
    PartialExcludedRejected {
        /// Number of syntax-rejected files excluded from Stage-2 comparison tables.
        excluded_files: usize,
    },
}

/// Honest accounting counters for 2-stage multi-file execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultiFileExecutionStats {
    /// Files evaluated by Stage-1 rule matching.
    pub files_executed: usize,
    /// Files evaluated by Stage-1 row extraction.
    pub files_extracted: usize,
    /// Files rejected by the language parser (`SyntaxAcceptance::Rejected`).
    pub files_rejected: usize,
    /// Total Stage-1 summary rows extracted across accepted files.
    pub rows_extracted: usize,
    /// Number of Stage-2 comparison clauses evaluated.
    pub compare_clauses_executed: usize,
}

impl MultiFileExecutionStats {
    /// Create zeroed multi-file execution counters.
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            files_executed: 0_usize,
            files_extracted: 0_usize,
            files_rejected: 0_usize,
            rows_extracted: 0_usize,
            compare_clauses_executed: 0_usize,
        }
    }
}

/// Multi-file 2-stage query request carrying source files, hosted tables, and rejection policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiFileRequest {
    /// Ordered repository source files to evaluate in Stage 1.
    pub files: Vec<SourceFile>,
    /// Caller-supplied hosted relation tables visible to Stage-2 `compare` clauses.
    pub hosted_tables: Vec<RelationTable>,
    /// Whether to record granular Stage-1 execution counters.
    pub recording: ProfileRecording,
    /// Policy governing Stage-2 comparison when any Stage-1 file is syntax-rejected.
    pub rejected_policy: RejectedFilePolicy,
}

/// Complete 2-stage evaluation report carrying Stage-1 findings, rejections, diagnostics, and Stage-2 hits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiFileReport {
    /// Stage-1 single-file findings in deterministic input order.
    pub files: Vec<FileFindings>,
    /// Stage-1 files rejected by the language parser in deterministic input order.
    pub rejected_files: Vec<RejectedFile>,
    /// Diagnostics collected per file and execution stage in deterministic input order.
    pub diagnostics: Vec<FileDiagnostic>,
    /// Stage-2 deterministically sorted and deduplicated cross-file / hosted-relation hits.
    pub compare_hits: Vec<CompareHit>,
    /// Explicit completeness status of Stage-1 inputs seen by Stage-2 comparison.
    pub completeness: ComparisonCompleteness,
    /// Honest accounting of Stage-1 matching, extraction, rejections, and Stage-2 clauses.
    pub stats: MultiFileExecutionStats,
    /// Optional aggregated Stage-1 execution profile.
    pub profile: RecordedProfile,
}

/// Failure emitted by 2-stage multi-file query execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MultiFileError {
    /// Stage-1 batch query execution failed.
    #[error(transparent)]
    Query(#[from] QueryError),
    /// Stage-2 comparison evaluation failed.
    #[error("cross-file comparison failed: {0}")]
    Compare(#[from] CompareExecError),
    /// An extracted or hosted relation attempted to use the reserved built-in name `files`.
    #[error("relation name `files` is reserved for the built-in files table")]
    ReservedRelationName,
    /// Two extracted or hosted relations declared the same name.
    #[error("duplicate relation name supplied to multi-file comparison")]
    DuplicateRelationName,
    /// A hosted relation declared a blank/duplicate column name or a row whose width did not match its columns.
    #[error("hosted relation schema or row width is invalid")]
    InvalidHostedRelation,
    /// A caller-supplied hosted table disagreed with the compiled query's expected relation schema,
    /// column order, cell type, nullability, source identity, or span bounds.
    #[error(
        "hosted relation schema, column order, cell type, nullability, or span bounds mismatch"
    )]
    HostedSchemaMismatch,
    /// Stage-2 comparison refused to run under `RejectedFilePolicy::FailComparison` because Stage 1 rejected files.
    #[error("Stage-2 comparison refused because one or more Stage-1 files were syntax-rejected")]
    IncompleteStageOne,
    /// Two entries in `request.files` declared the same file path identity.
    #[error("duplicate file path supplied to multi-file comparison")]
    DuplicateFilePath,
}

/// Contract executing both Stage-1 single-file rules/extracts and Stage-2 cross-file comparisons.
pub trait MultiFileQueryUseCase {
    /// Evaluate Stage-1 rules/extracts over `request.files` and Stage-2 comparisons over extracted + hosted tables.
    ///
    /// # Errors
    /// Propagates Stage-1 walk/panic errors, relation validation errors, incomplete-input refusals,
    /// or Stage-2 comparison execution errors.
    fn query_multi(&mut self, request: MultiFileRequest)
    -> Result<MultiFileReport, MultiFileError>;
}

/// Count logical lines using the canonical Stage-1 `FileLines` line-start definition.
#[cfg(test)]
pub(super) fn count_lines(bytes: &[u8]) -> u64 {
    super::hosted_validate::count_lines(bytes)
}

/// 2-stage parallel multi-file query orchestrator bound strictly to a [`SealedMultiFileQuery`].
pub(super) struct MultiFileQueryUseCaseImpl<P, C, I> {
    /// Sealed 2-stage executable owning match, extract, compare programs, schemas, and provider.
    sealed: SealedMultiFileQuery<P>,
    /// Stage-2 comparison executor port.
    compare_service: C,
    /// Concurrency policy (`Single` or `Parallel(n)`).
    workers: ExecutionWorkers,
    /// Instrumentation recorder selected at composition.
    instruments: I,
}

impl<P, C, I> MultiFileQueryUseCaseImpl<P, C, I>
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
    C: CompareServicePort,
    I: Instruments,
{
    /// Construct a 2-stage multi-file query use case from a [`SealedMultiFileQuery`].
    pub(super) const fn new(
        sealed: SealedMultiFileQuery<P>,
        compare_service: C,
        workers: ExecutionWorkers,
        instruments: I,
    ) -> Self {
        Self {
            sealed,
            compare_service,
            workers,
            instruments,
        }
    }

    /// Force canonical syntax validation once for a screened or compare-only file.
    fn validate_file_syntax<E, V, R>(
        &self,
        accum: &mut MultiWorkerAccum<E, V, R>,
        input: FileInput<'_>,
        origin: ValidationOrigin,
    ) -> Result<(SyntaxAcceptance, Vec<ByteSpan>), QueryError>
    where
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        let mut diag_buf = Vec::new();
        let diag_step = catch_unwind(AssertUnwindSafe(|| {
            accum.validator.execute_diagnosed(
                self.sealed.empty_program(),
                FileContext::from(input.path),
                input.source,
                &mut diag_buf,
            )
        }));
        let Ok(diag_res) = diag_step else {
            return Err(QueryError::WorkerPanicked);
        };
        match origin {
            ValidationOrigin::AfterScreen => R::record_after_screen_parse(&mut accum.profile),
            ValidationOrigin::CompareOnly => R::record_compare_only_parse(&mut accum.profile),
        }
        match diag_res {
            Ok(_) => Ok((SyntaxAcceptance::Accepted, diag_buf)),
            Err(WalkError::Rejected) => Ok((SyntaxAcceptance::Rejected, diag_buf)),
            Err(err) => Err(QueryError::Walk(err)),
        }
    }

    /// Validate one file's syntax in compare-only mode so rejected files are excluded from Stage 2.
    fn run_compare_only_file<E, V, R>(
        &self,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: usize,
        file: &SourceFile,
        input: FileInput<'_>,
    ) -> Result<(), QueryError>
    where
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        if self.sealed.compare().clause_count().0 == 0_usize {
            return Ok(());
        }
        let (acceptance, diagnostics) =
            self.validate_file_syntax(accum, input, ValidationOrigin::CompareOnly)?;
        match acceptance {
            SyntaxAcceptance::Accepted => {
                if !diagnostics.is_empty() {
                    accum.diagnostics.push(FileDiagnostic {
                        file_index: FileIndex(file_index),
                        path: file.path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: diagnostics,
                    });
                }
                Ok(())
            }
            SyntaxAcceptance::Rejected => {
                accum.stats.files_rejected = accum.stats.files_rejected.saturating_add(1_usize);
                if !diagnostics.is_empty() {
                    accum.diagnostics.push(FileDiagnostic {
                        file_index: FileIndex(file_index),
                        path: file.path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: diagnostics.as_slice().to_vec(),
                    });
                }
                accum.rejected_files.push(RejectedFile {
                    file_index: FileIndex(file_index),
                    path: file.path.clone(),
                    diagnostics,
                });
                Ok(())
            }
            SyntaxAcceptance::Undetermined => Err(QueryError::Walk(WalkError::Library)),
        }
    }

    /// Evaluate Stage-1 matching and/or extraction for one file in ONE provider session.
    fn run_one_file<E, V, R>(
        &self,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: usize,
        file: &SourceFile,
    ) -> Result<(), QueryError>
    where
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        let run_match = self.sealed.stage_one_mode() == StageOneMode::MatchAndExtract;
        let has_extract = self.sealed.extract().is_empty() == Flag::Lowered;
        let input = FileInput {
            path: NameText::from(file.path.0.as_str()),
            source: ByteSlice::from(file.source.0.as_slice()),
        };
        if !run_match && !has_extract {
            return self.run_compare_only_file(accum, file_index, file, input);
        }
        let extract_plan = if has_extract {
            ExtractPlan::Extract(self.sealed.extract())
        } else {
            ExtractPlan::None
        };
        accum.row_scratch.clear();
        accum.opened.set(TreeOpenStatus::Unopened);
        let step = catch_unwind(AssertUnwindSafe(|| {
            let sink = R::sink(&mut accum.profile);
            accum
                .engine
                .execute_and_extract(extract_plan, input, sink, &mut accum.row_scratch)
        }));
        let Ok(result) = step else {
            return Err(QueryError::WorkerPanicked);
        };
        if run_match {
            accum.stats.files_executed = accum.stats.files_executed.saturating_add(1_usize);
        }
        if has_extract {
            accum.stats.files_extracted = accum.stats.files_extracted.saturating_add(1_usize);
        }
        match result {
            Ok(mut outcome) => {
                if accum.opened.get() == TreeOpenStatus::Unopened
                    && self.sealed.compare().clause_count().0 > 0_usize
                {
                    let (acceptance, diagnostics) =
                        self.validate_file_syntax(accum, input, ValidationOrigin::AfterScreen)?;
                    outcome.acceptance = acceptance;
                    outcome.diagnostics = diagnostics;
                }
                if !outcome.hits.is_empty() {
                    accum.findings.push(FileFindings {
                        file_index: FileIndex(file_index),
                        hits: outcome.hits,
                    });
                }
                match outcome.acceptance {
                    SyntaxAcceptance::Accepted => {
                        if !outcome.diagnostics.is_empty() {
                            accum.diagnostics.push(FileDiagnostic {
                                file_index: FileIndex(file_index),
                                path: file.path.clone(),
                                stage: DiagnosticStage::StageOne,
                                spans: outcome.diagnostics,
                            });
                        }
                        let row_count = accum.row_scratch.len();
                        accum.stats.rows_extracted =
                            accum.stats.rows_extracted.saturating_add(row_count);
                        for (row_ord, row) in accum.row_scratch.drain(..).enumerate() {
                            accum.extracted.push((FileIndex(file_index), row_ord, row));
                        }
                        Ok(())
                    }
                    SyntaxAcceptance::Rejected => {
                        accum.row_scratch.clear();
                        accum.stats.files_rejected =
                            accum.stats.files_rejected.saturating_add(1_usize);
                        if !outcome.diagnostics.is_empty() {
                            accum.diagnostics.push(FileDiagnostic {
                                file_index: FileIndex(file_index),
                                path: file.path.clone(),
                                stage: DiagnosticStage::StageOne,
                                spans: outcome.diagnostics.as_slice().to_vec(),
                            });
                        }
                        accum.rejected_files.push(RejectedFile {
                            file_index: FileIndex(file_index),
                            path: file.path.clone(),
                            diagnostics: outcome.diagnostics,
                        });
                        Ok(())
                    }
                    SyntaxAcceptance::Undetermined => Err(QueryError::Walk(WalkError::Library)),
                }
            }
            Err(WalkError::Rejected) => {
                accum.row_scratch.clear();
                accum.stats.files_rejected = accum.stats.files_rejected.saturating_add(1_usize);
                accum.rejected_files.push(RejectedFile {
                    file_index: FileIndex(file_index),
                    path: file.path.clone(),
                    diagnostics: Vec::new(),
                });
                Ok(())
            }
            Err(err) => Err(QueryError::Walk(err)),
        }
    }

    /// Execute one stolen slice of file indices while tracking the earliest failure index.
    fn run_chunk<E, V, R>(
        &self,
        accum: &mut MultiWorkerAccum<E, V, R>,
        files: &[SourceFile],
        slice: &[usize],
        earliest_err: &AtomicUsize,
    ) where
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        for &file_index in slice {
            if file_index >= earliest_err.load(Ordering::Relaxed) {
                continue;
            }
            if let Some(file) = files.get(file_index)
                && let Err(err) = self.run_one_file(accum, file_index, file)
            {
                if earliest_err.fetch_min(file_index, Ordering::Relaxed) > file_index {
                    // Updated shared earliest failure watermark.
                }
                accum.failure.record_indexed(FileIndex(file_index), err);
            }
        }
    }

    /// Execute one worker's Stage-1 steal loop with deterministic earliest-failure tracking.
    fn worker_loop<R>(
        &self,
        files: &[SourceFile],
        order: &[usize],
        cursor: &AtomicUsize,
        earliest_err: &AtomicUsize,
    ) -> MultiWorkerOutput<R>
    where
        R: ProfileRecorder,
    {
        let opened = Rc::new(Cell::new(TreeOpenStatus::Unopened));
        let observed = ObservedProvider::new(self.sealed.provider(), Rc::clone(&opened));
        let Ok(engine) = catch_unwind(AssertUnwindSafe(|| {
            build_worker_engine(
                self.sealed.match_program().clone(),
                &observed,
                self.instruments.clone(),
            )
        })) else {
            return MultiWorkerOutput::panicked();
        };
        let Ok(validator) = catch_unwind(AssertUnwindSafe(|| {
            build_direct_match(self.sealed.provider(), self.instruments.clone())
        })) else {
            return MultiWorkerOutput::panicked();
        };
        let Ok(profile) = R::new_worker_state(&engine) else {
            return MultiWorkerOutput::panicked();
        };
        let mut accum = MultiWorkerAccum::<_, _, R> {
            engine,
            validator,
            opened,
            profile,
            findings: Vec::new(),
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            extracted: Vec::new(),
            row_scratch: Vec::new(),
            stats: MultiFileExecutionStats::zero(),
            failure: MultiWorkerFailure::None,
        };
        let total = order.len();
        loop {
            let start = cursor.load(Ordering::Relaxed);
            let Some(&first_idx) = order.get(start) else {
                break;
            };
            let first_len = files
                .get(first_idx)
                .map_or(0_usize, |file| file.source.0.len());
            let step = if first_len >= LARGE_FILE_BYTES {
                1_usize
            } else {
                SMALL_CHUNK_FILES
            };
            let lo = cursor.fetch_add(step, Ordering::Relaxed);
            if lo >= total {
                break;
            }
            let hi = (lo.saturating_add(step)).min(total);
            if let Some(slice) = order.get(lo..hi) {
                self.run_chunk(&mut accum, files, slice, earliest_err);
            }
        }
        MultiWorkerOutput {
            findings: accum.findings,
            rejected_files: accum.rejected_files,
            diagnostics: accum.diagnostics,
            extracted: accum.extracted,
            stats: accum.stats,
            profile: accum.profile,
            failure: accum.failure,
        }
    }

    /// Spawn or run `worker_count` Stage-1 workers and join every handle unconditionally.
    fn run_stage_one_workers<R>(
        &self,
        files: &[SourceFile],
        order: &[usize],
        worker_count: usize,
    ) -> Vec<MultiWorkerOutput<R>>
    where
        R: ProfileRecorder,
    {
        let cursor = AtomicUsize::new(0_usize);
        let earliest_err = AtomicUsize::new(usize::MAX);
        if worker_count == 1_usize {
            return vec![self.worker_loop::<R>(files, order, &cursor, &earliest_err)];
        }
        let cursor_ref = &cursor;
        let earliest_ref = &earliest_err;
        thread::scope(|scope| {
            let mut handles = Vec::with_capacity(worker_count);
            for _ in 0_usize..worker_count {
                handles.push(
                    scope.spawn(move || {
                        self.worker_loop::<R>(files, order, cursor_ref, earliest_ref)
                    }),
                );
            }
            let mut collected = Vec::with_capacity(worker_count);
            for handle in handles {
                match handle.join() {
                    Ok(output) => collected.push(output),
                    Err(_) => collected.push(MultiWorkerOutput::panicked()),
                }
            }
            collected
        })
    }

    /// Run Stage-1 workers under static profiling strategy `R` and merge outputs deterministically.
    fn collect_stage_one_with<R>(
        &self,
        files: &[SourceFile],
    ) -> Result<MergedStageOneOutput, MultiFileError>
    where
        R: ProfileRecorder,
    {
        if files.is_empty() {
            return Ok(MergedStageOneOutput {
                findings: Vec::new(),
                rejected_files: Vec::new(),
                diagnostics: Vec::new(),
                extracted: Vec::new(),
                stats: MultiFileExecutionStats::zero(),
                profile: R::finish(std::iter::empty()),
            });
        }
        let worker_count = match self.workers {
            ExecutionWorkers::Single => 1_usize,
            ExecutionWorkers::Parallel(count) => count.get().min(files.len()).max(1_usize),
        };
        let mut order: Vec<usize> = (0_usize..files.len()).collect();
        if worker_count > 1_usize {
            order.sort_unstable_by(|&lhs, &rhs| {
                let lhs_len = files.get(lhs).map_or(0_usize, |file| file.source.0.len());
                let rhs_len = files.get(rhs).map_or(0_usize, |file| file.source.0.len());
                rhs_len.cmp(&lhs_len).then_with(|| lhs.cmp(&rhs))
            });
        }
        let outputs = self.run_stage_one_workers::<R>(files, &order, worker_count);
        let mut merged_failure = MultiWorkerFailure::None;
        let mut findings = Vec::new();
        let mut rejected_files = Vec::new();
        let mut diagnostics = Vec::new();
        let mut extracted = Vec::new();
        let mut stats = MultiFileExecutionStats::zero();
        let mut worker_profiles = Vec::with_capacity(outputs.len());
        for out in outputs {
            merged_failure.merge(out.failure);
            findings.extend(out.findings);
            rejected_files.extend(out.rejected_files);
            diagnostics.extend(out.diagnostics);
            extracted.extend(out.extracted);
            stats.files_executed = stats
                .files_executed
                .saturating_add(out.stats.files_executed);
            stats.files_extracted = stats
                .files_extracted
                .saturating_add(out.stats.files_extracted);
            stats.files_rejected = stats
                .files_rejected
                .saturating_add(out.stats.files_rejected);
            stats.rows_extracted = stats
                .rows_extracted
                .saturating_add(out.stats.rows_extracted);
            worker_profiles.push(out.profile);
        }
        match merged_failure {
            MultiWorkerFailure::None => {}
            MultiWorkerFailure::Indexed { error, .. } | MultiWorkerFailure::Unindexed(error) => {
                return Err(MultiFileError::Query(error));
            }
        }
        findings.sort_unstable_by_key(|entry| entry.file_index);
        rejected_files.sort_unstable_by_key(|entry| entry.file_index);
        diagnostics.sort_unstable_by_key(|entry| entry.file_index);
        extracted.sort_unstable_by_key(|(idx, row_ord, _)| (*idx, *row_ord));
        Ok(MergedStageOneOutput {
            findings,
            rejected_files,
            diagnostics,
            extracted,
            stats,
            profile: R::finish(worker_profiles),
        })
    }

    /// Dispatch once at the request boundary to a monomorphized static Stage-1 profiling strategy.
    fn collect_stage_one(
        &self,
        files: &[SourceFile],
        recording: ProfileRecording,
    ) -> Result<MergedStageOneOutput, MultiFileError> {
        match recording {
            ProfileRecording::Off => self.collect_stage_one_with::<QuietProfileRecorder>(files),
            ProfileRecording::On => self.collect_stage_one_with::<ActiveProfileRecorder>(files),
        }
    }

    /// Execute Stage 1 over `request.files` and Stage 2 over accepted extracted + built-in + hosted tables.
    fn execute_multi(&self, request: MultiFileRequest) -> Result<MultiFileReport, MultiFileError> {
        validate_relations(
            self.sealed.extract(),
            self.sealed.expected_hosted_schemas(),
            &request.hosted_tables,
            &request.files,
        )?;
        let mut stage_one = self.collect_stage_one(&request.files, request.recording)?;
        let completeness = if stage_one.rejected_files.is_empty() {
            ComparisonCompleteness::Complete
        } else {
            ComparisonCompleteness::PartialExcludedRejected {
                excluded_files: stage_one.rejected_files.len(),
            }
        };
        let clause_count = self.sealed.compare().clause_count().0;
        let compare_hits = if clause_count == 0_usize {
            Vec::new()
        } else {
            if request.rejected_policy == RejectedFilePolicy::FailComparison
                && !stage_one.rejected_files.is_empty()
            {
                return Err(MultiFileError::IncompleteStageOne);
            }
            stage_one.stats.compare_clauses_executed = clause_count;
            let ordered_rows: Vec<ExtractedRow> = stage_one
                .extracted
                .into_iter()
                .map(|(_, _, row)| row)
                .collect();
            let mut tables = self.sealed.extract().build_tables(&ordered_rows)?;
            let rejected_indices: BTreeSet<usize> = stage_one
                .rejected_files
                .iter()
                .map(|entry| entry.file_index.0)
                .collect();
            let rejected_paths: BTreeSet<&str> = stage_one
                .rejected_files
                .iter()
                .map(|entry| entry.path.0.as_str())
                .collect();
            tables.push(build_accepted_files_table(
                &request.files,
                &rejected_indices,
            ));
            tables.extend(filter_hosted_for_rejected(
                request.hosted_tables,
                &rejected_paths,
            ));
            self.compare_service
                .execute(self.sealed.compare(), &tables)?
        };
        Ok(MultiFileReport {
            files: stage_one.findings,
            rejected_files: stage_one.rejected_files,
            diagnostics: stage_one.diagnostics,
            compare_hits,
            completeness,
            stats: stage_one.stats,
            profile: stage_one.profile,
        })
    }
}

impl<P, C, I> MultiFileQueryUseCase for MultiFileQueryUseCaseImpl<P, C, I>
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
    C: CompareServicePort,
    I: Instruments,
{
    fn query_multi(
        &mut self,
        request: MultiFileRequest,
    ) -> Result<MultiFileReport, MultiFileError> {
        let start = self.instruments.enter(PointName::from(QueryPoint::Run));
        let rows_in = u64::try_from(request.files.len()).unwrap_or(u64::MAX);
        let verdict = self.execute_multi(request);
        let rows_out = match &verdict {
            Ok(report) => {
                u64::try_from(report.files.len().saturating_add(report.compare_hits.len()))
                    .unwrap_or(u64::MAX)
            }
            Err(_) => 0_u64,
        };
        let counts = [
            MeasurementCount {
                name: CountName::from("rows_in"),
                value: CountAmount::from(rows_in),
            },
            MeasurementCount {
                name: CountName::from("rows_out"),
                value: CountAmount::from(rows_out),
            },
        ];
        self.instruments.leave(start, &counts);
        verdict
    }
}
