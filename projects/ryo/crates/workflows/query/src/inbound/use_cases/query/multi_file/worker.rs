//! Per-worker Stage-1 session execution for multi-file queries on the shared LPT scheduler.

use super::super::constants::usize_to_u64;
use super::super::errors::QueryError;
use super::super::scheduler::{ScheduledWorkload, WorkerClaim, WorkerFailure};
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
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::{ByteSpan, Flag, NameText, SyntaxAcceptance};
use ryo_operators::compare::schema::ExtractedRow;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{ExtractPlan, FileContext, ScreenMode};
use std::cell::Cell;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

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
    pub(super) failure: WorkerFailure,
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
            failure: WorkerFailure::Unindexed(QueryError::WorkerPanicked),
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
pub(super) struct MultiWorkerAccum<
    E: ExecuteServicePort,
    V: DirectMatchServicePort,
    R: ProfileRecorder,
> {
    /// Stateless execution engine instantiated internally from the sealed multi-file query.
    engine: E,
    /// Per-worker reusable execution engine scratch buffers.
    engine_scratch: E::Scratch,
    /// Canonical diagnostic validator invoked only when pre-parse screening skipped `open_tree` in comparison mode.
    validator: V,
    /// Per-worker reusable diagnostic validator scratch buffers.
    validator_scratch: V::Scratch,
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
}

/// Execution path invoking canonical syntax validation for a single file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ValidationOrigin {
    /// File was screened out before parsing during Stage-1 match/extract execution.
    AfterScreen,
    /// Query has no Stage-1 match or extract clauses (compare-only execution).
    CompareOnly,
}

/// Stage-1 multi-file workload scheduled on the shared LPT work-stealing pool and 96 MiB budget.
pub(super) struct StageOneWorkload<'a, P, I, S, R> {
    /// Sealed 2-stage executable owning match, extract, compare programs, and provider.
    sealed: &'a SealedMultiFileQuery<P>,
    /// Instrumentation recorder cloned into each worker engine.
    instruments: &'a I,
    /// Ordered batch source files.
    files: &'a [SourceFile],
    /// Static Stage-1 execution strategy marker.
    stage_mode: PhantomData<fn() -> S>,
    /// Static profiling strategy marker.
    profile_mode: PhantomData<fn() -> R>,
}

impl<'a, P, I, S, R> StageOneWorkload<'a, P, I, S, R>
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    I: Instruments,
{
    /// Construct a Stage-1 multi-file workload bound to `sealed` and `files`.
    pub(super) const fn new(
        sealed: &'a SealedMultiFileQuery<P>,
        instruments: &'a I,
        files: &'a [SourceFile],
    ) -> Self {
        Self {
            sealed,
            instruments,
            files,
            stage_mode: PhantomData,
            profile_mode: PhantomData,
        }
    }

    /// Force canonical syntax validation once for a screened or compare-only file.
    fn validate_file_syntax<E, V>(
        &self,
        accum: &mut MultiWorkerAccum<E, V, R>,
        input: FileInput<'_>,
        origin: ValidationOrigin,
    ) -> Result<(SyntaxAcceptance, Vec<ByteSpan>), QueryError>
    where
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        let diag_step = catch_unwind(AssertUnwindSafe(|| {
            accum.validator.execute(
                &mut accum.validator_scratch,
                self.sealed.empty_program(),
                FileContext::from(input.path),
                input.source,
                ScreenMode::Diagnosed,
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
            Ok(outcome) => Ok((outcome.acceptance, outcome.diagnostics)),
            Err(WalkError::Rejected) => Ok((SyntaxAcceptance::Rejected, Vec::new())),
            Err(err) => Err(QueryError::Walk(err)),
        }
    }

    /// Validate one file's syntax in compare-only execution so rejected files are excluded from Stage 2.
    fn run_compare_only_file<E, V>(
        &self,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: FileIndex,
        file: &SourceFile,
        input: FileInput<'_>,
    ) -> Result<(), QueryError>
    where
        E: ExecuteServicePort,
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
                        file_index,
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
                        file_index,
                        path: file.path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: diagnostics.as_slice().to_vec(),
                    });
                }
                accum.rejected_files.push(RejectedFile {
                    file_index,
                    path: file.path.clone(),
                    diagnostics,
                });
                Ok(())
            }
            SyntaxAcceptance::Undetermined => Err(QueryError::Walk(WalkError::Library)),
        }
    }

    /// Evaluate Stage-1 matching and/or extraction for one file in ONE provider session.
    fn run_session_file<E, V, A>(
        &self,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: FileIndex,
        file: &SourceFile,
        run_extract: Flag,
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
            let extract_plan = if run_extract == Flag::Raised {
                ExtractPlan::Extract {
                    program: self.sealed.extract(),
                    rows: &mut accum.row_scratch,
                }
            } else {
                ExtractPlan::None
            };
            accum
                .engine
                .execute_and_extract(&mut accum.engine_scratch, extract_plan, input, sink)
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
                        file_index,
                        hits: outcome.hits,
                    });
                }
                match outcome.acceptance {
                    SyntaxAcceptance::Accepted => {
                        if !outcome.diagnostics.is_empty() {
                            accum.diagnostics.push(FileDiagnostic {
                                file_index,
                                path: file.path.clone(),
                                stage: DiagnosticStage::StageOne,
                                spans: outcome.diagnostics,
                            });
                        }
                        let row_count = accum.row_scratch.len();
                        accum.stats.rows_extracted =
                            accum.stats.rows_extracted.saturating_add(row_count);
                        for (row_ord, row) in accum.row_scratch.drain(..).enumerate() {
                            accum.extracted.push((file_index, row_ord, row));
                        }
                        Ok(())
                    }
                    SyntaxAcceptance::Rejected => {
                        accum.row_scratch.clear();
                        accum.stats.files_rejected =
                            accum.stats.files_rejected.saturating_add(1_usize);
                        if !outcome.diagnostics.is_empty() {
                            accum.diagnostics.push(FileDiagnostic {
                                file_index,
                                path: file.path.clone(),
                                stage: DiagnosticStage::StageOne,
                                spans: outcome.diagnostics.as_slice().to_vec(),
                            });
                        }
                        accum.rejected_files.push(RejectedFile {
                            file_index,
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
                    file_index,
                    path: file.path.clone(),
                    diagnostics: Vec::new(),
                });
                Ok(())
            }
            Err(err) => Err(QueryError::Walk(err)),
        }
    }
}

impl<P, I, S, R> ScheduledWorkload for StageOneWorkload<'_, P, I, S, R>
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    I: Instruments,
    S: StageOneFileExecutor,
    R: ProfileRecorder,
{
    type Output = MultiWorkerOutput<R>;

    fn estimated_bytes(&self, file_index: usize) -> u64 {
        match self.files.get(file_index) {
            Some(file) => usize_to_u64(file.source.0.len()),
            None => 0_u64,
        }
    }

    fn run_worker(&self, claim: &WorkerClaim<'_, Self>) -> Self::Output {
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
        let engine_scratch = engine.new_scratch();
        let validator_scratch = validator.new_scratch();
        let profile = R::new_program_state(self.sealed.worker_match_program());
        let mut accum = MultiWorkerAccum::<_, _, R> {
            engine,
            engine_scratch,
            validator,
            validator_scratch,
            opened,
            profile,
            findings: Vec::new(),
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            extracted: Vec::new(),
            row_scratch: Vec::new(),
            stats: MultiFileExecutionStats::zero(),
        };
        let failure = claim.run_steal_loop(|file_index, budget| {
            let Some(file) = self.files.get(file_index.0) else {
                return Ok(());
            };
            let permit = budget.acquire(usize_to_u64(file.source.0.len()));
            let step_res = S::step_file(self, &mut accum, file_index, file);
            drop(permit);
            step_res
        });
        MultiWorkerOutput {
            findings: accum.findings,
            rejected_files: accum.rejected_files,
            diagnostics: accum.diagnostics,
            extracted: accum.extracted,
            stats: accum.stats,
            profile: accum.profile,
            failure,
        }
    }

    fn panicked_worker() -> Self::Output {
        MultiWorkerOutput::panicked()
    }
}

/// Static zero-state Stage-1 per-file execution strategy eliminating runtime mode enums.
pub(super) trait StageOneFileExecutor: Sized {
    /// Execute one file step for this static Stage-1 configuration.
    fn step_file<P, I, E, V, R>(
        workload: &StageOneWorkload<'_, P, I, Self, R>,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: FileIndex,
        file: &SourceFile,
    ) -> Result<(), QueryError>
    where
        P: SyntaxTreeProviderServicePort + Send + Sync,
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
        workload: &StageOneWorkload<'_, P, I, Self, R>,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: FileIndex,
        file: &SourceFile,
    ) -> Result<(), QueryError>
    where
        P: SyntaxTreeProviderServicePort + Send + Sync,
        I: Instruments,
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        let input = FileInput {
            path: NameText::from(file.path.0.as_str()),
            source: ByteSlice::from(file.source.0.as_slice()),
        };
        workload.run_compare_only_file(accum, file_index, file, input)
    }
}

/// Static Stage-1 executor running row extraction without ordinary rule matching.
pub(super) struct ExtractOnlyStage;

impl StageOneFileExecutor for ExtractOnlyStage {
    #[inline]
    fn step_file<P, I, E, V, R>(
        workload: &StageOneWorkload<'_, P, I, Self, R>,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: FileIndex,
        file: &SourceFile,
    ) -> Result<(), QueryError>
    where
        P: SyntaxTreeProviderServicePort + Send + Sync,
        I: Instruments,
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        workload.run_session_file(accum, file_index, file, Flag::Raised, |stats| {
            stats.files_extracted = stats.files_extracted.saturating_add(1_usize);
        })
    }
}

/// Static Stage-1 executor running ordinary rule matching without row extraction.
pub(super) struct MatchOnlyStage;

impl StageOneFileExecutor for MatchOnlyStage {
    #[inline]
    fn step_file<P, I, E, V, R>(
        workload: &StageOneWorkload<'_, P, I, Self, R>,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: FileIndex,
        file: &SourceFile,
    ) -> Result<(), QueryError>
    where
        P: SyntaxTreeProviderServicePort + Send + Sync,
        I: Instruments,
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        workload.run_session_file(accum, file_index, file, Flag::Lowered, |stats| {
            stats.files_executed = stats.files_executed.saturating_add(1_usize);
        })
    }
}

/// Static Stage-1 executor running both ordinary matching and row extraction in one session.
pub(super) struct MatchAndExtractStage;

impl StageOneFileExecutor for MatchAndExtractStage {
    #[inline]
    fn step_file<P, I, E, V, R>(
        workload: &StageOneWorkload<'_, P, I, Self, R>,
        accum: &mut MultiWorkerAccum<E, V, R>,
        file_index: FileIndex,
        file: &SourceFile,
    ) -> Result<(), QueryError>
    where
        P: SyntaxTreeProviderServicePort + Send + Sync,
        I: Instruments,
        E: ExecuteServicePort,
        V: DirectMatchServicePort,
        R: ProfileRecorder,
    {
        workload.run_session_file(accum, file_index, file, Flag::Raised, |stats| {
            stats.files_executed = stats.files_executed.saturating_add(1_usize);
            stats.files_extracted = stats.files_extracted.saturating_add(1_usize);
        })
    }
}
