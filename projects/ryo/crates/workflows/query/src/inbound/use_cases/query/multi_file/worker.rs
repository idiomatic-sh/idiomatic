//! Per-worker Stage-1 failure tracking, output collection, and validation state for multi-file queries.

use super::super::errors::QueryError;
use super::super::sealed::TreeOpenStatus;
use super::super::types::{
    FileDiagnostic, FileFindings, FileIndex, ProfileRecorder, RecordedProfile, RejectedFile,
};
use super::MultiFileExecutionStats;
use ryo_operators::compare::schema::ExtractedRow;
use std::cell::Cell;
use std::rc::Rc;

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
    pub(super) fn record_indexed(&mut self, file_index: FileIndex, error: QueryError) {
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
    pub(super) fn panicked() -> Self {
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
    pub(super) engine: E,
    /// Canonical diagnostic validator invoked only when pre-parse screening skipped `open_tree` in comparison mode.
    pub(super) validator: V,
    /// Shared worker-local status updated whenever `engine` invoked `open_tree` for the current file.
    pub(super) opened: Rc<Cell<TreeOpenStatus>>,
    /// Worker-local execution profile state selected statically by `R`.
    pub(super) profile: R::State,
    /// Emitted Stage-1 findings.
    pub(super) findings: Vec<FileFindings>,
    /// Rejected Stage-1 files.
    pub(super) rejected_files: Vec<RejectedFile>,
    /// Diagnostics collected per file.
    pub(super) diagnostics: Vec<FileDiagnostic>,
    /// Extracted Stage-1 summary rows tagged with file index and emission ordinal.
    pub(super) extracted: Vec<(FileIndex, usize, ExtractedRow)>,
    /// Reusable per-file extraction scratch buffer.
    pub(super) row_scratch: Vec<ExtractedRow>,
    /// Worker-local Stage-1 execution counters.
    pub(super) stats: MultiFileExecutionStats,
    /// Earliest fatal error encountered by this worker.
    pub(super) failure: MultiWorkerFailure,
}

/// Execution path invoking canonical syntax validation for a single file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValidationOrigin {
    /// File was screened out before parsing during Stage-1 match/extract execution.
    AfterScreen,
    /// Query has no Stage-1 match or extract clauses (compare-only mode).
    CompareOnly,
}
