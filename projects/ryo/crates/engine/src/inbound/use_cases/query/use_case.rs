// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive inbound query use case temporarily dispatching both typed QuerySpec and legacy RyoQL requests until PR 5 deletes RyoQL.
//! Thin inbound orchestration delegating compilation and batch execution to application services.

use super::constants::{
    BUILTIN_FILES_RELATION, COUNT_FILES_EXECUTED, COUNT_FILES_FROM_CACHE, COUNT_FILES_REJECTED,
    COUNT_ROWS_IN, COUNT_ROWS_OUT, FILES_COL_BYTES, FILES_COL_LINES, FILES_COL_PATH,
};
use super::errors::QueryError;
use super::interface::{FileLoaderServicePort, QuerySinkServicePort, QueryUseCase};
use super::types::{
    AnchorDispatchCount, BatchExecutionStats, BatchPath, CacheIdentityDomain, CacheLoadOutcome,
    ClauseCount, ColumnNullability, ComparisonCompleteness, CompileMultiRequest,
    CompilePackRequest, CompiledMultiPack, CompiledPack, DiagnosticStage, DurationNanos,
    ExpectedHostedColumn, ExpectedHostedSchema, ExtractedRowCount, FileCount, FileDiagnostic,
    FileFindings, FileIndex, HostedColumnName, HostedRelationName, KindCount,
    MultiFileExecutionStats, MultiFileReport, MultiFileRequest, PackRuleCount, PackRuleOrdinal,
    ProfileRecording, ProgramFingerprint, ProviderContractDigest, QueryExecutionProfile,
    QueryPoint, QueryReport, QueryRequest, RecordedProfile, RejectedFile, RejectedFilePolicy,
    ScreeningPolicy, StreamQueryReport, StreamQueryRequest, StructuralHitCount, SyntaxKindName,
    VisitedNodeCount,
};
use crate::application::batch::errors::BatchError;
use crate::application::batch::interface::BatchServicePort;
use crate::application::batch::types::{
    BatchByteCount, BatchCompleteness, BatchCorpusBytes, BatchCorpusEntry, BatchDigest,
    BatchExpectedColumn, BatchExpectedHosted, BatchFileBytes, BatchFilePath, BatchFilesSchemaNames,
    BatchHostedColumnName, BatchHostedNullability, BatchHostedRelationName, BatchInMemoryEntry,
    BatchInMemoryRequest, BatchLineCount, BatchMultiReport, BatchMultiRequest, BatchRejectedPolicy,
    BatchRuleOrdinal, BatchStreamEntry, BatchStreamRequest, ProfileCapture, ScreeningStrategy,
    WorkerProfileState,
};
use crate::application::compile::errors::CompileError;
use crate::application::compile::interface::CompileServicePort;
use crate::application::compile::types::{
    CompileHostedColumnName, CompileHostedRelationName, CompileMultiBuiltInput,
    CompileMultiPackInput, CompileMultiPlansInput, CompileQueryPlanInput, CompileRuleName,
    CompileRuleOrdinal, CompileRuleSource, CompileSetting, CompileSettingKey, CompileSettingValue,
    CompileStageOneBuiltInput, CompileStageOneInput, CompileStageOnePlansInput,
    CompiledMultiFileData, CompiledStageOneData, CompiledStageOneMatch, ExpectedColumnSpec,
    ExpectedHostedSpec, HostedNullability, MultiBuiltRuleInput, MultiRuleSourceInput,
    StageOneBuiltRule, StageOneRuleSource,
};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{
    CacheDomainBounds, CacheKindLimit, CacheOpenStatus, CacheRuleLimit,
};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_language::Flag;
use std::marker::PhantomData;

/// Inbound use case orchestrating query compilation, single-file, streaming, and multi-file runs.
pub(super) struct QueryUseCaseImpl<
    C: CompileServicePort + Send + Sync,
    B: BatchServicePort + Send + Sync,
    L: FileLoaderServicePort,
    S: QuerySinkServicePort,
    I: Instruments + Send + Sync,
> {
    /// Injected compilation service.
    compile: C,
    /// Injected batch execution service.
    batch: B,
    /// Pre-parse screening policy bound at composition.
    screening: ScreeningPolicy,
    /// Performance instrumentation recorder bound at composition.
    instruments: I,
    /// Marker anchoring `Loader` and `Sink` associated types.
    handles: PhantomData<fn(L, S)>,
}

impl<C, B, L, S, I> QueryUseCaseImpl<C, B, L, S, I>
where
    C: CompileServicePort + Send + Sync,
    B: BatchServicePort + Send + Sync,
    L: FileLoaderServicePort,
    S: QuerySinkServicePort,
    I: Instruments + Send + Sync,
{
    /// Construct [`QueryUseCaseImpl`] from injected application services and instrumentation.
    pub(super) const fn new(
        compile: C,
        batch: B,
        screening: ScreeningPolicy,
        instruments: I,
    ) -> Self {
        Self {
            compile,
            batch,
            screening,
            instruments,
            handles: PhantomData,
        }
    }

    /// Convert a [`FileCount`] into an instrumentation [`CountAmount`].
    fn count_amount(&self, value: FileCount) -> CountAmount {
        let wide = match u64::try_from(value.0) {
            Ok(converted) => converted,
            Err(_) => u64::MAX,
        };
        CountAmount::from(wide)
    }

    /// Translate [`BatchError`] into public [`QueryError`].
    fn map_batch_error(&self, err: BatchError) -> QueryError {
        match err {
            BatchError::EmptyFiles => QueryError::EmptyFiles,
            BatchError::Walk(walk) => QueryError::Walk(walk),
            BatchError::Cache(cache) => match cache {
                CacheError::ReadIo => QueryError::CacheReadIo,
                CacheError::WriteIo => QueryError::CacheWriteIo,
                CacheError::LimitExceeded => QueryError::CacheLimitExceeded,
                CacheError::Corrupt => QueryError::CacheCorrupt,
                CacheError::DuplicateKey => QueryError::CacheDuplicateKey,
                CacheError::EncodingOverflow => QueryError::EncodingOverflow,
                CacheError::LockTimeout => QueryError::CacheLockTimeout,
            },
            BatchError::WorkerPanicked => QueryError::WorkerPanicked,
            BatchError::LoaderFailed => QueryError::LoaderFailed,
            BatchError::SinkFailed => QueryError::SinkFailed,
            BatchError::EncodingOverflow => QueryError::EncodingOverflow,
            BatchError::ReservedRelationName => QueryError::ReservedRelationName,
            BatchError::DuplicateRelationName => QueryError::DuplicateRelationName,
            BatchError::InvalidHostedRelation => QueryError::InvalidHostedRelation,
            BatchError::HostedSchemaMismatch => QueryError::HostedSchemaMismatch,
            BatchError::DuplicateFilePath => QueryError::DuplicateFilePath,
            BatchError::IncompleteStageOne => QueryError::IncompleteStageOne,
            BatchError::Compare(compare) => QueryError::CompareExec(compare),
        }
    }

    /// Translate [`CompileError`] into public [`QueryError`].
    fn map_compile_error(&self, err: CompileError) -> QueryError {
        match err {
            CompileError::EmptyProviderIdentity => QueryError::EmptyProviderIdentity,
            CompileError::EmptyRulePack => QueryError::EmptyRulePack,
            CompileError::BlankRule => QueryError::BlankRule,
            CompileError::InvalidVocabulary => QueryError::InvalidVocabulary,
            CompileError::PatternPlanFailed => QueryError::PatternPlanFailed,
            CompileError::ComparePlanFailed => QueryError::ComparePlanFailed,
            CompileError::ConflictingExtractSchema => QueryError::ConflictingExtractSchema,
            CompileError::Direct(direct) => QueryError::DirectCompile(direct),
            CompileError::Compare(compare) => QueryError::CompareCompile(compare),
            CompileError::ReservedRelationName => QueryError::ReservedRelationName,
            CompileError::DuplicateRelationName => QueryError::DuplicateRelationName,
            CompileError::InvalidHostedRelation => QueryError::InvalidHostedRelation,
            CompileError::RuleOrdinalMismatch => QueryError::RuleOrdinalMismatch,
        }
    }

    /// Translate public expected hosted schemas into compile-service [`ExpectedHostedSpec`]s.
    fn to_compile_hosted(&self, schemas: Vec<ExpectedHostedSchema>) -> Vec<ExpectedHostedSpec> {
        schemas
            .into_iter()
            .map(|schema| ExpectedHostedSpec {
                relation_name: CompileHostedRelationName(schema.name.0),
                columns: schema
                    .columns
                    .into_iter()
                    .map(|col| ExpectedColumnSpec {
                        column_name: CompileHostedColumnName(col.name.0),
                        cell_type: col.cell_type,
                        nullability: match col.nullability {
                            ColumnNullability::NonNull => HostedNullability::NonNull,
                            ColumnNullability::Nullable => HostedNullability::Nullable,
                        },
                    })
                    .collect(),
            })
            .collect()
    }

    /// Translate public expected hosted schemas into batch-service [`BatchExpectedHosted`]s.
    fn to_batch_hosted(&self, schemas: Vec<ExpectedHostedSchema>) -> Vec<BatchExpectedHosted> {
        schemas
            .into_iter()
            .map(|schema| BatchExpectedHosted {
                rel_name: BatchHostedRelationName(schema.name.0),
                rel_columns: schema
                    .columns
                    .into_iter()
                    .map(|col| BatchExpectedColumn {
                        col_name: BatchHostedColumnName(col.name.0),
                        col_type: col.cell_type,
                        col_nullability: match col.nullability {
                            ColumnNullability::NonNull => BatchHostedNullability::NonNull,
                            ColumnNullability::Nullable => BatchHostedNullability::Nullable,
                        },
                    })
                    .collect(),
            })
            .collect()
    }

    /// Convert [`CompiledStageOneData`] into public [`CompiledPack`].
    fn from_compiled_stage_one(&self, data: CompiledStageOneData) -> CompiledPack {
        CompiledPack {
            program: data.program,
            fingerprint: ProgramFingerprint(data.fingerprint.0),
            provider_contract: ProviderContractDigest(data.provider_contract.0),
            domain: CacheIdentityDomain {
                rule_count: PackRuleCount(data.rule_count.0),
                kind_count: KindCount(data.kind_count.0),
            },
            kind_names: data
                .kind_names
                .into_iter()
                .map(|name| SyntaxKindName(name.0))
                .collect(),
        }
    }

    /// Convert [`CompiledMultiFileData`] into public [`CompiledMultiPack`].
    fn from_compiled_multi(&self, data: CompiledMultiFileData) -> CompiledMultiPack {
        let (has_match_program, match_program) = match data.stage_one_match {
            CompiledStageOneMatch::Absent => (Flag::Lowered, data.empty_program),
            CompiledStageOneMatch::Present(prog) => (Flag::Raised, *prog),
        };
        CompiledMultiPack {
            has_match_program,
            match_program,
            match_rule_ordinals: data
                .match_rule_ordinals
                .into_iter()
                .map(|ord| PackRuleOrdinal(ord.0))
                .collect(),
            extract: data.extract,
            compare: data.compare,
            compare_rule_ordinals: data
                .compare_rule_ordinals
                .into_iter()
                .map(|ord| PackRuleOrdinal(ord.0))
                .collect(),
            expected_hosted_schemas: data
                .expected_hosted
                .into_iter()
                .map(|spec| ExpectedHostedSchema {
                    name: HostedRelationName(spec.relation_name.0),
                    columns: spec
                        .columns
                        .into_iter()
                        .map(|col| ExpectedHostedColumn {
                            name: HostedColumnName(col.column_name.0),
                            cell_type: col.cell_type,
                            nullability: match col.nullability {
                                HostedNullability::NonNull => ColumnNullability::NonNull,
                                HostedNullability::Nullable => ColumnNullability::Nullable,
                            },
                        })
                        .collect(),
                })
                .collect(),
            fingerprint: ProgramFingerprint(data.fingerprint.0),
            provider_contract: ProviderContractDigest(data.provider_contract.0),
            extract_clauses: ClauseCount(data.extract_clause_count.0),
            compare_clauses: ClauseCount(data.compare_clause_count.0),
        }
    }

    /// Verify that a compiled pack was produced against this workflow's exact provider contract.
    fn verify_provider_contract(&self, actual: ProviderContractDigest) -> Result<(), QueryError> {
        let expected = ProviderContractDigest(self.compile.provider_contract().0);
        if actual != expected {
            return Err(QueryError::ProviderContractMismatch);
        }
        Ok(())
    }

    /// Record standard `query.run` instrumentation counts on completion.
    fn record_query_run(
        &self,
        start: I::Start,
        rows_in: FileCount,
        rows_out: FileCount,
        stats: BatchExecutionStats,
    ) {
        let counts = [
            MeasurementCount {
                name: CountName::from(COUNT_ROWS_IN),
                value: self.count_amount(rows_in),
            },
            MeasurementCount {
                name: CountName::from(COUNT_ROWS_OUT),
                value: self.count_amount(rows_out),
            },
            MeasurementCount {
                name: CountName::from(COUNT_FILES_EXECUTED),
                value: self.count_amount(stats.files_executed),
            },
            MeasurementCount {
                name: CountName::from(COUNT_FILES_FROM_CACHE),
                value: self.count_amount(stats.files_from_cache),
            },
            MeasurementCount {
                name: CountName::from(COUNT_FILES_REJECTED),
                value: self.count_amount(stats.files_rejected),
            },
        ];
        self.instruments.leave(start, &counts);
    }
    /// Map worker profile state into a passive `RecordedProfile`.
    fn map_profile(&self, state: WorkerProfileState) -> RecordedProfile {
        match state {
            WorkerProfileState::Quiet => RecordedProfile::Off,
            WorkerProfileState::Detailed(profile) => {
                RecordedProfile::Recorded(QueryExecutionProfile {
                    files_seen: FileCount(profile.files_seen.0),
                    files_screened_out: FileCount(profile.files_screened_out.0),
                    files_parsed: FileCount(profile.files_parsed.0),
                    nodes_visited: VisitedNodeCount(profile.nodes_visited.0),
                    anchor_dispatches: AnchorDispatchCount(profile.anchor_dispatches.0),
                    structural_hits: StructuralHitCount(profile.structural_hits.0),
                    emitted_hits: StructuralHitCount(profile.emitted_hits.0),
                    total_walk_ns: DurationNanos(profile.walk.total_walk_ns),
                })
            }
        }
    }

    /// Map a batch multi-file report into the public `MultiFileReport`.
    fn map_multi_report(&self, report: BatchMultiReport) -> MultiFileReport {
        MultiFileReport {
            files: report
                .file_hits
                .into_iter()
                .map(|entry| FileFindings {
                    file_index: FileIndex(entry.entry_index.0),
                    hits: entry.direct_hits,
                })
                .collect(),
            rejected_files: report
                .rejected
                .into_iter()
                .map(|entry| RejectedFile {
                    file_index: FileIndex(entry.rejected_index.0),
                    path: BatchPath(entry.rejected_path.0),
                    diagnostics: entry.rejected_spans,
                })
                .collect(),
            diagnostics: report
                .diagnostics
                .into_iter()
                .map(|entry| FileDiagnostic {
                    file_index: FileIndex(entry.diag_index.0),
                    path: BatchPath(entry.diag_path.0),
                    stage: DiagnosticStage::StageOne,
                    spans: entry.diag_spans,
                })
                .collect(),
            compare_hits: report.compare_hits,
            completeness: match report.completeness {
                BatchCompleteness::Complete => ComparisonCompleteness::Complete,
                BatchCompleteness::PartialExcludedRejected { excluded_count } => {
                    ComparisonCompleteness::PartialExcludedRejected {
                        excluded_files: FileCount(excluded_count.0),
                    }
                }
            },
            stats: MultiFileExecutionStats {
                files_executed: FileCount(report.counts.executed_files.0),
                files_extracted: FileCount(report.counts.extracted_files.0),
                files_rejected: FileCount(report.counts.rejected_files.0),
                rows_extracted: ExtractedRowCount(report.counts.extracted_rows.0),
                compare_clauses_executed: ClauseCount(report.counts.compare_clauses.0),
            },
            profile: self.map_profile(report.profile),
        }
    }
}

impl<C, B, L, S, I> QueryUseCase for QueryUseCaseImpl<C, B, L, S, I>
where
    C: CompileServicePort + Send + Sync,
    B: BatchServicePort + Send + Sync,
    L: FileLoaderServicePort,
    S: QuerySinkServicePort,
    I: Instruments + Send + Sync,
{
    type Loader = L;
    type Sink = S;

    fn compile(&self, request: CompilePackRequest) -> Result<CompiledPack, QueryError> {
        let start = self.instruments.enter(PointName::from(QueryPoint::Compile));
        let verdict = match request {
            CompilePackRequest::FromSources { rules, settings } => self
                .compile
                .compile_stage_one(CompileStageOneInput {
                    rules: rules
                        .into_iter()
                        .map(|rule| StageOneRuleSource {
                            rule_name: CompileRuleName(rule.name.0),
                            rule_source: CompileRuleSource(rule.source.0),
                        })
                        .collect(),
                    settings: settings
                        .into_iter()
                        .map(|setting| CompileSetting {
                            setting_key: CompileSettingKey(setting.key.0),
                            setting_value: CompileSettingValue(setting.value.0),
                        })
                        .collect(),
                })
                .map(|data| self.from_compiled_stage_one(data))
                .map_err(|err| self.map_compile_error(err)),
            CompilePackRequest::FromBuilt { rules, settings } => self
                .compile
                .compile_stage_one_built(CompileStageOneBuiltInput {
                    rules: rules
                        .into_iter()
                        .map(|rule| StageOneBuiltRule {
                            rule_name: CompileRuleName(rule.name.0),
                            spec: rule.spec,
                        })
                        .collect(),
                    settings: settings
                        .into_iter()
                        .map(|setting| CompileSetting {
                            setting_key: CompileSettingKey(setting.key.0),
                            setting_value: CompileSettingValue(setting.value.0),
                        })
                        .collect(),
                })
                .map(|data| self.from_compiled_stage_one(data))
                .map_err(|err| self.map_compile_error(err)),
            CompilePackRequest::FromPlans {
                rule_names,
                settings,
                plans,
            } => self
                .compile
                .compile_stage_one_plans(CompileStageOnePlansInput {
                    rule_names: rule_names
                        .into_iter()
                        .map(|name| CompileRuleName(name.0))
                        .collect(),
                    settings: settings
                        .into_iter()
                        .map(|setting| CompileSetting {
                            setting_key: CompileSettingKey(setting.key.0),
                            setting_value: CompileSettingValue(setting.value.0),
                        })
                        .collect(),
                    plans,
                })
                .map(|data| self.from_compiled_stage_one(data))
                .map_err(|err| self.map_compile_error(err)),
        };
        let rules_out = match &verdict {
            Ok(pack) => FileCount(pack.domain.rule_count.0),
            Err(_) => FileCount(0_usize),
        };
        let counts = [MeasurementCount {
            name: CountName::from(COUNT_ROWS_OUT),
            value: self.count_amount(rules_out),
        }];
        self.instruments.leave(start, &counts);
        verdict
    }

    fn compile_multi(&self, request: CompileMultiRequest) -> Result<CompiledMultiPack, QueryError> {
        let start = self.instruments.enter(PointName::from(QueryPoint::Compile));
        let verdict = match request {
            CompileMultiRequest::FromSources {
                rules,
                expected_hosted_schemas,
            } => self
                .compile
                .compile_multi_pack(CompileMultiPackInput {
                    rules: rules
                        .into_iter()
                        .map(|rule| MultiRuleSourceInput {
                            rule_name: CompileRuleName(rule.name.0),
                            rule_source: CompileRuleSource(rule.source.0),
                            bindings: rule.bindings,
                        })
                        .collect(),
                    expected_hosted: self.to_compile_hosted(expected_hosted_schemas),
                })
                .map(|data| self.from_compiled_multi(data))
                .map_err(|err| self.map_compile_error(err)),
            CompileMultiRequest::FromBuilt {
                rules,
                expected_hosted_schemas,
            } => self
                .compile
                .compile_multi_built(CompileMultiBuiltInput {
                    rules: rules
                        .into_iter()
                        .map(|rule| MultiBuiltRuleInput {
                            rule_name: CompileRuleName(rule.name.0),
                            spec: rule.spec,
                        })
                        .collect(),
                    expected_hosted: self.to_compile_hosted(expected_hosted_schemas),
                })
                .map(|data| self.from_compiled_multi(data))
                .map_err(|err| self.map_compile_error(err)),
            CompileMultiRequest::FromQueryPlan {
                query_plan,
                expected_hosted_schemas,
            } => self
                .compile
                .compile_query_plan(CompileQueryPlanInput {
                    query_plan,
                    expected_hosted: self.to_compile_hosted(expected_hosted_schemas),
                })
                .map(|data| self.from_compiled_multi(data))
                .map_err(|err| self.map_compile_error(err)),
            CompileMultiRequest::FromPlans {
                match_plans,
                match_rule_ordinals,
                extract_plan,
                compare_plans,
                compare_rule_ordinals,
                expected_hosted_schemas,
            } => self
                .compile
                .compile_multi_plans(CompileMultiPlansInput {
                    match_plans,
                    match_rule_ordinals: match_rule_ordinals
                        .into_iter()
                        .map(|ord| CompileRuleOrdinal(ord.0))
                        .collect(),
                    extract_plan,
                    compare_plans,
                    compare_rule_ordinals: compare_rule_ordinals
                        .into_iter()
                        .map(|ord| CompileRuleOrdinal(ord.0))
                        .collect(),
                    expected_hosted: self.to_compile_hosted(expected_hosted_schemas),
                })
                .map(|data| self.from_compiled_multi(data))
                .map_err(|err| self.map_compile_error(err)),
        };
        let clauses_out = match &verdict {
            Ok(pack) => FileCount(pack.compare_clauses.0),
            Err(_) => FileCount(0_usize),
        };
        let counts = [MeasurementCount {
            name: CountName::from(COUNT_ROWS_OUT),
            value: self.count_amount(clauses_out),
        }];
        self.instruments.leave(start, &counts);
        verdict
    }

    fn query(&self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        let start = self.instruments.enter(PointName::from(QueryPoint::Run));
        let rows_in = FileCount(request.files.len());
        let zero_stats = BatchExecutionStats {
            files_executed: FileCount(0_usize),
            files_from_cache: FileCount(0_usize),
            files_rejected: FileCount(0_usize),
            files_rejected_live: FileCount(0_usize),
        };
        if let Err(err) = self.verify_provider_contract(request.program.provider_contract) {
            self.record_query_run(start, rows_in, FileCount(0_usize), zero_stats);
            return Err(err);
        }
        let app_req = BatchInMemoryRequest {
            in_mem_program: request.program.program,
            in_mem_digest: BatchDigest(request.program.fingerprint.0),
            in_mem_domain: CacheDomainBounds {
                rule_count: CacheRuleLimit(request.program.domain.rule_count.0),
                kind_count: CacheKindLimit(request.program.domain.kind_count.0),
            },
            in_mem_entries: request
                .files
                .into_iter()
                .map(|file| BatchInMemoryEntry {
                    entry_path: BatchFilePath(file.path.0),
                    entry_bytes: BatchFileBytes(file.source.0),
                })
                .collect(),
            in_mem_capture: match request.recording {
                ProfileRecording::Off => ProfileCapture::Quiet,
                ProfileRecording::On => ProfileCapture::Detailed,
            },
            in_mem_screening: match self.screening {
                ScreeningPolicy::Screened => ScreeningStrategy::Screened,
                ScreeningPolicy::Diagnosed => ScreeningStrategy::Diagnosed,
            },
        };
        let verdict = self
            .batch
            .run_in_memory(app_req)
            .map(|report| QueryReport {
                files: report
                    .file_hits
                    .into_iter()
                    .map(|entry| FileFindings {
                        file_index: FileIndex(entry.entry_index.0),
                        hits: entry.direct_hits,
                    })
                    .collect(),
                rejected_files: report
                    .rejected
                    .into_iter()
                    .map(|entry| RejectedFile {
                        file_index: FileIndex(entry.rejected_index.0),
                        path: BatchPath(entry.rejected_path.0),
                        diagnostics: entry.rejected_spans,
                    })
                    .collect(),
                diagnostics: report
                    .diagnostics
                    .into_iter()
                    .map(|entry| FileDiagnostic {
                        file_index: FileIndex(entry.diag_index.0),
                        path: BatchPath(entry.diag_path.0),
                        stage: DiagnosticStage::StageOne,
                        spans: entry.diag_spans,
                    })
                    .collect(),
                live_file_indices: report
                    .live_indices
                    .into_iter()
                    .map(|idx| FileIndex(idx.0))
                    .collect(),
                replayed_file_indices: report
                    .replayed_indices
                    .into_iter()
                    .map(|idx| FileIndex(idx.0))
                    .collect(),
                stats: BatchExecutionStats {
                    files_executed: FileCount(report.counts.executed_live.0),
                    files_from_cache: FileCount(report.counts.replayed_cache.0),
                    files_rejected: FileCount(report.counts.rejected_total.0),
                    files_rejected_live: FileCount(report.counts.rejected_live.0),
                },
                cache_load: match report.cache_status {
                    CacheOpenStatus::Disabled => CacheLoadOutcome::Disabled,
                    CacheOpenStatus::Created => CacheLoadOutcome::Created,
                    CacheOpenStatus::Loaded => CacheLoadOutcome::Loaded,
                },
                profile: self.map_profile(report.profile),
            })
            .map_err(|err| self.map_batch_error(err));
        let (rows_out, stats) = match &verdict {
            Ok(report) => (FileCount(report.files.len()), report.stats),
            Err(_) => (FileCount(0_usize), zero_stats),
        };
        self.record_query_run(start, rows_in, rows_out, stats);
        verdict
    }

    fn query_stream(&self, request: StreamQueryRequest) -> Result<StreamQueryReport, QueryError> {
        let start = self.instruments.enter(PointName::from(QueryPoint::Run));
        let rows_in = FileCount(request.entries.len());
        let zero_stats = BatchExecutionStats {
            files_executed: FileCount(0_usize),
            files_from_cache: FileCount(0_usize),
            files_rejected: FileCount(0_usize),
            files_rejected_live: FileCount(0_usize),
        };
        if let Err(err) = self.verify_provider_contract(request.stream_program.provider_contract) {
            self.record_query_run(start, rows_in, FileCount(0_usize), zero_stats);
            return Err(err);
        }
        let app_req = BatchStreamRequest {
            stream_program: request.stream_program.program,
            stream_digest: BatchDigest(request.stream_program.fingerprint.0),
            stream_domain: CacheDomainBounds {
                rule_count: CacheRuleLimit(request.stream_program.domain.rule_count.0),
                kind_count: CacheKindLimit(request.stream_program.domain.kind_count.0),
            },
            stream_entries: request
                .entries
                .into_iter()
                .map(|entry| BatchStreamEntry {
                    stream_path: BatchFilePath(entry.path.0),
                    estimated_len: BatchByteCount(entry.estimated_bytes.0),
                })
                .collect(),
            stream_capture: match request.stream_recording {
                ProfileRecording::Off => ProfileCapture::Quiet,
                ProfileRecording::On => ProfileCapture::Detailed,
            },
            stream_screening: match self.screening {
                ScreeningPolicy::Screened => ScreeningStrategy::Screened,
                ScreeningPolicy::Diagnosed => ScreeningStrategy::Diagnosed,
            },
        };
        let verdict = self
            .batch
            .run_stream(app_req)
            .map(|report| StreamQueryReport {
                live_file_indices: report
                    .live_indices
                    .into_iter()
                    .map(|idx| FileIndex(idx.0))
                    .collect(),
                replayed_file_indices: report
                    .replayed_indices
                    .into_iter()
                    .map(|idx| FileIndex(idx.0))
                    .collect(),
                stats: BatchExecutionStats {
                    files_executed: FileCount(report.counts.executed_live.0),
                    files_from_cache: FileCount(report.counts.replayed_cache.0),
                    files_rejected: FileCount(report.counts.rejected_total.0),
                    files_rejected_live: FileCount(report.counts.rejected_live.0),
                },
                cache_load: match report.cache_status {
                    CacheOpenStatus::Disabled => CacheLoadOutcome::Disabled,
                    CacheOpenStatus::Created => CacheLoadOutcome::Created,
                    CacheOpenStatus::Loaded => CacheLoadOutcome::Loaded,
                },
                profile: self.map_profile(report.profile),
            })
            .map_err(|err| self.map_batch_error(err));
        let (rows_out, stats) = match &verdict {
            Ok(report) => (
                FileCount(
                    report
                        .live_file_indices
                        .len()
                        .saturating_add(report.replayed_file_indices.len()),
                ),
                report.stats,
            ),
            Err(_) => (FileCount(0_usize), zero_stats),
        };
        self.record_query_run(start, rows_in, rows_out, stats);
        verdict
    }

    fn query_multi(&self, request: MultiFileRequest) -> Result<MultiFileReport, QueryError> {
        let start = self.instruments.enter(PointName::from(QueryPoint::Multi));
        let rows_in = FileCount(request.files.len());
        if let Err(err) = self.verify_provider_contract(request.program.provider_contract) {
            let counts = [
                MeasurementCount {
                    name: CountName::from(COUNT_ROWS_IN),
                    value: self.count_amount(rows_in),
                },
                MeasurementCount {
                    name: CountName::from(COUNT_ROWS_OUT),
                    value: self.count_amount(FileCount(0_usize)),
                },
            ];
            self.instruments.leave(start, &counts);
            return Err(err);
        }
        let app_req = BatchMultiRequest {
            has_match_program: request.program.has_match_program,
            match_program: request.program.match_program,
            match_rule_ordinals: request
                .program
                .match_rule_ordinals
                .into_iter()
                .map(|ord| BatchRuleOrdinal(ord.0))
                .collect(),
            extract: request.program.extract,
            compare: request.program.compare,
            compare_rule_ordinals: request
                .program
                .compare_rule_ordinals
                .into_iter()
                .map(|ord| BatchRuleOrdinal(ord.0))
                .collect(),
            expected_hosted: self.to_batch_hosted(request.program.expected_hosted_schemas),
            files_schema: BatchFilesSchemaNames {
                files_relation: BatchHostedRelationName(Box::from(BUILTIN_FILES_RELATION)),
                files_path_col: BatchHostedColumnName(Box::from(FILES_COL_PATH)),
                files_lines_col: BatchHostedColumnName(Box::from(FILES_COL_LINES)),
                files_bytes_col: BatchHostedColumnName(Box::from(FILES_COL_BYTES)),
            },
            entries: request
                .files
                .into_iter()
                .map(|file| BatchInMemoryEntry {
                    entry_path: BatchFilePath(file.path.0),
                    entry_bytes: BatchFileBytes(file.source.0),
                })
                .collect(),
            additional_files: request
                .additional_files
                .into_iter()
                .map(|extra| BatchCorpusEntry {
                    corpus_path: BatchFilePath(extra.path.0),
                    line_count: BatchLineCount(extra.lines.0),
                    byte_len: BatchCorpusBytes(extra.bytes.0),
                })
                .collect(),
            hosted_tables: request.hosted_tables,
            capture: match request.recording {
                ProfileRecording::Off => ProfileCapture::Quiet,
                ProfileRecording::On => ProfileCapture::Detailed,
            },
            rejected_policy: match request.rejected_policy {
                RejectedFilePolicy::ExcludeFromComparison => {
                    BatchRejectedPolicy::ExcludeFromComparison
                }
                RejectedFilePolicy::FailComparison => BatchRejectedPolicy::FailComparison,
            },
        };
        let verdict = self
            .batch
            .run_multi(app_req)
            .map(|report| self.map_multi_report(report))
            .map_err(|err| self.map_batch_error(err));
        let rows_out = match &verdict {
            Ok(report) => FileCount(report.files.len().saturating_add(report.compare_hits.len())),
            Err(_) => FileCount(0_usize),
        };
        let counts = [
            MeasurementCount {
                name: CountName::from(COUNT_ROWS_IN),
                value: self.count_amount(rows_in),
            },
            MeasurementCount {
                name: CountName::from(COUNT_ROWS_OUT),
                value: self.count_amount(rows_out),
            },
        ];
        self.instruments.leave(start, &counts);
        verdict
    }
}
