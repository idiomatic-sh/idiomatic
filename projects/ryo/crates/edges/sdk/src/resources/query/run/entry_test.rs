//! Behavioral unit tests for the `query run` SDK entry covering all operations and error variants.

use super::errors::RunError;
use super::interface::{FileLoaderServicePort, QuerySinkServicePort, RunEntryServicePort as _};
use super::types::{
    BatchBytes, BatchPath, ByteOffset, CompiledMultiFileQuery, CompiledQuery, CorpusFileMeta,
    FileDelivery, FileIndex, HostedCell, HostedCellType, HostedColumnNullability, HostedColumnSpec,
    HostedRelationSpec, HostedRow, HostedTable, LoadedSourceFile, MultiFilePackSpec,
    MultiFileRuleSpec, MultiFileRunRequest, ProfileRecording, ProgramFingerprintDigest,
    QueryPackSpec, RejectedFilePolicy, RuleSource, RunRequest, SdkByteCount, SdkClauseCount,
    SdkColumnName, SdkCorpusBytes, SdkHitChunk, SdkLineCount, SdkRelationName, SdkRuleCount,
    SdkRuleName, SdkRuleSource, SourceFile, StreamFileEntry, StreamRunRequest,
};
use crate::cases::{self, Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, Flag, KindBits,
    MultiValuedFields, Offset, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_operators::compare::errors::CompareExecError;
use ryo_operators::compare::interface::CompareServicePort as _;
use ryo_operators::compare::schema::{CompareProgram, ExtractProgram};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::schema::{DirectHit, DirectProgram, NodeIdentity, RuleOrdinal};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::{
    FileLoaderServicePort as CoreFileLoaderServicePort,
    QuerySinkServicePort as CoreQuerySinkServicePort, QueryUseCase,
};
use ryo_query::inbound::use_cases::query::types::{
    BatchExecutionStats, BatchPath as CoreBatchPath, CacheIdentityDomain,
    CacheLoadOutcome as CoreCacheLoadOutcome, ClauseCount,
    ComparisonCompleteness as CoreComparisonCompleteness, CompileMultiRequest, CompilePackRequest,
    CompiledMultiPack, CompiledPack, ExtractedRowCount, FileCount,
    FileDelivery as CoreFileDelivery, FileFindings as CoreFileFindings,
    FileHitChunk as CoreFileHitChunk, FileIndex as CoreFileIndex, KindCount,
    LoadedSourceFile as CoreLoadedSourceFile, MultiFileExecutionStats, MultiFileReport,
    MultiFileRequest, PackRuleCount, ProgramFingerprint, QueryReport, QueryRequest,
    RecordedProfile as CoreRecordedProfile, StreamQueryReport, StreamQueryRequest,
};

fn empty_direct_program() -> DirectProgram {
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::EMPTY,
        token_properties: SyntaxPropertyMask::EMPTY,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    match compiler.compile_with_capabilities(&[], caps, &[]) {
        Ok(program) => program,
        Err(err) => panic!("empty direct program failed: {err}"),
    }
}

fn empty_compare_program() -> CompareProgram {
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let inner = ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off);
    let pat = ryo_plan::pattern_lower::factory::new(inner, Off);
    let cmp_lower = ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(pat, Off);
    let compare_compiler =
        ryo_operators::compare::concepts::compare_compiler::factory::new(cmp_lower, Off);
    let compare_executor = ryo_operators::compare::concepts::compare_executor::factory::new(Off);
    let compare =
        ryo_operators::compare::factory::new(compiler, compare_compiler, compare_executor, Off);
    match compare.compile(&[]) {
        Ok(program) => program,
        Err(err) => panic!("empty compare program failed: {err}"),
    }
}

/// No-op core loader for entry unit tests.
struct TestCoreLoader;

impl CoreFileLoaderServicePort for TestCoreLoader {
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

/// No-op core sink for entry unit tests.
struct TestCoreSink;

impl CoreQuerySinkServicePort for TestCoreSink {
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

impl FileLoaderServicePort for TestCoreLoader {
    fn load_file(&self, index: FileIndex, path: &BatchPath) -> Result<LoadedSourceFile, RunError> {
        if index.0 == usize::MAX || path.0.is_empty() {
            return Err(RunError::LoaderFailed);
        }
        Err(RunError::LoaderFailed)
    }
}

impl QuerySinkServicePort for TestCoreSink {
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

/// Configurable workflow response mode for entry tests.
#[derive(Clone, Debug)]
enum StubOutcome {
    /// Succeed on all operations.
    Succeed,
    /// Fail every operation with this `QueryError`.
    Fail(QueryError),
}

/// Fake `QueryUseCase` exercising every SDK entry operation and failure mapping.
struct EntryStubWorkflow {
    /// Outcome policy for this test case.
    outcome: StubOutcome,
}

impl QueryUseCase for EntryStubWorkflow {
    type Loader = TestCoreLoader;
    type Sink = TestCoreSink;

    fn compile(&self, request: CompilePackRequest) -> Result<CompiledPack, QueryError> {
        if let StubOutcome::Fail(err) = &self.outcome {
            return Err(err.clone());
        }
        let rule_count = match request {
            CompilePackRequest::FromSources { rules, .. } => rules.len(),
            CompilePackRequest::FromPlans { plans, .. } => plans.len(),
        };
        Ok(CompiledPack {
            program: empty_direct_program(),
            fingerprint: ProgramFingerprint([1_u8; 32]),
            domain: CacheIdentityDomain {
                rule_count: PackRuleCount(rule_count),
                kind_count: KindCount(0_usize),
            },
            kind_names: Box::from([]),
        })
    }

    fn compile_multi(&self, request: CompileMultiRequest) -> Result<CompiledMultiPack, QueryError> {
        if let StubOutcome::Fail(err) = &self.outcome {
            return Err(err.clone());
        }
        let expected_hosted_schemas = match request {
            CompileMultiRequest::FromSources {
                expected_hosted_schemas,
                ..
            }
            | CompileMultiRequest::FromQueryPlan {
                expected_hosted_schemas,
                ..
            }
            | CompileMultiRequest::FromPlans {
                expected_hosted_schemas,
                ..
            } => expected_hosted_schemas,
        };
        Ok(CompiledMultiPack {
            has_match_program: Flag::Lowered,
            match_program: empty_direct_program(),
            match_rule_ordinals: Box::from([]),
            extract: ExtractProgram::empty(empty_direct_program()),
            compare: empty_compare_program(),
            compare_rule_ordinals: Box::from([]),
            expected_hosted_schemas,
            fingerprint: ProgramFingerprint([2_u8; 32]),
            extract_clauses: ClauseCount(0_usize),
            compare_clauses: ClauseCount(0_usize),
        })
    }

    fn query(&self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        if let StubOutcome::Fail(err) = &self.outcome {
            return Err(err.clone());
        }
        let files = request
            .files
            .iter()
            .enumerate()
            .map(|(idx, _)| CoreFileFindings {
                file_index: CoreFileIndex(idx),
                hits: vec![DirectHit {
                    rule: RuleOrdinal(0_usize),
                    id: NodeIdentity {
                        start: Offset::from(0_u32),
                        end: Offset::from(3_u32),
                        kind: KindBits::from(1_u16),
                    },
                    start: Offset::from(0_u32),
                    end: Offset::from(3_u32),
                }],
            })
            .collect();
        Ok(QueryReport {
            files,
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            live_file_indices: vec![CoreFileIndex(0_usize)],
            replayed_file_indices: Vec::new(),
            stats: BatchExecutionStats {
                files_executed: FileCount(request.files.len()),
                files_from_cache: FileCount(0_usize),
                files_rejected: FileCount(0_usize),
                files_rejected_live: FileCount(0_usize),
            },
            cache_load: CoreCacheLoadOutcome::Disabled,
            profile: CoreRecordedProfile::Off,
        })
    }

    fn query_stream(&self, request: StreamQueryRequest) -> Result<StreamQueryReport, QueryError> {
        if let StubOutcome::Fail(err) = &self.outcome {
            return Err(err.clone());
        }
        Ok(StreamQueryReport {
            live_file_indices: (0_usize..request.entries.len())
                .map(CoreFileIndex)
                .collect(),
            replayed_file_indices: Vec::new(),
            stats: BatchExecutionStats {
                files_executed: FileCount(request.entries.len()),
                files_from_cache: FileCount(0_usize),
                files_rejected: FileCount(0_usize),
                files_rejected_live: FileCount(0_usize),
            },
            cache_load: CoreCacheLoadOutcome::Disabled,
            profile: CoreRecordedProfile::Off,
        })
    }

    fn query_multi(&self, request: MultiFileRequest) -> Result<MultiFileReport, QueryError> {
        if let StubOutcome::Fail(err) = &self.outcome {
            return Err(err.clone());
        }
        Ok(MultiFileReport {
            files: Vec::new(),
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            compare_hits: Vec::new(),
            completeness: CoreComparisonCompleteness::Complete,
            stats: MultiFileExecutionStats {
                files_executed: FileCount(request.files.len()),
                files_extracted: FileCount(request.files.len()),
                files_rejected: FileCount(0_usize),
                rows_extracted: ExtractedRowCount(0_usize),
                compare_clauses_executed: ClauseCount(0_usize),
            },
            profile: CoreRecordedProfile::Off,
        })
    }
}

/// Operation scenario exercised by `CASES`.
#[derive(Clone, Debug)]
enum EntryScenario {
    /// Compile a Stage-1 rule pack.
    Compile(QueryPackSpec),
    /// Compile a 2-stage multi-file rule pack.
    CompileMulti(MultiFilePackSpec),
    /// Execute an in-memory batch run.
    Run(Box<RunRequest>),
    /// Execute a streaming batch run.
    RunStream(Box<StreamRunRequest>),
    /// Execute a 2-stage multi-file run.
    RunMulti(Box<MultiFileRunRequest>),
}

/// Declarative input pairing a scenario with a workflow stub outcome.
struct EntryInput {
    /// Scenario to dispatch on `RunEntryServicePort`.
    scenario: EntryScenario,
    /// Stub workflow outcome.
    outcome: StubOutcome,
}

/// Observed count summary returned by `subject`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ObservedCount(usize);

/// Input type tested by `CASES`.
type Input = EntryInput;
/// Success value produced by `subject`.
type Value = ObservedCount;
/// Failure returned by `RunEntryServicePort`.
type Failure = RunError;

/// Build an empty compiled Stage-1 handle.
fn empty_compiled() -> CompiledQuery {
    let program = empty_direct_program();
    let compiled_profile = program.profile.clone();
    CompiledQuery {
        compiled_pack: CompiledPack {
            program,
            fingerprint: ProgramFingerprint([0_u8; 32]),
            domain: CacheIdentityDomain {
                rule_count: PackRuleCount(1_usize),
                kind_count: KindCount(0_usize),
            },
            kind_names: Box::from([]),
        },
        compiled_fingerprint: ProgramFingerprintDigest([0_u8; 32]),
        compiled_rule_count: SdkRuleCount(1_usize),
        compiled_kind_names: Vec::new(),
        compiled_profile,
    }
}

/// Build an empty compiled 2-stage handle.
fn empty_multi_compiled() -> CompiledMultiFileQuery {
    CompiledMultiFileQuery {
        multi_pack: CompiledMultiPack {
            has_match_program: Flag::Lowered,
            match_program: empty_direct_program(),
            match_rule_ordinals: Box::from([]),
            extract: ExtractProgram::empty(empty_direct_program()),
            compare: empty_compare_program(),
            compare_rule_ordinals: Box::from([]),
            expected_hosted_schemas: Vec::new(),
            fingerprint: ProgramFingerprint([0_u8; 32]),
            extract_clauses: ClauseCount(0_usize),
            compare_clauses: ClauseCount(0_usize),
        },
        multi_fingerprint: ProgramFingerprintDigest([0_u8; 32]),
        extract_clauses: SdkClauseCount(0_usize),
    }
}

/// Build a valid single-file `RunRequest`.
fn valid_run_request() -> RunRequest {
    RunRequest {
        program: empty_compiled(),
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.demo")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    }
}

/// Build a failing input triggering `err` on `run`.
fn fail_run(err: QueryError) -> EntryInput {
    EntryInput {
        scenario: EntryScenario::Run(Box::new(valid_run_request())),
        outcome: StubOutcome::Fail(err),
    }
}

/// Declarative entry test cases covering every operation and every `RunError` variant.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("compiles_stage_one_pack"),
        word: Word::Succeeds,
        input: || EntryInput {
            scenario: EntryScenario::Compile(QueryPackSpec {
                pack_rules: vec![RuleSource {
                    rule_name: SdkRuleName(String::from("r0")),
                    rule_source: SdkRuleSource(String::from("match x: item; emit x;")),
                }],
                pack_settings: Vec::new(),
            }),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Value(|| ObservedCount(1_usize)),
    },
    Case {
        name: CaseName("compiles_multi_file_pack"),
        word: Word::Succeeds,
        input: || EntryInput {
            scenario: EntryScenario::CompileMulti(MultiFilePackSpec {
                multi_rules: vec![MultiFileRuleSpec {
                    multi_rule_name: SdkRuleName(String::from("m0")),
                    multi_rule_source: SdkRuleSource(String::from("match x: item; emit x;")),
                    multi_rule_params: Vec::new(),
                }],
                hosted_specs: vec![HostedRelationSpec {
                    rel_name: SdkRelationName(String::from("owners")),
                    rel_columns: vec![HostedColumnSpec {
                        col_name: SdkColumnName(String::from("file")),
                        cell_type: HostedCellType::File,
                        nullability: HostedColumnNullability::NonNull,
                    }],
                }],
            }),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Value(|| ObservedCount(0_usize)),
    },
    Case {
        name: CaseName("runs_in_memory_batch"),
        word: Word::Succeeds,
        input: || EntryInput {
            scenario: EntryScenario::Run(Box::new(valid_run_request())),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Value(|| ObservedCount(1_usize)),
    },
    Case {
        name: CaseName("runs_stream_batch"),
        word: Word::Succeeds,
        input: || EntryInput {
            scenario: EntryScenario::RunStream(Box::new(StreamRunRequest {
                stream_program: empty_compiled(),
                stream_files: vec![StreamFileEntry {
                    stream_path: BatchPath(String::from("sample.demo")),
                    estimated_bytes: SdkByteCount(4_u64),
                }],
                stream_recording: ProfileRecording::Off,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Value(|| ObservedCount(1_usize)),
    },
    Case {
        name: CaseName("runs_multi_file_batch"),
        word: Word::Succeeds,
        input: || EntryInput {
            scenario: EntryScenario::RunMulti(Box::new(MultiFileRunRequest {
                multi_program: empty_multi_compiled(),
                multi_files: vec![SourceFile {
                    path: BatchPath(String::from("sample.demo")),
                    source: BatchBytes(b"body".to_vec()),
                }],
                additional_files: vec![CorpusFileMeta {
                    corpus_path: BatchPath(String::from("extra.txt")),
                    corpus_lines: SdkLineCount(1_u64),
                    corpus_bytes: SdkCorpusBytes(4_usize),
                }],
                hosted_tables: Vec::new(),
                multi_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Value(|| ObservedCount(1_usize)),
    },
    Case {
        name: CaseName("refuses_empty_batch"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::Run(Box::new(RunRequest {
                program: empty_compiled(),
                files: Vec::new(),
                recording: ProfileRecording::Off,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::EmptyFiles),
    },
    Case {
        name: CaseName("refuses_blank_path"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::Run(Box::new(RunRequest {
                program: empty_compiled(),
                files: vec![SourceFile {
                    path: BatchPath(String::from("  ")),
                    source: BatchBytes(b"body".to_vec()),
                }],
                recording: ProfileRecording::Off,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::BlankPath),
    },
    Case {
        name: CaseName("refuses_empty_rule_pack"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::Compile(QueryPackSpec {
                pack_rules: Vec::new(),
                pack_settings: Vec::new(),
            }),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::InvalidSpec),
    },
    Case {
        name: CaseName("refuses_reserved_relation_name"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::RunMulti(Box::new(MultiFileRunRequest {
                multi_program: empty_multi_compiled(),
                multi_files: Vec::new(),
                additional_files: Vec::new(),
                hosted_tables: vec![HostedTable {
                    table_name: SdkRelationName(String::from("files")),
                    table_columns: vec![SdkColumnName(String::from("path"))],
                    table_rows: Vec::new(),
                }],
                multi_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::ReservedRelationName),
    },
    Case {
        name: CaseName("refuses_duplicate_hosted_relation"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::RunMulti(Box::new(MultiFileRunRequest {
                multi_program: empty_multi_compiled(),
                multi_files: Vec::new(),
                additional_files: Vec::new(),
                hosted_tables: vec![
                    HostedTable {
                        table_name: SdkRelationName(String::from("rel")),
                        table_columns: vec![SdkColumnName(String::from("c"))],
                        table_rows: Vec::new(),
                    },
                    HostedTable {
                        table_name: SdkRelationName(String::from("rel")),
                        table_columns: vec![SdkColumnName(String::from("c"))],
                        table_rows: Vec::new(),
                    },
                ],
                multi_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::DuplicateRelationName),
    },
    Case {
        name: CaseName("refuses_invalid_hosted_column"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::RunMulti(Box::new(MultiFileRunRequest {
                multi_program: empty_multi_compiled(),
                multi_files: Vec::new(),
                additional_files: Vec::new(),
                hosted_tables: vec![HostedTable {
                    table_name: SdkRelationName(String::from("rel")),
                    table_columns: vec![SdkColumnName(String::from("  "))],
                    table_rows: Vec::new(),
                }],
                multi_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::InvalidHostedRelation),
    },
    Case {
        name: CaseName("refuses_inverted_hosted_span"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::RunMulti(Box::new(MultiFileRunRequest {
                multi_program: empty_multi_compiled(),
                multi_files: Vec::new(),
                additional_files: Vec::new(),
                hosted_tables: vec![HostedTable {
                    table_name: SdkRelationName(String::from("rel")),
                    table_columns: vec![SdkColumnName(String::from("s"))],
                    table_rows: vec![HostedRow {
                        cells: vec![HostedCell::Span {
                            span_file: BatchPath(String::from("a.rs")),
                            span_start: ByteOffset(10_u32),
                            span_end: ByteOffset(2_u32),
                        }],
                    }],
                }],
                multi_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::HostedSchemaMismatch),
    },
    Case {
        name: CaseName("maps_compile_failure"),
        word: Word::Fails,
        input: || fail_run(QueryError::PatternPlanFailed),
        expect: Expect::Error(|| RunError::Compile),
    },
    Case {
        name: CaseName("maps_walk_failure"),
        word: Word::Fails,
        input: || fail_run(QueryError::Walk(WalkError::Unsupported)),
        expect: Expect::Error(|| RunError::Walk),
    },
    Case {
        name: CaseName("maps_cache_failure"),
        word: Word::Fails,
        input: || fail_run(QueryError::CacheCorrupt),
        expect: Expect::Error(|| RunError::Cache),
    },
    Case {
        name: CaseName("maps_worker_panic"),
        word: Word::Fails,
        input: || fail_run(QueryError::WorkerPanicked),
        expect: Expect::Error(|| RunError::WorkerPanicked),
    },
    Case {
        name: CaseName("maps_incomplete_stage_one"),
        word: Word::Fails,
        input: || fail_run(QueryError::IncompleteStageOne),
        expect: Expect::Error(|| RunError::IncompleteStageOne),
    },
    Case {
        name: CaseName("maps_duplicate_file_path"),
        word: Word::Fails,
        input: || fail_run(QueryError::DuplicateFilePath),
        expect: Expect::Error(|| RunError::DuplicateFilePath),
    },
    Case {
        name: CaseName("maps_compare_failure"),
        word: Word::Fails,
        input: || fail_run(QueryError::CompareExec(CompareExecError::ColumnOutOfBounds)),
        expect: Expect::Error(|| RunError::Compare),
    },
    Case {
        name: CaseName("maps_loader_failure"),
        word: Word::Fails,
        input: || fail_run(QueryError::LoaderFailed),
        expect: Expect::Error(|| RunError::LoaderFailed),
    },
    Case {
        name: CaseName("maps_sink_failure"),
        word: Word::Fails,
        input: || fail_run(QueryError::SinkFailed),
        expect: Expect::Error(|| RunError::SinkFailed),
    },
];

/// Dispatch one scenario through `super::composition::build`.
fn subject(input: Input) -> Result<Value, Failure> {
    let subscriber = tracing_subscriber::fmt()
        .with_writer(std::io::sink)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        let entry = super::composition::build(
            EntryStubWorkflow {
                outcome: input.outcome,
            },
            Off,
        );
        match input.scenario {
            EntryScenario::Compile(spec) => {
                Ok(ObservedCount(entry.compile(spec)?.compiled_rule_count.0))
            }
            EntryScenario::CompileMulti(spec) => {
                Ok(ObservedCount(entry.compile_multi(spec)?.extract_clauses.0))
            }
            EntryScenario::Run(req) => Ok(ObservedCount(entry.run(*req)?.files.len())),
            EntryScenario::RunStream(req) => Ok(ObservedCount(
                entry.run_stream(*req)?.stream_live_indices.len(),
            )),
            EntryScenario::RunMulti(req) => Ok(ObservedCount(
                entry.run_multi(*req)?.multi_stats.multi_executed.0,
            )),
        }
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    cases::run(CASES, Word::Fails, subject);
}
