//! Thin inbound orchestration delegating unified compilation and batch execution to application services.

use super::constants::{
    BUILTIN_FILES_RELATION, COUNT_ROWS_OUT, FILES_COL_BYTES, FILES_COL_LINES, FILES_COL_PATH,
};
use super::errors::QueryError;
use super::interface::{
    LanguageSetServicePort, QueryUseCase, StreamTransportServicePort, StreamingEnabledServicePort,
};
use super::types::{
    AnchorDispatchCount, BatchExecutionProfile, BatchExecutionStats, BatchFiles, BatchPath,
    BatchReport, BatchRequest, CacheIdentityDomain, CacheLoadOutcome, ClauseCount,
    ComparisonCompleteness, CompilePackRequest, CompiledExecutionPlan, CompiledPack,
    CorpusFileMeta, DescriptorSetting, DiagnosticStage, DiskFileEntry, DiskPathKey, DurationNanos,
    FileCount, FileDiagnostic, FileFindings, FileIndex, KindCount, PackRuleCount, PackRuleOrdinal,
    ProfileRecording, ProgramFingerprint, ProviderContractDigest, PullStreamSummary, QueryPoint,
    RecordedProfile, RejectedFile, RejectedFilePolicy, ScreeningPolicy, SourceFile,
    StreamQueryReport, StreamQueryRequest, StreamRunGuard, StreamSpanState, StreamStep,
    StructuralHitCount, SyntaxKindName, VisitedNodeCount,
};
use crate::application::batch::errors::BatchError;
use crate::application::batch::interface::BatchServicePort;
use crate::application::batch::types::{
    BatchByteCount, BatchCollectSource, BatchCompleteness, BatchCorpusBytes, BatchCorpusEntry,
    BatchDiagnosticEntry, BatchDigest, BatchFileBytes, BatchFileHits, BatchFileIndex,
    BatchFileMeta, BatchFileModulePath, BatchFilePath, BatchFilesSchemaNames, BatchInMemoryEntry,
    BatchInMemoryRequest, BatchLanguageIndex, BatchLineCount, BatchMultiRequest, BatchPullItem,
    BatchPullRequest, BatchRejectedEntry, BatchRejectedPolicy, BatchRuleOrdinal, BatchSingleCounts,
    BatchStreamEntry, BatchStreamRequest, BatchUnifiedSource, BuiltinFilesColumnName,
    BuiltinFilesRelationName, DiskWorkItem, MultiLanguageSlot, ProfileCapture, ScreeningStrategy,
    WorkerProfileState,
};
use crate::application::compile::errors::CompileError;
use crate::application::compile::interface::CompileServicePort;
use crate::application::compile::types::{
    CompileBuiltPackInput, CompilePlansPackInput, CompileRuleInput, CompileRuleName,
    CompileSetting, CompileSettingKey, CompileSettingValue, CompiledPackData,
    CompiledPackExecution, CompiledStageOneMatch,
};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{
    CacheDomainBounds, CacheKindLimit, CacheOpenStatus, CacheRuleLimit,
};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_language::Flag;
use ryo_operators::direct_match::schema::ProgramProfile;
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;

/// Inbound use case orchestrating unified query compilation, in-memory/disk, and streaming execution.
pub(super) struct QueryUseCaseImpl<
    LS: LanguageSetServicePort,
    C: CompileServicePort + Send + Sync,
    B: BatchServicePort + Send + Sync,
    T: StreamTransportServicePort,
    I: Instruments + Send + Sync,
> {
    compile: C,
    batch: B,
    screening: ScreeningPolicy,
    instruments: I,
    languages: PhantomData<LS>,
    transport: PhantomData<fn(T)>,
}

impl<LS, C, B, T, I> QueryUseCaseImpl<LS, C, B, T, I>
where
    LS: LanguageSetServicePort,
    C: CompileServicePort + Send + Sync,
    B: BatchServicePort + Send + Sync,
    T: StreamTransportServicePort,
    I: Instruments + Send + Sync,
{
    /// Construct [`QueryUseCaseImpl`] from injected application services and instrumentation.
    pub(super) const fn new(
        languages: PhantomData<LS>,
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
            languages,
            transport: PhantomData,
        }
    }

    fn count_amount(&self, value: FileCount) -> CountAmount {
        let wide = match u64::try_from(value.0) {
            Ok(v) => v,
            Err(_) => u64::MAX,
        };
        CountAmount::from(wide)
    }

    const fn zero_stats(&self) -> BatchExecutionStats {
        BatchExecutionStats {
            files_executed: FileCount(0_usize),
            files_from_cache: FileCount(0_usize),
            files_rejected: FileCount(0_usize),
            files_rejected_live: FileCount(0_usize),
        }
    }

    fn map_compile_settings(&self, settings: Vec<DescriptorSetting>) -> Vec<CompileSetting> {
        settings
            .into_iter()
            .map(|s| CompileSetting {
                setting_key: CompileSettingKey(s.key.0),
                setting_value: CompileSettingValue(s.value.0),
            })
            .collect()
    }

    fn map_batch_error(&self, err: BatchError) -> QueryError {
        match err {
            BatchError::EmptyFiles => QueryError::EmptyFiles,
            BatchError::Walk(w) => QueryError::Walk(w),
            BatchError::Cache(CacheError::ReadIo) => QueryError::CacheReadIo,
            BatchError::Cache(CacheError::WriteIo) => QueryError::CacheWriteIo,
            BatchError::Cache(CacheError::LimitExceeded) => QueryError::CacheLimitExceeded,
            BatchError::Cache(CacheError::Corrupt) => QueryError::CacheCorrupt,
            BatchError::Cache(CacheError::DuplicateKey) => QueryError::CacheDuplicateKey,
            BatchError::Cache(CacheError::EncodingOverflow) => QueryError::EncodingOverflow,
            BatchError::Cache(CacheError::LockTimeout) => QueryError::CacheLockTimeout,
            BatchError::WorkerPanicked => QueryError::WorkerPanicked,
            BatchError::LoaderFailed => QueryError::LoaderFailed,
            BatchError::SinkFailed => QueryError::SinkFailed,
            BatchError::EncodingOverflow => QueryError::EncodingOverflow,
            BatchError::ReservedRelationName => QueryError::ReservedRelationName,
            BatchError::DuplicateRelationName => QueryError::DuplicateRelationName,
            BatchError::DuplicateFilePath => QueryError::DuplicateFilePath,
            BatchError::IncompleteStageOne => QueryError::IncompleteStageOne,
            BatchError::Compare(c) => QueryError::CompareExec(c),
        }
    }

    fn map_compile_error(&self, err: CompileError) -> QueryError {
        match err {
            CompileError::EmptyProviderIdentity => QueryError::EmptyProviderIdentity,
            CompileError::EmptyLanguages => QueryError::EmptyLanguages,
            CompileError::DuplicateLanguageName => QueryError::DuplicateLanguageName,
            CompileError::EmptyRulePack => QueryError::EmptyRulePack,
            CompileError::BlankRule => QueryError::BlankRule,
            CompileError::InvalidVocabulary => QueryError::InvalidVocabulary,
            CompileError::UnknownLanguage { rule, language } => {
                QueryError::UnknownLanguage { rule, language }
            }
            CompileError::AmbiguousLanguage { rule } => QueryError::AmbiguousLanguage { rule },
            CompileError::PatternPlanFailed { rule, detail } => {
                QueryError::PatternPlanFailed { rule, detail }
            }
            CompileError::ComparePlanFailed { rule, detail } => {
                QueryError::ComparePlanFailed { rule, detail }
            }
            CompileError::ConflictingExtractSchema => QueryError::ConflictingExtractSchema,
            CompileError::Direct(d) => QueryError::DirectCompile(d),
            CompileError::Compare(c) => QueryError::CompareCompile(c),
            CompileError::ReservedRelationName => QueryError::ReservedRelationName,
            CompileError::RuleOrdinalMismatch => QueryError::RuleOrdinalMismatch,
        }
    }

    fn map_profile(&self, state: WorkerProfileState) -> RecordedProfile {
        match state {
            WorkerProfileState::Quiet => RecordedProfile::Off,
            WorkerProfileState::Detailed(profile) => {
                RecordedProfile::Recorded(BatchExecutionProfile {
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

    const fn map_stats(&self, counts: BatchSingleCounts) -> BatchExecutionStats {
        BatchExecutionStats {
            files_executed: FileCount(counts.executed_live.0),
            files_from_cache: FileCount(counts.replayed_cache.0),
            files_rejected: FileCount(counts.rejected_total.0),
            files_rejected_live: FileCount(counts.rejected_live.0),
        }
    }

    const fn map_completeness(&self, completeness: BatchCompleteness) -> ComparisonCompleteness {
        match completeness {
            BatchCompleteness::Complete => ComparisonCompleteness::Complete,
            BatchCompleteness::PartialExcludedRejected { excluded_count } => {
                ComparisonCompleteness::PartialExcludedRejected {
                    excluded_files: FileCount(excluded_count.0),
                }
            }
        }
    }

    const fn map_cache_status(&self, status: CacheOpenStatus) -> CacheLoadOutcome {
        match status {
            CacheOpenStatus::Disabled => CacheLoadOutcome::Disabled,
            CacheOpenStatus::Created => CacheLoadOutcome::Created,
            CacheOpenStatus::Loaded => CacheLoadOutcome::Loaded,
        }
    }

    const fn map_rejected_policy(&self, policy: RejectedFilePolicy) -> BatchRejectedPolicy {
        match policy {
            RejectedFilePolicy::ExcludeFromComparison => BatchRejectedPolicy::ExcludeFromComparison,
            RejectedFilePolicy::FailComparison => BatchRejectedPolicy::FailComparison,
        }
    }

    fn map_file_findings(&self, entries: Vec<BatchFileHits>) -> Vec<FileFindings> {
        entries
            .into_iter()
            .map(|e| FileFindings {
                file_index: FileIndex(e.entry_index.0),
                path: BatchPath(e.entry_path.0),
                hits: e.direct_hits,
            })
            .collect()
    }

    fn builtin_files_schema(&self) -> BatchFilesSchemaNames {
        BatchFilesSchemaNames {
            files_relation: BuiltinFilesRelationName(Box::from(BUILTIN_FILES_RELATION)),
            files_path_col: BuiltinFilesColumnName(Box::from(FILES_COL_PATH)),
            files_lines_col: BuiltinFilesColumnName(Box::from(FILES_COL_LINES)),
            files_bytes_col: BuiltinFilesColumnName(Box::from(FILES_COL_BYTES)),
        }
    }

    fn map_in_memory(&self, files: Vec<SourceFile>) -> Vec<BatchInMemoryEntry> {
        files
            .into_iter()
            .map(|f| BatchInMemoryEntry {
                entry_path: BatchFilePath(f.path.0),
                entry_bytes: BatchFileBytes(f.source.0),
                entry_meta: BatchFileMeta {
                    meta_executable: f.meta.executable,
                    meta_readable: f.meta.readable,
                    meta_module: BatchFileModulePath(f.meta.module.0),
                },
            })
            .collect()
    }

    fn merge_disk_entries(
        &self,
        files: Vec<DiskFileEntry>,
        overrides: Vec<SourceFile>,
    ) -> Result<Vec<DiskWorkItem>, QueryError> {
        let mut seen_disk: BTreeSet<DiskPathKey<'_>> = BTreeSet::new();
        for disk in &files {
            if !seen_disk.insert(DiskPathKey(disk.path.0.as_str())) {
                return Err(QueryError::DuplicateFilePath);
            }
        }
        let mut by_path: BTreeMap<BatchFilePath, (usize, BatchFileBytes, BatchFileMeta)> =
            BTreeMap::new();
        for (ord, f) in overrides.into_iter().enumerate() {
            let meta = BatchFileMeta {
                meta_executable: f.meta.executable,
                meta_readable: f.meta.readable,
                meta_module: BatchFileModulePath(f.meta.module.0),
            };
            if by_path
                .insert(
                    BatchFilePath(f.path.0),
                    (ord, BatchFileBytes(f.source.0), meta),
                )
                .is_some()
            {
                return Err(QueryError::DuplicateFilePath);
            }
        }
        let mut merged: Vec<DiskWorkItem> = files
            .into_iter()
            .map(|d| {
                let path = BatchFilePath(d.path.0);
                match by_path.remove_entry(&path) {
                    Some((entry_path, (_, entry_bytes, entry_meta))) => {
                        DiskWorkItem::Override(BatchInMemoryEntry {
                            entry_path,
                            entry_bytes,
                            entry_meta,
                        })
                    }
                    None => DiskWorkItem::OnDisk {
                        path,
                        module: BatchFileModulePath(d.module.0),
                    },
                }
            })
            .collect();
        let mut extras: Vec<(usize, DiskWorkItem)> = by_path
            .into_iter()
            .map(|(entry_path, (ord, entry_bytes, entry_meta))| {
                (
                    ord,
                    DiskWorkItem::Override(BatchInMemoryEntry {
                        entry_path,
                        entry_bytes,
                        entry_meta,
                    }),
                )
            })
            .collect();
        extras.sort_unstable_by_key(|(ord, _)| *ord);
        merged.extend(extras.into_iter().map(|(_, item)| item));
        Ok(merged)
    }

    fn map_corpus_entries(&self, additional: Vec<CorpusFileMeta>) -> Vec<BatchCorpusEntry> {
        additional
            .into_iter()
            .map(|e| BatchCorpusEntry {
                corpus_path: BatchFilePath(e.path.0),
                line_count: BatchLineCount(e.lines.0),
                byte_len: BatchCorpusBytes(e.bytes.0),
            })
            .collect()
    }

    fn map_indices(&self, indices: Vec<BatchFileIndex>) -> Vec<FileIndex> {
        indices.into_iter().map(|i| FileIndex(i.0)).collect()
    }

    fn map_rejected(&self, entries: Vec<BatchRejectedEntry>) -> Vec<RejectedFile> {
        entries
            .into_iter()
            .map(|e| RejectedFile {
                file_index: FileIndex(e.rejected_index.0),
                path: BatchPath(e.rejected_path.0),
                diagnostics: e.rejected_spans,
            })
            .collect()
    }

    fn map_diagnostics(&self, entries: Vec<BatchDiagnosticEntry>) -> Vec<FileDiagnostic> {
        entries
            .into_iter()
            .map(|e| FileDiagnostic {
                file_index: FileIndex(e.diag_index.0),
                path: BatchPath(e.diag_path.0),
                stage: DiagnosticStage::StageOne,
                spans: e.diag_spans,
            })
            .collect()
    }

    const fn map_capture(&self, recording: ProfileRecording) -> ProfileCapture {
        match recording {
            ProfileRecording::Off => ProfileCapture::Quiet,
            ProfileRecording::On => ProfileCapture::Detailed,
        }
    }

    const fn map_screening(&self) -> ScreeningStrategy {
        match self.screening {
            ScreeningPolicy::Screened => ScreeningStrategy::Screened,
            ScreeningPolicy::Diagnosed => ScreeningStrategy::Diagnosed,
        }
    }

    fn build_pull_request(&self, request: BatchRequest) -> Result<BatchPullRequest, QueryError> {
        let is_empty = match &request.files {
            BatchFiles::Memory(files) => files.is_empty(),
            BatchFiles::Disk {
                files, overrides, ..
            } => files.is_empty() && overrides.is_empty(),
        };
        if is_empty
            && (matches!(
                request.program.execution,
                CompiledExecutionPlan::SingleFile { .. }
            ) || request.additional_files.is_empty())
        {
            return Err(QueryError::EmptyFiles);
        }
        let (capture, screening) = (self.map_capture(request.recording), self.map_screening());
        let collect_source = match request.files {
            BatchFiles::Memory(files) => BatchCollectSource::InMemory(self.map_in_memory(files)),
            BatchFiles::Disk {
                root,
                files,
                overrides,
            } => BatchCollectSource::Disk {
                root,
                entries: self.merge_disk_entries(files, overrides)?,
            },
        };
        match request.program.execution {
            CompiledExecutionPlan::SingleFile { program } => {
                Ok(BatchPullRequest::Single(Box::new(BatchInMemoryRequest {
                    in_mem_program: *program,
                    in_mem_digest: BatchDigest(request.program.fingerprint.0),
                    in_mem_domain: CacheDomainBounds {
                        rule_count: CacheRuleLimit(request.program.domain.rule_count.0),
                        kind_count: CacheKindLimit(request.program.domain.kind_count.0),
                    },
                    in_mem_source: collect_source,
                    in_mem_capture: capture,
                    in_mem_screening: screening,
                })))
            }
            CompiledExecutionPlan::Unified {
                languages,
                compare,
                compare_rule_ordinals,
            } => Ok(BatchPullRequest::Multi(Box::new(BatchMultiRequest {
                languages,
                compare,
                compare_rule_ordinals: compare_rule_ordinals
                    .into_iter()
                    .map(|ord| BatchRuleOrdinal(ord.0))
                    .collect(),
                files_schema: self.builtin_files_schema(),
                source: BatchUnifiedSource::from(collect_source),
                additional_files: self.map_corpus_entries(request.additional_files),
                screening,
                capture,
                rejected_policy: self.map_rejected_policy(request.rejected_policy),
            }))),
        }
    }

    fn from_compiled_pack_data(&self, data: CompiledPackData) -> CompiledPack {
        let (execution, profile, kind_names) = match data.execution {
            CompiledPackExecution::SingleFile {
                program,
                kind_names,
            } => {
                let profile = program.profile.clone();
                let kinds = kind_names
                    .into_iter()
                    .map(|n| SyntaxKindName(n.0))
                    .collect();
                (
                    CompiledExecutionPlan::SingleFile { program },
                    profile,
                    kinds,
                )
            }
            CompiledPackExecution::Unified {
                languages,
                compare,
                compare_rule_ordinals,
            } => {
                let primary_kinds: Box<[SyntaxKindName]> = match languages.first() {
                    Some(f) => f
                        .kind_names
                        .iter()
                        .map(|n| SyntaxKindName(n.0.clone()))
                        .collect(),
                    None => Box::from([]),
                };
                let mapped_langs: Box<[MultiLanguageSlot]> = languages
                    .into_vec()
                    .into_iter()
                    .map(|l| {
                        let (has_match_program, match_program) = match l.stage_one_match {
                            CompiledStageOneMatch::Absent => (Flag::Lowered, l.empty_program),
                            CompiledStageOneMatch::Present(prog) => (Flag::Raised, *prog),
                        };
                        MultiLanguageSlot {
                            language_index: BatchLanguageIndex(l.language_index.0),
                            has_match_program,
                            match_program,
                            match_rule_ordinals: l
                                .match_rule_ordinals
                                .into_iter()
                                .map(|o| BatchRuleOrdinal(o.0))
                                .collect(),
                            has_extract: l.has_extract,
                            extract: l.extract,
                        }
                    })
                    .collect();
                let profile = mapped_langs
                    .first()
                    .map_or_else(ProgramProfile::empty, |f| f.match_program.profile.clone());
                (
                    CompiledExecutionPlan::Unified {
                        languages: mapped_langs,
                        compare,
                        compare_rule_ordinals: compare_rule_ordinals
                            .into_iter()
                            .map(|o| PackRuleOrdinal(o.0))
                            .collect(),
                    },
                    profile,
                    primary_kinds,
                )
            }
        };
        CompiledPack {
            execution,
            fingerprint: ProgramFingerprint(data.fingerprint.0),
            provider_contract: ProviderContractDigest(data.provider_contract.0),
            domain: CacheIdentityDomain {
                rule_count: PackRuleCount(data.rule_count.0),
                kind_count: KindCount(data.kind_count.0),
            },
            profile,
            kind_names,
            extract_clauses: ClauseCount(data.extract_clause_count.0),
            compare_clauses: ClauseCount(data.compare_clause_count.0),
        }
    }

    fn count_input_files(&self, files: &BatchFiles) -> FileCount {
        match files {
            BatchFiles::Memory(files) => FileCount(files.len()),
            BatchFiles::Disk {
                files, overrides, ..
            } => FileCount(files.len().saturating_add(overrides.len())),
        }
    }

    fn verify_provider_contract(&self, actual: ProviderContractDigest) -> Result<(), QueryError> {
        if actual != ProviderContractDigest(self.compile.provider_contract().0) {
            return Err(QueryError::ProviderContractMismatch);
        }
        Ok(())
    }
}

impl<LS, C, B, T, I> QueryUseCase for QueryUseCaseImpl<LS, C, B, T, I>
where
    LS: LanguageSetServicePort,
    C: CompileServicePort + Send + Sync,
    B: BatchServicePort + Send + Sync,
    T: StreamTransportServicePort,
    I: Instruments + Send + Sync,
{
    type Languages = LS;
    type Transport = T;

    fn compile(&self, request: CompilePackRequest) -> Result<CompiledPack, QueryError> {
        let start = self.instruments.enter(PointName::from(QueryPoint::Compile));
        let raw = match request {
            CompilePackRequest::FromBuilt { rules, settings } => {
                self.compile.compile_built(CompileBuiltPackInput {
                    rules: rules
                        .into_iter()
                        .map(|r| CompileRuleInput {
                            rule_name: CompileRuleName(r.name.0),
                            spec: r.spec,
                        })
                        .collect(),
                    settings: self.map_compile_settings(settings),
                })
            }
            CompilePackRequest::FromPlans {
                rule_names,
                settings,
                plans,
            } => self.compile.compile_plans(CompilePlansPackInput {
                rule_names: rule_names
                    .into_iter()
                    .map(|name| CompileRuleName(name.0))
                    .collect(),
                settings: self.map_compile_settings(settings),
                plans,
            }),
        };
        let verdict = raw
            .map(|data| self.from_compiled_pack_data(data))
            .map_err(|err| self.map_compile_error(err));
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

    fn query(&self, request: BatchRequest) -> Result<BatchReport, QueryError> {
        let mut guard = StreamRunGuard {
            instruments: &self.instruments,
            span: StreamSpanState::Active(self.instruments.enter(PointName::from(QueryPoint::Run))),
            rows_in: self.count_input_files(&request.files),
            rows_out: FileCount(0_usize),
            stats: self.zero_stats(),
        };
        self.verify_provider_contract(request.program.provider_contract)?;
        let report = match self.build_pull_request(request)? {
            BatchPullRequest::Single(req) => {
                let report = self
                    .batch
                    .run_in_memory(*req)
                    .map_err(|err| self.map_batch_error(err))?;
                BatchReport {
                    files: self.map_file_findings(report.file_hits),
                    rejected_files: self.map_rejected(report.rejected),
                    diagnostics: self.map_diagnostics(report.diagnostics),
                    live_file_indices: self.map_indices(report.live_indices),
                    replayed_file_indices: self.map_indices(report.replayed_indices),
                    unreadable_file_indices: self.map_indices(report.unreadable_indices),
                    compare_hits: Vec::new(),
                    completeness: ComparisonCompleteness::Complete,
                    stats: self.map_stats(report.counts),
                    cache_load: self.map_cache_status(report.cache_status),
                    profile: self.map_profile(report.profile),
                }
            }
            BatchPullRequest::Multi(req) => {
                let report = self
                    .batch
                    .run_multi(*req)
                    .map_err(|err| self.map_batch_error(err))?;
                BatchReport {
                    files: self.map_file_findings(report.file_hits),
                    rejected_files: self.map_rejected(report.rejected),
                    diagnostics: self.map_diagnostics(report.diagnostics),
                    live_file_indices: self.map_indices(report.live_indices),
                    replayed_file_indices: Vec::new(),
                    unreadable_file_indices: self.map_indices(report.unreadable_indices),
                    compare_hits: report.compare_hits,
                    completeness: self.map_completeness(report.completeness),
                    stats: self.map_stats(report.counts),
                    cache_load: CacheLoadOutcome::Disabled,
                    profile: self.map_profile(report.profile),
                }
            }
        };
        guard.rows_out = FileCount(report.files.len().saturating_add(report.compare_hits.len()));
        guard.stats = report.stats;
        Ok(report)
    }

    fn query_stream(&self, request: StreamQueryRequest) -> Result<StreamQueryReport, QueryError>
    where
        Self::Transport: StreamingEnabledServicePort,
    {
        let mut guard = StreamRunGuard {
            instruments: &self.instruments,
            span: StreamSpanState::Active(self.instruments.enter(PointName::from(QueryPoint::Run))),
            rows_in: FileCount(request.entries.len()),
            rows_out: FileCount(0_usize),
            stats: self.zero_stats(),
        };
        self.verify_provider_contract(request.stream_program.provider_contract)?;
        let (capture, screening) = (
            self.map_capture(request.stream_recording),
            self.map_screening(),
        );
        let stream_entries: Vec<BatchStreamEntry> = request
            .entries
            .into_iter()
            .map(|entry| BatchStreamEntry {
                stream_path: BatchFilePath(entry.path.0),
                estimated_len: BatchByteCount(entry.estimated_bytes.0),
            })
            .collect();
        let report = match request.stream_program.execution {
            CompiledExecutionPlan::SingleFile { program } => {
                let report = self
                    .batch
                    .run_stream(BatchStreamRequest {
                        stream_program: *program,
                        stream_digest: BatchDigest(request.stream_program.fingerprint.0),
                        stream_domain: CacheDomainBounds {
                            rule_count: CacheRuleLimit(request.stream_program.domain.rule_count.0),
                            kind_count: CacheKindLimit(request.stream_program.domain.kind_count.0),
                        },
                        stream_entries,
                        stream_capture: capture,
                        stream_screening: screening,
                    })
                    .map_err(|err| self.map_batch_error(err))?;
                StreamQueryReport {
                    live_file_indices: self.map_indices(report.live_indices),
                    replayed_file_indices: self.map_indices(report.replayed_indices),
                    unreadable_file_indices: self.map_indices(report.unreadable_indices),
                    compare_hits: Vec::new(),
                    completeness: ComparisonCompleteness::Complete,
                    stats: self.map_stats(report.counts),
                    cache_load: self.map_cache_status(report.cache_status),
                    profile: self.map_profile(report.profile),
                }
            }
            CompiledExecutionPlan::Unified {
                languages,
                compare,
                compare_rule_ordinals,
            } => {
                let report = self
                    .batch
                    .run_multi(BatchMultiRequest {
                        languages,
                        compare,
                        compare_rule_ordinals: compare_rule_ordinals
                            .into_iter()
                            .map(|ord| BatchRuleOrdinal(ord.0))
                            .collect(),
                        files_schema: self.builtin_files_schema(),
                        source: BatchUnifiedSource::Stream(stream_entries),
                        additional_files: self.map_corpus_entries(request.additional_files),
                        screening,
                        capture,
                        rejected_policy: self.map_rejected_policy(request.rejected_policy),
                    })
                    .map_err(|err| self.map_batch_error(err))?;
                StreamQueryReport {
                    live_file_indices: self.map_indices(report.live_indices),
                    replayed_file_indices: Vec::new(),
                    unreadable_file_indices: self.map_indices(report.unreadable_indices),
                    compare_hits: report.compare_hits,
                    completeness: self.map_completeness(report.completeness),
                    stats: self.map_stats(report.counts),
                    cache_load: CacheLoadOutcome::Disabled,
                    profile: self.map_profile(report.profile),
                }
            }
        };
        guard.rows_out = FileCount(
            report
                .live_file_indices
                .len()
                .saturating_add(report.replayed_file_indices.len())
                .saturating_add(report.compare_hits.len()),
        );
        guard.stats = report.stats;
        Ok(report)
    }

    fn open_stream(
        &self,
        request: BatchRequest,
    ) -> Result<impl Iterator<Item = Result<StreamStep, QueryError>> + '_, QueryError> {
        let iter = self
            .instruments
            .measure(PointName::from(QueryPoint::Run), || {
                self.verify_provider_contract(request.program.provider_contract)?;
                self.batch
                    .open_pull_stream(self.build_pull_request(request)?)
                    .map_err(|err| self.map_batch_error(err))
            })?;
        let mapped = iter.map(move |item| match item {
            Err(err) => Err(self.map_batch_error(err)),
            Ok(BatchPullItem::Window(entries)) => {
                Ok(StreamStep::Window(self.map_file_findings(entries)))
            }
            Ok(BatchPullItem::Done {
                compare_hits,
                summary: done,
            }) => Ok(StreamStep::Done {
                compare_hits,
                summary: Box::new(PullStreamSummary {
                    rejected_files: self.map_rejected(done.rejected),
                    diagnostics: self.map_diagnostics(done.diagnostics),
                    live_file_indices: self.map_indices(done.live_indices),
                    replayed_file_indices: self.map_indices(done.replayed_indices),
                    unreadable_file_indices: self.map_indices(done.unreadable_indices),
                    completeness: self.map_completeness(done.completeness),
                    stats: self.map_stats(done.counts),
                    cache_load: self.map_cache_status(done.cache_status),
                    profile: self.map_profile(done.profile),
                }),
            }),
        });
        Ok(self
            .instruments
            .measure_pulls(PointName::from(QueryPoint::Run), mapped))
    }
}
