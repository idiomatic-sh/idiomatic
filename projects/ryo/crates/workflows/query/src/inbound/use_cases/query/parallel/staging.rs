//! Zero-duplication worker staging buffers sharing `Arc` slices with the warm cache until flush.

use super::super::types::{
    BatchPath, DiagnosticStage, FileDiagnostic, FileFindings, FileIndex, RejectedFile, SourceFile,
};
use ryo_language::ByteSpan;
use ryo_operators::direct_match::schema::DirectHit;
use std::sync::{Arc, Mutex, PoisonError};

/// Owned work-queue slot releasing raw source bytes as soon as the claiming worker finishes parsing.
pub(super) struct WorkItem {
    /// Repository-relative UTF-8 file path.
    pub(super) path: BatchPath,
    /// Exact byte length of the source buffer before it is taken by its worker.
    pub(super) len: usize,
    /// Source bytes moved out once by the single worker that claims this index.
    source: Mutex<Vec<u8>>,
}

impl WorkItem {
    /// Wrap a batch [`SourceFile`] into a stealable work slot without copying source bytes.
    pub(super) fn from_source(file: SourceFile) -> Self {
        let len = file.source.0.len();
        Self {
            path: file.path,
            len,
            source: Mutex::new(file.source.0),
        }
    }

    /// Move the raw source bytes out of this slot so they can be dropped immediately after parsing.
    pub(super) fn take_source(&self) -> Vec<u8> {
        let mut guard = self.source.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *guard)
    }
}

/// Worker-local finding payload avoiding hit-vector duplication while warm cache updates are live.
pub(super) enum StagedHits {
    /// Uncached live hits moved zero-copy into the final report.
    Owned(Vec<DirectHit>),
    /// Cached or cache-bound hits shared via `Arc<[DirectHit]>` until cache flush drops its handle.
    Shared(Arc<[DirectHit]>),
}

impl StagedHits {
    /// Materialize owned `Vec<DirectHit>` after cache flush has released its shared handle.
    fn into_vec(self) -> Vec<DirectHit> {
        match self {
            Self::Owned(hits) => hits,
            Self::Shared(hits) => hits.to_vec(),
        }
    }
}

/// Worker-local diagnostic span payload avoiding duplication while warm cache updates are live.
pub(super) enum StagedSpans {
    /// Uncached live spans moved zero-copy into the final report.
    Owned(Vec<ByteSpan>),
    /// Shared spans referencing the same allocation as the warm cache entry.
    Shared(Arc<[ByteSpan]>),
}

impl StagedSpans {
    /// Materialize owned `Vec<ByteSpan>` after cache flush has released its shared handle.
    fn into_vec(self) -> Vec<ByteSpan> {
        match self {
            Self::Owned(spans) => spans,
            Self::Shared(spans) => spans.to_vec(),
        }
    }
}

/// Staged per-file findings held by a worker before deterministic ordering and final materialization.
pub(super) struct StagedFindings {
    /// Zero-based index of the file in the batch request.
    pub(super) file_index: FileIndex,
    /// Owned or `Arc`-shared structural hits for this file.
    pub(super) hits: StagedHits,
}

impl StagedFindings {
    /// Convert into public [`FileFindings`], dropping any shared `Arc` immediately per file.
    pub(super) fn into_public(self) -> FileFindings {
        FileFindings {
            file_index: self.file_index,
            hits: self.hits.into_vec(),
        }
    }
}

/// Staged per-file diagnostics held by a worker before deterministic ordering and materialization.
pub(super) struct StagedDiagnostic {
    /// Zero-based index of the file in the batch request.
    pub(super) file_index: FileIndex,
    /// Repository-relative UTF-8 path of the file.
    pub(super) path: BatchPath,
    /// Execution stage that emitted these diagnostics.
    pub(super) stage: DiagnosticStage,
    /// Owned or `Arc`-shared diagnostic byte spans.
    pub(super) spans: StagedSpans,
}

impl StagedDiagnostic {
    /// Convert into public [`FileDiagnostic`], dropping any shared `Arc` immediately per file.
    pub(super) fn into_public(self) -> FileDiagnostic {
        FileDiagnostic {
            file_index: self.file_index,
            path: self.path,
            stage: self.stage,
            spans: self.spans.into_vec(),
        }
    }
}

/// Staged rejected-file record held by a worker before deterministic ordering and materialization.
pub(super) struct StagedRejected {
    /// Zero-based index of the rejected file in the batch request.
    pub(super) file_index: FileIndex,
    /// Repository-relative UTF-8 path of the rejected file.
    pub(super) path: BatchPath,
    /// Owned or `Arc`-shared parser syntax diagnostic spans.
    pub(super) diagnostics: StagedSpans,
}

impl StagedRejected {
    /// Convert into public [`RejectedFile`], dropping any shared `Arc` immediately per file.
    pub(super) fn into_public(self) -> RejectedFile {
        RejectedFile {
            file_index: self.file_index,
            path: self.path,
            diagnostics: self.diagnostics.into_vec(),
        }
    }
}
