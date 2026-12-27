//! Deterministic sealed query fixtures and request data for batch query contract tests.

use super::super::sealed::SealedQuery;
use super::super::types::{
    BatchBytes, BatchExecutionStats, BatchPath, CacheLoadOutcome, DiagnosticStage, FileDiagnostic,
    FileFindings, FileIndex, ProfileRecording, QueryReport, QueryRequest, RecordedProfile,
    RejectedFile, SourceFile,
};
use super::{MockSyntaxProvider, compile_sealed_query};
use ryo_language::{ByteSpan, KindBits, Offset};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};

/// Deterministic hit emitted for the 4-byte `b"body"` root `module` node.
pub(crate) fn sample_hit() -> DirectHit {
    DirectHit {
        rule: RuleOrdinal(0_usize),
        id: NodeIdentity {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
            kind: KindBits::from(0_u16),
        },
        start: Offset::from(0_u32),
        end: Offset::from(4_u32),
    }
}

/// Build a canonical [`SealedQuery`] matching root `module` nodes on `MockSyntaxProvider`.
pub(crate) fn stub_sealed_query() -> SealedQuery<MockSyntaxProvider> {
    compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-contract",
        &[("r0", "match m: module; emit m;")],
        &[],
    )
}

/// Build a canonical [`SealedQuery`] backed by a provider that always fails with `WalkError::Library`.
pub(crate) fn failing_sealed_query() -> SealedQuery<MockSyntaxProvider> {
    compile_sealed_query(
        MockSyntaxProvider::always_failing(),
        "demo-contract-fail",
        &[("r0", "match m: module; emit m;")],
        &[],
    )
}

/// Build a valid quiet batch request with one matching file and one rejected empty file.
pub(crate) fn quiet_request() -> QueryRequest {
    QueryRequest {
        files: vec![
            SourceFile {
                path: BatchPath(String::from("a.txt")),
                source: BatchBytes(b"body".to_vec()),
            },
            SourceFile {
                path: BatchPath(String::from("empty.txt")),
                source: BatchBytes(Vec::new()),
            },
        ],
        recording: ProfileRecording::Off,
    }
}

/// Build an empty batch request that must be refused.
pub(crate) fn empty_request() -> QueryRequest {
    QueryRequest {
        files: Vec::new(),
        recording: ProfileRecording::Off,
    }
}

/// Independent expected report for `quiet_request()`.
pub(crate) fn expected_quiet_report() -> QueryReport {
    let diag = ByteSpan {
        start: Offset::from(0_u32),
        end: Offset::from(0_u32),
    };
    QueryReport {
        files: vec![FileFindings {
            file_index: FileIndex(0_usize),
            hits: vec![sample_hit()],
        }],
        rejected_files: vec![RejectedFile {
            file_index: FileIndex(1_usize),
            path: BatchPath(String::from("empty.txt")),
            diagnostics: vec![diag],
        }],
        diagnostics: vec![FileDiagnostic {
            file_index: FileIndex(1_usize),
            path: BatchPath(String::from("empty.txt")),
            stage: DiagnosticStage::StageOne,
            spans: vec![diag],
        }],
        live_file_indices: vec![FileIndex(0_usize), FileIndex(1_usize)],
        replayed_file_indices: Vec::new(),
        stats: BatchExecutionStats {
            files_executed: 2_usize,
            files_from_cache: 0_usize,
            files_rejected: 1_usize,
            files_rejected_live: 1_usize,
        },
        cache_load: CacheLoadOutcome::Disabled,
        profile: RecordedProfile::Off,
    }
}
