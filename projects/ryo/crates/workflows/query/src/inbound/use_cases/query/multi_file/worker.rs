//! Per-worker Stage-1 failure tracking, work stealing, and session execution for multi-file queries.

use super::super::errors::QueryError;
use super::super::sealed::{
    ObservedProvider, SealedMultiFileQuery, TreeOpenStatus, build_direct_match, build_worker_engine,
};
use super::super::types::{
    DiagnosticStage, FileDiagnostic, FileFindings, FileIndex, ProfileRecorder, RecordedProfile,
    RejectedFile, SourceFile,
};
use super::MultiFileExecutionStats;
use instrumentation::Instruments;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::FileInput;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance};
use ryo_operators::compare::schema::ExtractedRow;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{ExtractPlan, FileContext};
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// Files at or above this byte length are stolen individually so giant files never stall a chunk.
const LARGE_FILE_BYTES: usize = 32_768;
/// Chunk size stolen by a worker when processing small files.
const SMALL_CHUNK_FILES: usize = 8;

/// Earliest fatal failure recorded by one multi-file worker thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MultiWorkerFailure {
    /// No fatal error observed by this worker.
    None,
    /// Fatal error observed at `file_index`.
    Indexed {
        /// Original batch index of the failing file.
        file_index: FileIndex,
        /// Fatal query error emitted at `file_index`.
        error: QueryError,
    },
    /// Worker failed outside an indexed file step.
    Unindexed(QueryError),
}

impl MultiWorkerFailure {
    /// Record `error` at `file_index`, retaining whichever failure has the lowest `FileIndex`.
    fn record_indexed(&mut self, file_index: FileIndex, error: QueryError) {
        match *self {
            Self::None | Self::Unindexed(_) => {
                *self = Self::Indexed { file_index, error };
            }
            Self::Indexed {
                file_index: existing_idx,
                ..
            } => {
                if file_index < existing_idx {
                    *self = Self::Indexed { file_index, error };
                }
            }
        }
    }

    /// Merge another worker's failure, preferring the lowest `FileIndex` deterministically.
    pub(super) fn merge(&mut self, incoming: Self) {
        match incoming {
            Self::None => {}
            Self::Indexed { file_index, error } => self.record_indexed(file_index, error),
            Self::Unindexed(error) => {
                if matches!(*self, Self::None) {
                    *self = Self::Unindexed(error);
                }
            }
        }
    }
}

/// Worker output collected per thread before deterministic join.
pub(super) struct MultiWorkerOutput<R: ProfileRecorder> {
    /// Stage-1 single-file hits tagged by `FileIndex`.
    pub(super) findings: Vec<FileFindings>,
    /// Stage-1 parser-rejected files tagged by `FileIndex`.
    pub(super) rejected_files: Vec<RejectedFile>,
    /// Stage-1 diagnostics tagged by `FileIndex`.
    pub(super) diagnostics: Vec<FileDiagnostic>,
    /// Stage-1 extracted summary rows tagged by `(FileIndex, per_file_ordinal, ExtractedRow)`.
    pub(super) extracted: Vec<(FileIndex, usize, ExtractedRow)>,
    /// Per-worker Stage-1 counters.
    pub(super) stats: MultiFileExecutionStats,
    /// Worker-local execution profile state selected statically by `R`.
    pub(super) profile: R::State,
    /// Earliest fatal error encountered by this worker, if any.
    pub(super) failure: MultiWorkerFailure,
}

impl<R: ProfileRecorder> MultiWorkerOutput<R> {
    /// Construct an empty worker output recording an unindexed worker panic.
    fn panicked() -> Self {
        Self {
            findings: Vec::new(),
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            extracted: Vec::new(),
            stats: MultiFileExecutionStats::zero(),
            profile: R::panicked_state(),
            failure: MultiWorkerFailure::Unindexed(QueryError::WorkerPanicked),
        }
    }
}

/// Merged Stage-1 output collected across all workers in deterministic input order.
pub(super) struct MergedStageOneOutput {
    /// Stage-1 single-file hits sorted by `FileIndex`.
    pub(super) findings: Vec<FileFindings>,
    /// Stage-1 parser-rejected files sorted by `FileIndex`.
    pub(super) rejected_files: Vec<RejectedFile>,
    /// Stage-1 diagnostics sorted by `FileIndex`.
    pub(super) diagnostics: Vec<FileDiagnostic>,
    /// Stage-1 extracted summary rows sorted by `(FileIndex, per_file_ordinal)`.
    pub(super) extracted: Vec<(FileIndex, usize, ExtractedRow)>,
    /// Aggregated Stage-1 counters.
    pub(super) stats: MultiFileExecutionStats,
    /// Aggregated Stage-1 execution profile.
    pub(super) profile: RecordedProfile,
}

/// Mutable per-worker state threaded through Stage-1 multi-file execution.
pub(super) struct MultiWorkerAccum<E, V, R: ProfileRecorder> {
    /// Thread-local execution engine instantiated internally from the sealed multi-file query.
    engine: E,
    /// Canonical diagnostic validator invoked only when pre-parse screening skipped `open_tree` in comparison mode.
    validator: V,
    /// Shared worker-local status updated whenever `engine` invoked `open_tree` for the current file.
    opened: Rc<Cell<TreeOpenStatus>>,
    /// Worker-local execution profile state selected statically by `R`.
    profile: R::State,
    /// Emitted Stage-1 findings.
    findings: Vec<FileFindings>,
    /// Rejected Stage-1 files.
    rejected_files: Vec<RejectedFile>,
    /// Diagnostics collected per file.
    diagnostics: Vec<FileDiagnostic>,
    /// Extracted Stage-1 summary rows tagged with file index and emission ordinal.
    extracted: Vec<(FileIndex, usize, ExtractedRow)>,
    /// Reusable per-file extraction scratch buffer.
    row_scratch: Vec<ExtractedRow>,
    /// Worker-local Stage-1 execution counters.
    stats: MultiFileExecutionStats,
    /// Earliest fatal error encountered by this worker.
    failure: MultiWorkerFailure,
}

/// Execution path invoking canonical syntax validation for a single file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ValidationOrigin {
    /// File was screened out before parsing during Stage-1 match/extract execution.
    AfterScreen,
    /// Query has no Stage-1 match or extract clauses (compare-only execution).
    CompareOnly,
}

/// Cohesive Stage-1 worker pool executing single-session match/extract across LPT-ordered files.
pub(super) struct StageOneRunner<'a, P, I> {
    /// Sealed 2-stage executable owning match, extract, compare programs, and provider.
    sealed: &'a SealedMultiFileQuery<P>,
    /// Instrumentation recorder cloned into each worker engine.
    instruments: &'a I,
    /// Ordered batch source files indexed by `order`.
    files: &'a [SourceFile],
    /// LPT-sorted file indices stolen dynamically across workers.
    order: &'a [usize],
    /// Number of Stage-1 worker threads to run.
    worker_count: usize,
}

impl<'a, P, I> StageOneRunner<'a, P, I>
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
    I: Instruments,
{
    /// Construct a Stage-1 worker runner over `files` in LPT `order`.
    pub(super) const fn new(
        sealed: &'a SealedMultiFileQuery<P>,
        instruments: &'a I,
        files: &'a [SourceFile],
        order: &'a [usize],
        worker_count: usize,
    ) -> Self {
        Self {
            sealed,
            instruments,
            files,
            order,
            worker_count,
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

    /// Validate one file's syntax in compare-only execution so rejected files are excluded from Stage 2.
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
    fn run_session_file<E, V, R, A>(
        &self,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: usize,
        file: &SourceFile,
        extract_plan: ExtractPlan<'_>,
        record_attempt: A,
    ) -> Result<(), QueryError>
    where
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
        A: FnOnce(&mut MultiFileExecutionStats),
    {
        let input = FileInput {
            path: NameText::from(file.path.0.as_str()),
            source: ByteSlice::from(file.source.0.as_slice()),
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
        record_attempt(&mut accum.stats);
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

    /// Execute one stolen slice of file indices under static Stage-1 strategy `S`.
    fn run_chunk<S, E, V, R>(
        &self,
        accum: &mut MultiWorkerAccum<E, V, R>,
        slice: &[usize],
        earliest_err: &AtomicUsize,
    ) where
        S: StageOneFileExecutor,
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        for &file_index in slice {
            if file_index >= earliest_err.load(Ordering::Relaxed) {
                continue;
            }
            if let Some(file) = self.files.get(file_index)
                && let Err(err) = S::step_file(self, accum, file_index, file)
            {
                if earliest_err.fetch_min(file_index, Ordering::Relaxed) > file_index {
                    // Updated shared earliest failure watermark.
                }
                accum.failure.record_indexed(FileIndex(file_index), err);
            }
        }
    }

    /// Execute one worker's Stage-1 steal loop under static strategy `S`.
    fn worker_loop<S, R>(
        &self,
        cursor: &AtomicUsize,
        earliest_err: &AtomicUsize,
    ) -> MultiWorkerOutput<R>
    where
        S: StageOneFileExecutor,
        R: ProfileRecorder,
    {
        let opened = Rc::new(Cell::new(TreeOpenStatus::Unopened));
        let observed = ObservedProvider::new(self.sealed.provider(), Rc::clone(&opened));
        let Ok(engine) = catch_unwind(AssertUnwindSafe(|| {
            build_worker_engine(
                self.sealed.worker_match_program().clone(),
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
        let total = self.order.len();
        loop {
            let start = cursor.load(Ordering::Relaxed);
            let Some(&first_idx) = self.order.get(start) else {
                break;
            };
            let first_len = self
                .files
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
            if let Some(slice) = self.order.get(lo..hi) {
                self.run_chunk::<S, _, _, _>(&mut accum, slice, earliest_err);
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

    /// Spawn or run `self.worker_count` Stage-1 workers under static strategy `S` and join every handle.
    pub(super) fn run<S, R>(&self) -> Vec<MultiWorkerOutput<R>>
    where
        S: StageOneFileExecutor,
        R: ProfileRecorder,
    {
        let cursor = AtomicUsize::new(0_usize);
        let earliest_err = AtomicUsize::new(usize::MAX);
        if self.worker_count == 1_usize {
            return vec![self.worker_loop::<S, R>(&cursor, &earliest_err)];
        }
        let cursor_ref = &cursor;
        let earliest_ref = &earliest_err;
        thread::scope(|scope| {
            let mut handles = Vec::with_capacity(self.worker_count);
            handles.extend(
                core::iter::repeat_with(|| {
                    scope.spawn(move || self.worker_loop::<S, R>(cursor_ref, earliest_ref))
                })
                .take(self.worker_count),
            );
            handles
                .into_iter()
                .map(|handle| match handle.join() {
                    Ok(output) => output,
                    Err(_) => MultiWorkerOutput::panicked(),
                })
                .collect()
        })
    }
}

/// Static zero-state Stage-1 per-file execution strategy eliminating runtime mode enums.
pub(super) trait StageOneFileExecutor {
    /// Execute one file step for this static Stage-1 configuration.
    fn step_file<P, I, E, V, R>(
        runner: &StageOneRunner<'_, P, I>,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: usize,
        file: &SourceFile,
    ) -> Result<(), QueryError>
    where
        P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
        I: Instruments,
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder;
}

/// Static Stage-1 executor for compare-only queries (syntax validation without match or extract).
pub(super) struct CompareOnlyStage;

impl StageOneFileExecutor for CompareOnlyStage {
    #[inline]
    fn step_file<P, I, E, V, R>(
        runner: &StageOneRunner<'_, P, I>,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: usize,
        file: &SourceFile,
    ) -> Result<(), QueryError>
    where
        P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
        I: Instruments,
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        let input = FileInput {
            path: NameText::from(file.path.0.as_str()),
            source: ByteSlice::from(file.source.0.as_slice()),
        };
        runner.run_compare_only_file(accum, file_index, file, input)
    }
}

/// Static Stage-1 executor running row extraction without ordinary rule matching.
pub(super) struct ExtractOnlyStage;

impl StageOneFileExecutor for ExtractOnlyStage {
    #[inline]
    fn step_file<P, I, E, V, R>(
        runner: &StageOneRunner<'_, P, I>,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: usize,
        file: &SourceFile,
    ) -> Result<(), QueryError>
    where
        P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
        I: Instruments,
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        let plan = ExtractPlan::Extract(runner.sealed.extract());
        runner.run_session_file(accum, file_index, file, plan, |stats| {
            stats.files_extracted = stats.files_extracted.saturating_add(1_usize);
        })
    }
}

/// Static Stage-1 executor running ordinary rule matching without row extraction.
pub(super) struct MatchOnlyStage;

impl StageOneFileExecutor for MatchOnlyStage {
    #[inline]
    fn step_file<P, I, E, V, R>(
        runner: &StageOneRunner<'_, P, I>,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: usize,
        file: &SourceFile,
    ) -> Result<(), QueryError>
    where
        P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
        I: Instruments,
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        runner.run_session_file(accum, file_index, file, ExtractPlan::None, |stats| {
            stats.files_executed = stats.files_executed.saturating_add(1_usize);
        })
    }
}

/// Static Stage-1 executor running both ordinary matching and row extraction in one session.
pub(super) struct MatchAndExtractStage;

impl StageOneFileExecutor for MatchAndExtractStage {
    #[inline]
    fn step_file<P, I, E, V, R>(
        runner: &StageOneRunner<'_, P, I>,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: usize,
        file: &SourceFile,
    ) -> Result<(), QueryError>
    where
        P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
        I: Instruments,
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        let plan = ExtractPlan::Extract(runner.sealed.extract());
        runner.run_session_file(accum, file_index, file, plan, |stats| {
            stats.files_executed = stats.files_executed.saturating_add(1_usize);
            stats.files_extracted = stats.files_extracted.saturating_add(1_usize);
        })
    }
}
