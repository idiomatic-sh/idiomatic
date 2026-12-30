//! Composition wiring tests proving `query run` forwards caller-selected workflows.

use super::errors::RunError;
use super::interface::{FileLoaderServicePort, QuerySinkServicePort, RunEntryServicePort as _};
use super::types::{
    BatchBytes, BatchPath, BatchStats, ByteOffset, CacheLoadOutcome, CompiledQuery, FileDelivery,
    FileFindings, FileIndex, HitIdentity, LoadedSourceFile, MatchHit, NodeKindCode,
    ProfileRecording, ProgramFingerprintDigest, RecordedProfile, RuleIndex, RunReport, RunRequest,
    SdkFileCount, SdkHitChunk, SdkRuleCount, SourceFile,
};
use crate::cases::{Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_engine::inbound::use_cases::query::errors::QueryError;
use ryo_engine::inbound::use_cases::query::interface::{
    FileLoaderServicePort as CoreFileLoaderServicePort,
    QuerySinkServicePort as CoreQuerySinkServicePort, QueryUseCase,
};
use ryo_engine::inbound::use_cases::query::types::{
    BatchExecutionStats, BatchPath as CoreBatchPath, CacheLoadOutcome as CoreCacheLoadOutcome,
    CompileMultiRequest, CompilePackRequest, CompiledMultiPack, CompiledPack, FileCount,
    FileDelivery as CoreFileDelivery, FileFindings as CoreFileFindings,
    FileHitChunk as CoreFileHitChunk, FileIndex as CoreFileIndex,
    LoadedSourceFile as CoreLoadedSourceFile, MultiFileReport, MultiFileRequest, QueryReport,
    QueryRequest, RecordedProfile as CoreRecordedProfile, StreamQueryReport, StreamQueryRequest,
};
use ryo_language::{KindBits, Offset};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};

/// No-op core loader used by composition test workflows.
struct StubCoreLoader;

impl CoreFileLoaderServicePort for StubCoreLoader {
    fn load_file(
        &self,
        index: CoreFileIndex,
        path: &CoreBatchPath,
    ) -> Result<CoreLoadedSourceFile, QueryError> {
        if index.0 == usize::MAX || path.0.is_empty() {
            return Err(QueryError::LoaderFailed);
        }
        Err(QueryError::LoaderFailed)
    }
}

/// No-op core sink used by composition test workflows.
struct StubCoreSink;

impl CoreQuerySinkServicePort for StubCoreSink {
    fn on_file_chunk(
        &self,
        file_index: CoreFileIndex,
        hits: CoreFileHitChunk<'_>,
    ) -> Result<(), QueryError> {
        if file_index.0 == usize::MAX && hits.0.is_empty() {
            return Err(QueryError::SinkFailed);
        }
        Ok(())
    }

    fn on_file(&self, delivery: CoreFileDelivery) -> Result<(), QueryError> {
        if delivery.path.0.is_empty() {
            return Err(QueryError::SinkFailed);
        }
        Ok(())
    }
}

impl FileLoaderServicePort for StubCoreLoader {
    fn load_file(&self, index: FileIndex, path: &BatchPath) -> Result<LoadedSourceFile, RunError> {
        if index.0 == usize::MAX || path.0.is_empty() {
            return Err(RunError::LoaderFailed);
        }
        Err(RunError::LoaderFailed)
    }
}

impl QuerySinkServicePort for StubCoreSink {
    fn on_file_chunk(&self, file_index: FileIndex, hits: SdkHitChunk<'_>) -> Result<(), RunError> {
        if file_index.0 == usize::MAX && hits.0.is_empty() {
            return Err(RunError::SinkFailed);
        }
        Ok(())
    }

    fn on_file(&self, delivery: FileDelivery) -> Result<(), RunError> {
        if delivery.delivery_path.0.is_empty() {
            return Err(RunError::SinkFailed);
        }
        Ok(())
    }
}

/// Synthetic hit count emitted by `StubQueryWorkflow`.
#[derive(Clone, Copy)]
struct SyntheticHits(usize);

/// Fake query workflow returning `hit_count` hits on file 0.
struct StubQueryWorkflow {
    /// Number of synthetic hits to return for the first file.
    hit_count: SyntheticHits,
}

impl QueryUseCase for StubQueryWorkflow {
    type Loader = StubCoreLoader;
    type Sink = StubCoreSink;

    fn compile(&self, request: CompilePackRequest) -> Result<CompiledPack, QueryError> {
        match request {
            CompilePackRequest::FromSources { rules, .. } if rules.is_empty() => {
                Err(QueryError::EmptyRulePack)
            }
            CompilePackRequest::FromSources { .. }
            | CompilePackRequest::FromBuilt { .. }
            | CompilePackRequest::FromPlans { .. } => Err(QueryError::PatternPlanFailed),
        }
    }

    fn compile_multi(&self, request: CompileMultiRequest) -> Result<CompiledMultiPack, QueryError> {
        match request {
            CompileMultiRequest::FromSources { rules, .. } if rules.is_empty() => {
                Err(QueryError::EmptyRulePack)
            }
            CompileMultiRequest::FromSources { .. }
            | CompileMultiRequest::FromBuilt { .. }
            | CompileMultiRequest::FromQueryPlan { .. }
            | CompileMultiRequest::FromPlans { .. } => Err(QueryError::ComparePlanFailed),
        }
    }

    fn query(&self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        if request.files.is_empty() {
            return Err(QueryError::EmptyFiles);
        }
        let hits = (0_usize..self.hit_count.0)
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
            files: vec![CoreFileFindings {
                file_index: CoreFileIndex(0_usize),
                hits,
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            live_file_indices: vec![CoreFileIndex(0_usize)],
            replayed_file_indices: Vec::new(),
            stats: BatchExecutionStats {
                files_executed: FileCount(1_usize),
                files_from_cache: FileCount(0_usize),
                files_rejected: FileCount(0_usize),
                files_rejected_live: FileCount(0_usize),
            },
            cache_load: CoreCacheLoadOutcome::Disabled,
            profile: CoreRecordedProfile::Off,
        })
    }

    fn query_stream(&self, request: StreamQueryRequest) -> Result<StreamQueryReport, QueryError> {
        if request.entries.is_empty() {
            return Err(QueryError::EmptyFiles);
        }
        Err(QueryError::LoaderFailed)
    }

    fn query_multi(&self, request: MultiFileRequest) -> Result<MultiFileReport, QueryError> {
        if request.files.is_empty() {
            return Err(QueryError::EmptyFiles);
        }
        Err(QueryError::ComparePlanFailed)
    }
}

/// Composition fixture bundling the workflow and instruments supplied to `super::composition::build`.
struct CompositionFixture {
    /// Workflow implementation to substitute across cases.
    operation: StubQueryWorkflow,
    /// Measurement instruments bound at composition.
    instruments: Off,
}

/// Workflow input supplied directly to `super::composition::build`.
type Input = CompositionFixture;
/// Observed report returned by `RunEntryServicePort::run`.
type Value = RunReport;
/// Failure returned by the composed entry.
type Failure = RunError;

/// Build expected report with `count` synthetic hits.
fn expected_report(count: SyntheticHits) -> RunReport {
    let hits = (0_usize..count.0)
        .map(|idx| MatchHit {
            rule: RuleIndex(idx),
            id: HitIdentity {
                anchor_start: ByteOffset(0_u32),
                anchor_end: ByteOffset(4_u32),
                anchor_kind: NodeKindCode(1_u16),
            },
            start: ByteOffset(0_u32),
            end: ByteOffset(4_u32),
        })
        .collect();
    RunReport {
        files: vec![FileFindings {
            file_index: FileIndex(0_usize),
            hits,
        }],
        rejected_files: Vec::new(),
        diagnostics: Vec::new(),
        live_file_indices: vec![FileIndex(0_usize)],
        replayed_file_indices: Vec::new(),
        stats: BatchStats {
            files_executed: SdkFileCount(1_usize),
            files_from_cache: SdkFileCount(0_usize),
            files_rejected: SdkFileCount(0_usize),
            files_rejected_live: SdkFileCount(0_usize),
        },
        cache_load: CacheLoadOutcome::Disabled,
        profile: RecordedProfile::Off,
    }
}

/// Composition cases proving substituting the workflow changes the observed report.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("baseline_workflow"),
        word: Word::Succeeds,
        input: || CompositionFixture {
            operation: StubQueryWorkflow {
                hit_count: SyntheticHits(1_usize),
            },
            instruments: Off,
        },
        expect: Expect::Value(|| expected_report(SyntheticHits(1_usize))),
    },
    Case {
        name: CaseName("replacement_workflow"),
        word: Word::Succeeds,
        input: || CompositionFixture {
            operation: StubQueryWorkflow {
                hit_count: SyntheticHits(2_usize),
            },
            instruments: Off,
        },
        expect: Expect::Value(|| expected_report(SyntheticHits(2_usize))),
    },
];

/// Execute `super::composition::build` with `input` and return the observed `run` answer.
fn subject(input: Input) -> Result<Value, Failure> {
    let entry = super::composition::build(input.operation, input.instruments);
    let pack = super::entry_test::compile_empty_pack();
    let compiled_fingerprint = ProgramFingerprintDigest(pack.fingerprint().0);
    let compiled_profile = pack.program().profile.clone();
    let program = CompiledQuery {
        compiled_pack: pack,
        compiled_fingerprint,
        compiled_rule_count: SdkRuleCount(0_usize),
        compiled_kind_names: Vec::new(),
        compiled_profile,
    };
    entry.run(RunRequest {
        program,
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    })
}

#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
}
