//! Batch structural query use-case implementation.

use super::errors::QueryError;
use super::interface::QueryUseCase;
use super::types::{
    ActiveProfileRecorder, BatchExecutionStats, BatchPath, DiagnosticStage, FileDiagnostic,
    FileFindings, FileIndex, ProfileRecorder, ProfileRecording, QueryPoint, QueryReport,
    QueryRequest, QuietProfileRecorder, RejectedFile, SourceFile,
};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::FileInput;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::{NameText, SyntaxAcceptance};
use ryo_operators::direct_match::schema::{ExtractPlan, FileExecutionOutcome};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Record one accepted or rejected file execution outcome without redundant path or diagnostic clones.
fn record_file_outcome(
    index: FileIndex,
    path: BatchPath,
    outcome: FileExecutionOutcome,
    files: &mut Vec<FileFindings>,
    rejected_files: &mut Vec<RejectedFile>,
    diagnostics: &mut Vec<FileDiagnostic>,
    stats: &mut BatchExecutionStats,
) -> Result<(), QueryError> {
    if !outcome.hits.is_empty() {
        files.push(FileFindings {
            file_index: index,
            hits: outcome.hits,
        });
    }
    match outcome.acceptance {
        SyntaxAcceptance::Accepted => {
            if !outcome.diagnostics.is_empty() {
                diagnostics.push(FileDiagnostic {
                    file_index: index,
                    path,
                    stage: DiagnosticStage::StageOne,
                    spans: outcome.diagnostics,
                });
            }
            Ok(())
        }
        SyntaxAcceptance::Rejected => {
            stats.files_rejected = stats.files_rejected.saturating_add(1_usize);
            if !outcome.diagnostics.is_empty() {
                diagnostics.push(FileDiagnostic {
                    file_index: index,
                    path: path.clone(),
                    stage: DiagnosticStage::StageOne,
                    spans: outcome.diagnostics.clone(),
                });
            }
            rejected_files.push(RejectedFile {
                file_index: index,
                path,
                diagnostics: outcome.diagnostics,
            });
            Ok(())
        }
        SyntaxAcceptance::Undetermined => Err(QueryError::Walk(WalkError::Library)),
    }
}

/// Record a syntax rejection returned directly as `Err(WalkError::Rejected)`.
fn record_walk_rejection(
    index: FileIndex,
    path: BatchPath,
    rejected_files: &mut Vec<RejectedFile>,
    stats: &mut BatchExecutionStats,
) {
    stats.files_rejected = stats.files_rejected.saturating_add(1_usize);
    rejected_files.push(RejectedFile {
        file_index: index,
        path,
        diagnostics: Vec::new(),
    });
}

/// Orchestrate sequential quiet or profiled batch execution over an injected `ExecuteServicePort`.
#[derive(Debug)]
pub(super) struct QueryUseCaseImpl<E: ExecuteServicePort, I: Instruments> {
    /// Zero-copy per-file execution engine bound to one compiled program.
    engine: E,
    /// Instrumentation recorder selected at composition.
    instruments: I,
}

impl<E: ExecuteServicePort, I: Instruments> QueryUseCaseImpl<E, I> {
    /// Bind the execution engine and instrumentation recorder.
    pub(super) const fn new(engine: E, instruments: I) -> Self {
        Self {
            engine,
            instruments,
        }
    }

    /// Run the batch sequentially under static profiling strategy `R`, preserving hits and diagnostics.
    fn execute_batch_with<R>(
        &mut self,
        source_files: Vec<SourceFile>,
    ) -> Result<QueryReport, QueryError>
    where
        R: ProfileRecorder,
    {
        let mut files = Vec::new();
        let mut rejected_files = Vec::new();
        let mut diagnostics = Vec::new();
        let mut stats = BatchExecutionStats::zero();
        let mut unused_rows = Vec::new();
        let mut profile = R::new_worker_state(&self.engine)?;

        for (index, file) in source_files.into_iter().enumerate() {
            let input = FileInput {
                path: NameText::from(file.path.0.as_str()),
                source: ByteSlice::from(file.source.0.as_slice()),
            };
            unused_rows.clear();
            let eval_step = catch_unwind(AssertUnwindSafe(|| {
                let sink = R::sink(&mut profile);
                self.engine
                    .execute_and_extract(ExtractPlan::None, input, sink, &mut unused_rows)
            }));
            let Ok(eval_result) = eval_step else {
                return Err(QueryError::WorkerPanicked);
            };
            stats.files_executed = stats.files_executed.saturating_add(1_usize);
            match eval_result {
                Ok(outcome) => record_file_outcome(
                    FileIndex(index),
                    file.path,
                    outcome,
                    &mut files,
                    &mut rejected_files,
                    &mut diagnostics,
                    &mut stats,
                )?,
                Err(WalkError::Rejected) => record_walk_rejection(
                    FileIndex(index),
                    file.path,
                    &mut rejected_files,
                    &mut stats,
                ),
                Err(err) => return Err(QueryError::Walk(err)),
            }
        }
        Ok(QueryReport {
            files,
            rejected_files,
            diagnostics,
            stats,
            profile: R::finish([profile]),
        })
    }

    /// Dispatch once at the request boundary to a monomorphized static profiling strategy.
    fn execute_batch(&mut self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        if request.files.is_empty() {
            return Err(QueryError::EmptyFiles);
        }
        match request.recording {
            ProfileRecording::Off => self.execute_batch_with::<QuietProfileRecorder>(request.files),
            ProfileRecording::On => self.execute_batch_with::<ActiveProfileRecorder>(request.files),
        }
    }
}

impl<E: ExecuteServicePort, I: Instruments> QueryUseCase for QueryUseCaseImpl<E, I> {
    fn query(&mut self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        let start = self.instruments.enter(PointName::from(QueryPoint::Run));
        let rows_in = u64::try_from(request.files.len()).unwrap_or(u64::MAX);
        let verdict = self.execute_batch(request);
        let rows_out = match &verdict {
            Ok(report) => u64::try_from(report.files.len()).unwrap_or(u64::MAX),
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
