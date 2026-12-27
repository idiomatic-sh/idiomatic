//! Composition wiring tests proving `query run` forwards caller-selected workflows.

use super::errors::RunError;
use super::interface::RunEntryServicePort as _;
use super::types::{BatchBytes, BatchPath, ProfileRecording, RunRequest, SourceFile};
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_language::{KindBits, Offset};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchExecutionStats, CacheLoadOutcome, FileFindings, FileIndex, QueryReport, QueryRequest,
    RecordedProfile,
};

/// Extra hit count injected to distinguish baseline and replacement workflows.
type Input = usize;
/// Observed hit count returned by the composed entry.
type Value = usize;
/// Failure returned by the composed entry.
type Failure = RunError;

/// Fake query workflow returning `hit_count` hits on file 0.
struct StubQueryWorkflow {
    /// Number of synthetic hits to return for the first file.
    hit_count: usize,
}

impl StubQueryWorkflow {
    /// Construct a stub workflow emitting `hit_count` hits.
    const fn new(hit_count: usize) -> Self {
        Self { hit_count }
    }
}

impl QueryUseCase for StubQueryWorkflow {
    fn query(&mut self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        if request.files.is_empty() {
            return Err(QueryError::EmptyFiles);
        }
        let hits = (0_usize..self.hit_count)
            .map(|idx| DirectHit {
                rule: RuleOrdinal(idx),
                id: NodeIdentity {
                    start: Offset::from(0_u32),
                    end: Offset::from(4_u32),
                    kind: KindBits::from(1_u16),
                },
                start: Offset::from(0_u32),
                end: Offset::from(4_u32),
            })
            .collect();
        Ok(QueryReport {
            files: vec![FileFindings {
                file_index: FileIndex(0_usize),
                hits,
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            live_file_indices: vec![FileIndex(0_usize)],
            replayed_file_indices: Vec::new(),
            stats: BatchExecutionStats {
                files_executed: 1_usize,
                files_from_cache: 0_usize,
                files_rejected: 0_usize,
                files_rejected_live: 0_usize,
            },
            cache_load: CacheLoadOutcome::Disabled,
            profile: RecordedProfile::Off,
        })
    }
}

/// Composition cases proving substituting the workflow changes the observed hit count.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("baseline_workflow_hit_count"),
        word: Word::Succeeds,
        input: || 1_usize,
        expect: Expect::Value(|| 1_usize),
    },
    Case {
        name: CaseName("replacement_workflow_hit_count"),
        word: Word::Succeeds,
        input: || 2_usize,
        expect: Expect::Value(|| 2_usize),
    },
];

/// Execute `composition::build` with the selected workflow variant.
fn subject(hit_count: Input) -> Result<Value, Failure> {
    let operation = StubQueryWorkflow::new(hit_count);
    let mut entry = super::composition::build(operation);
    let request = RunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    };
    let report = entry.run(request)?;
    Ok(report.files.iter().map(|file| file.hits.len()).sum())
}

#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
}
