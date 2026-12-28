//! In-memory loader and collecting sink adapting `QueryUseCase::query` onto the canonical streaming pool.

use super::errors::QueryError;
use super::interface::{FileLoaderPort, QuerySinkPort};
use super::types::{
    BatchBytes, BatchPath, DiagnosticStage, FileContextMeta, FileDelivery, FileDiagnostic,
    FileFindings, FileIndex, LoadedSourceFile, RejectedFile, SourceFile, StreamFileEntry,
};
use ryo_language::SyntaxAcceptance;
use ryo_operators::direct_match::schema::DirectHit;
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

/// Stealable in-memory source slot releasing raw bytes immediately once claimed by a worker.
pub(super) struct InMemoryFileLoader {
    /// Per-file owned byte buffers swapped out once on worker claim.
    slots: Vec<Mutex<Vec<u8>>>,
}

impl InMemoryFileLoader {
    /// Convert a `Vec<SourceFile>` into streaming metadata entries plus a zero-copy in-memory loader.
    pub(super) fn from_sources(files: Vec<SourceFile>) -> (Vec<StreamFileEntry>, Self) {
        let mut entries = Vec::with_capacity(files.len());
        let mut slots = Vec::with_capacity(files.len());
        for file in files {
            let len = super::constants::usize_to_u64(file.source.0.len());
            entries.push(StreamFileEntry {
                path: file.path,
                estimated_bytes: len,
            });
            slots.push(Mutex::new(file.source.0));
        }
        (entries, Self { slots })
    }
}

impl FileLoaderPort for InMemoryFileLoader {
    fn load_file(
        &self,
        index: FileIndex,
        _path: &BatchPath,
    ) -> Result<LoadedSourceFile, QueryError> {
        let Some(slot) = self.slots.get(index.0) else {
            return Err(QueryError::LoaderFailed);
        };
        let bytes = {
            let mut guard = slot.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *guard)
        };
        Ok(LoadedSourceFile {
            source: BatchBytes(bytes),
            meta: FileContextMeta::standard(),
        })
    }
}

/// Synchronized output collections accumulated for non-streaming `QueryUseCase::query`.
struct CollectedOutput {
    /// Partial mid-file hit chunks staged before a mega-hit file completes.
    partial_hits: BTreeMap<FileIndex, Vec<DirectHit>>,
    /// Non-empty per-file findings.
    findings: Vec<FileFindings>,
    /// Parser-rejected files.
    rejected_files: Vec<RejectedFile>,
    /// Collected diagnostics tagged with Stage-1 execution.
    diagnostics: Vec<FileDiagnostic>,
}

/// Canonical `QuerySinkPort` collecting per-file deliveries into deterministic `QueryReport` vectors.
pub(super) struct CollectingSink {
    /// Guarded output buffers.
    state: Mutex<CollectedOutput>,
}

impl CollectingSink {
    /// Create an empty collecting sink.
    pub(super) const fn new() -> Self {
        Self {
            state: Mutex::new(CollectedOutput {
                partial_hits: BTreeMap::new(),
                findings: Vec::new(),
                rejected_files: Vec::new(),
                diagnostics: Vec::new(),
            }),
        }
    }

    /// Sort collected findings, rejections, and diagnostics deterministically by `FileIndex`.
    pub(super) fn into_sorted(self) -> (Vec<FileFindings>, Vec<RejectedFile>, Vec<FileDiagnostic>) {
        let mut out = self
            .state
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        out.findings.sort_unstable_by_key(|entry| entry.file_index);
        out.rejected_files
            .sort_unstable_by_key(|entry| entry.file_index);
        out.diagnostics
            .sort_unstable_by_key(|entry| entry.file_index);
        (out.findings, out.rejected_files, out.diagnostics)
    }
}

impl QuerySinkPort for CollectingSink {
    fn on_file_chunk(&self, file_index: FileIndex, hits: &[DirectHit]) -> Result<(), QueryError> {
        if hits.is_empty() {
            return Ok(());
        }
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        guard
            .partial_hits
            .entry(file_index)
            .or_default()
            .extend_from_slice(hits);
        Ok(())
    }

    fn on_file(&self, delivery: FileDelivery) -> Result<(), QueryError> {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let hits = match guard.partial_hits.remove(&delivery.file_index) {
            Some(mut prior) => {
                prior.extend(delivery.hits);
                prior
            }
            None => delivery.hits,
        };
        if !hits.is_empty() {
            guard.findings.push(FileFindings {
                file_index: delivery.file_index,
                hits,
            });
        }
        match delivery.acceptance {
            SyntaxAcceptance::Accepted => {
                if !delivery.diagnostics.is_empty() {
                    guard.diagnostics.push(FileDiagnostic {
                        file_index: delivery.file_index,
                        path: delivery.path,
                        stage: DiagnosticStage::StageOne,
                        spans: delivery.diagnostics,
                    });
                }
            }
            SyntaxAcceptance::Rejected => {
                if !delivery.diagnostics.is_empty() {
                    let mut copied_spans = Vec::with_capacity(delivery.diagnostics.len());
                    copied_spans.extend_from_slice(&delivery.diagnostics);
                    guard.diagnostics.push(FileDiagnostic {
                        file_index: delivery.file_index,
                        path: BatchPath(String::from(delivery.path.0.as_str())),
                        stage: DiagnosticStage::StageOne,
                        spans: copied_spans,
                    });
                }
                guard.rejected_files.push(RejectedFile {
                    file_index: delivery.file_index,
                    path: delivery.path,
                    diagnostics: delivery.diagnostics,
                });
            }
            SyntaxAcceptance::Undetermined => return Err(QueryError::SinkFailed),
        }
        Ok(())
    }
}
