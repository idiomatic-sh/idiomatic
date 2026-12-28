//! Multi-file 2-stage batch query orchestration (single-session Stage-1 + Stage-2 comparison).

mod worker;

use self::worker::{
    CompareOnlyStage, ExtractOnlyStage, MatchAndExtractStage, MatchOnlyStage, MergedStageOneOutput,
    StageOneWorkload,
};
use super::errors::QueryError;
use super::hosted_validate::{
    build_accepted_files_table, filter_hosted_for_rejected, validate_relations,
};
use super::scheduler::{WorkerFailure, run_scheduled_pool};
use super::sealed::{CompiledStageOneMatch, SealedMultiFileQuery};
use super::types::{
    ActiveProfileRecorder, BatchPath, ExecutionWorkers, FileDiagnostic, FileFindings,
    ProfileRecorder, ProfileRecording, QueryPoint, QuietProfileRecorder, RecordedProfile,
    RejectedFile, SourceFile,
};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_operators::compare::errors::CompareExecError;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::schema::{CompareHit, ExtractedRow, RelationTable};
use std::collections::BTreeSet;

/// Reserved built-in relation name populated from the accepted input file list.
pub(super) const BUILTIN_FILES_RELATION: &str = "files";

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

/// Lightweight metadata for an additional corpus file exposed in the built-in `files` table
/// without being parsed by this provider's Stage-1 syntax tree parser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorpusFileMeta {
    /// Repository-relative UTF-8 path of the file.
    pub path: BatchPath,
    /// Logical line count using the canonical Stage-1 `FileLines` line-start definition.
    pub lines: u64,
    /// Exact source byte length.
    pub bytes: usize,
}

/// Multi-file 2-stage query request carrying source files, hosted tables, and rejection policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiFileRequest {
    /// Ordered repository source files to evaluate in Stage 1.
    pub files: Vec<SourceFile>,
    /// Additional corpus files (e.g., other languages) exposed in the built-in `files` table.
    pub additional_files: Vec<CorpusFileMeta>,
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
    fn query_multi(&self, request: MultiFileRequest) -> Result<MultiFileReport, MultiFileError>;
}

/// Count logical lines using the canonical Stage-1 `FileLines` line-start definition.
#[must_use]
pub fn count_logical_lines(bytes: &[u8]) -> u64 {
    super::hosted_validate::count_lines(bytes)
}

/// Count logical lines using the canonical Stage-1 `FileLines` line-start definition.
#[cfg(test)]
pub(super) fn count_lines(bytes: &[u8]) -> u64 {
    count_logical_lines(bytes)
}

/// Sort Stage-1 merged findings, rejections, diagnostics, and extracted rows deterministically.
///
/// Kept non-generic so `core::slice::sort` is instantiated once instead of once per `(P, C, I, R)`.
fn sort_stage_one_outputs(
    findings: &mut [FileFindings],
    rejected_files: &mut [RejectedFile],
    diagnostics: &mut [FileDiagnostic],
    extracted: &mut [(super::types::FileIndex, usize, ExtractedRow)],
) {
    findings.sort_unstable_by_key(|entry| entry.file_index);
    rejected_files.sort_unstable_by_key(|entry| entry.file_index);
    diagnostics.sort_unstable_by_key(|entry| entry.file_index);
    extracted.sort_unstable_by_key(|(idx, row_ord, _)| (*idx, *row_ord));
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
    P: SyntaxTreeProviderServicePort + Send + Sync,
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
        let outputs = match (
            self.sealed.stage_one_match(),
            self.sealed.extract().is_empty(),
        ) {
            (CompiledStageOneMatch::Absent, Flag::Raised) => {
                let workload = StageOneWorkload::<P, I, CompareOnlyStage, R>::new(
                    &self.sealed,
                    &self.instruments,
                    files,
                );
                run_scheduled_pool(&workload, files.len(), self.workers)
            }
            (CompiledStageOneMatch::Absent, Flag::Lowered) => {
                let workload = StageOneWorkload::<P, I, ExtractOnlyStage, R>::new(
                    &self.sealed,
                    &self.instruments,
                    files,
                );
                run_scheduled_pool(&workload, files.len(), self.workers)
            }
            (CompiledStageOneMatch::Present(_), Flag::Raised) => {
                let workload = StageOneWorkload::<P, I, MatchOnlyStage, R>::new(
                    &self.sealed,
                    &self.instruments,
                    files,
                );
                run_scheduled_pool(&workload, files.len(), self.workers)
            }
            (CompiledStageOneMatch::Present(_), Flag::Lowered) => {
                let workload = StageOneWorkload::<P, I, MatchAndExtractStage, R>::new(
                    &self.sealed,
                    &self.instruments,
                    files,
                );
                run_scheduled_pool(&workload, files.len(), self.workers)
            }
        };
        let mut merged_failure = WorkerFailure::None;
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
            WorkerFailure::None => {}
            WorkerFailure::Indexed { error, .. } | WorkerFailure::Unindexed(error) => {
                return Err(MultiFileError::Query(error));
            }
        }
        sort_stage_one_outputs(
            &mut findings,
            &mut rejected_files,
            &mut diagnostics,
            &mut extracted,
        );
        Ok(MergedStageOneOutput {
            findings,
            rejected_files,
            diagnostics,
            extracted,
            stats,
            profile: R::finish(worker_profiles),
        })
    }

    /// Execute Stage 1 over `request.files` and Stage 2 over accepted extracted + built-in + hosted tables.
    fn execute_multi(&self, request: MultiFileRequest) -> Result<MultiFileReport, MultiFileError> {
        validate_relations(
            self.sealed.extract(),
            self.sealed.expected_hosted_schemas(),
            &request.hosted_tables,
            &request.files,
            &request.additional_files,
        )?;
        let mut stage_one = match request.recording {
            ProfileRecording::Off => {
                self.collect_stage_one_with::<QuietProfileRecorder>(&request.files)?
            }
            ProfileRecording::On => {
                self.collect_stage_one_with::<ActiveProfileRecorder>(&request.files)?
            }
        };
        for file_findings in &mut stage_one.findings {
            self.remap_file_findings(file_findings);
        }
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
                &request.additional_files,
                &rejected_indices,
            )?);
            tables.extend(filter_hosted_for_rejected(
                request.hosted_tables,
                &rejected_paths,
            ));
            let mut hits = self
                .compare_service
                .execute(self.sealed.compare(), &tables)?;
            for hit in &mut hits {
                hit.rule.0 = self.sealed.map_compare_rule(hit.rule.0);
            }
            hits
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

    /// Remap Stage-1 compact rule ordinals back to their original multi-rule pack ordinals.
    fn remap_file_findings(&self, file_findings: &mut FileFindings) {
        for hit in &mut file_findings.hits {
            hit.rule.0 = self.sealed.map_match_rule(hit.rule.0);
        }
    }
}

impl<P, C, I> MultiFileQueryUseCase for MultiFileQueryUseCaseImpl<P, C, I>
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    C: CompareServicePort,
    I: Instruments,
{
    fn query_multi(&self, request: MultiFileRequest) -> Result<MultiFileReport, MultiFileError> {
        let start = self.instruments.enter(PointName::from(QueryPoint::Run));
        let rows_in = super::constants::usize_to_u64(request.files.len());
        let verdict = self.execute_multi(request);
        let rows_out = match &verdict {
            Ok(report) => super::constants::usize_to_u64(
                report.files.len().saturating_add(report.compare_hits.len()),
            ),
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
