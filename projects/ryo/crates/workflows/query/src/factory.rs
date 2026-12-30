//! Composition root wiring RyoQL planners, compilers, direct-match, warm cache, and scheduler.

use crate::application::batch::errors::BatchError;
use crate::application::batch::types::{
    BatchFileBytes, BatchFileIndex, BatchFilePath, CacheSessionHandle, MultiWorkBatch,
    MultiWorkerRecord, MultiWorkerSummary, ProfileCapture, RetainedSinglePayload,
    ScreeningStrategy, SingleWorkBatch, SingleWorkSource, SingleWorkerRecord, SingleWorkerSummary,
    WorkerCacheOrigin, WorkerErrorSlot, WorkerProfileState,
};
use crate::application::compile::interface::CompileServicePort;
use crate::application::compile::types::{
    BuiltinFilesSchemaNames, CompileAdapterId, CompileHostedColumnName, CompileHostedRelationName,
    CompileProviderId, CompileSetting, CompileSettingKey, CompileSettingValue, ProviderCompileMeta,
};
use crate::application::stream_sink::errors::StreamSinkError;
use crate::application::stream_sink::interface::StreamSinkServicePort;
use crate::application::stream_sink::types::{
    StreamCacheSession, StreamCommitInput, StreamCommitKey, StreamFileIndex,
};
use crate::inbound::use_cases::query::constants::{
    BUILTIN_FILES_RELATION, EMPTY_MODULE_TEXT, FILES_COL_BYTES, FILES_COL_LINES, FILES_COL_PATH,
    STREAM_CHUNK_HITS,
};
use crate::inbound::use_cases::query::interface::{
    FileLoaderServicePort, QuerySinkServicePort, QueryUseCase,
};
use crate::inbound::use_cases::query::types::{
    AnchorDispatchCount, BatchCache, BatchPath, ByteLength, CacheDisposition, DurationNanos,
    ExecutionWorkers, FileContextMeta, FileDelivery, FileHitChunk, FileIndex, FileModulePath,
    QueryModuleSource, QuerySettings, StructuralHitCount, VisitedNodeCount,
};
use crate::outbound::cache::constants::{
    DEFAULT_MAX_ENTRIES, DEFAULT_MAX_FILE_BYTES, DEFAULT_MAX_HITS_PER_FILE, DEFAULT_MAX_PATH_BYTES,
};
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    BatchToken, CacheByteCount, CacheEntryCap, CacheEntryPath, CacheFileByteCap, CacheFileHitCap,
    CacheKey, CacheLimits, CacheModuleId, CachePathByteCap, CacheProbe, CacheReplayStep,
    CacheStorage, CachedOutcome, SourceSha256,
};
use crate::outbound::scheduler::constants::MAX_INFLIGHT_BYTES;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::{
    BudgetLimitBytes, ItemIndex, OpenWorkerState, StepVerdict, WorkerCount, WorkerPolicy,
};
use instrumentation::Instruments;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::{Flag, NameText, SyntaxAcceptance};
use ryo_operators::compare::concepts::{compare_compiler, compare_executor};
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::schema::ExtractedRow;
use ryo_operators::direct_match::concepts::{
    compiler as dm_compiler, decision_dag, evaluator, flow_reachability, matcher, screener,
    token_roots,
};
use ryo_operators::direct_match::interface::{
    DirectHitSinkServicePort, DirectMatchServicePort, DirectMatchStreamServicePort as _,
};
use ryo_operators::direct_match::schema::{DirectHit, ExecutionProfile, FileContext};
use ryo_operators::direct_match::types::{
    DirectExtractPlan, DirectMatchStreamBind, ProfiledStreamExecutionRequest,
    StreamExecutionRequest,
};
use ryo_operators::walk_runner;
use ryo_plan::compare_plan::concepts::compare_lowerer;
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::concepts::pattern_lowerer;
use ryo_ryoql::pattern::types::PatternLibrary;
use sha2::{Digest as _, Sha256};
use std::sync::Arc;

struct WorkerLane<DM, H, R> {
    matcher: DM,
    hit_sink: H,
    profile: WorkerProfileState,
    records: Vec<R>,
    error: WorkerErrorSlot,
}

#[derive(Clone, Copy)]
struct ProfileSnapshot {
    wall_ns: DurationNanos,
    nodes: VisitedNodeCount,
    dispatches: AnchorDispatchCount,
    hits: StructuralHitCount,
}

impl ProfileSnapshot {
    const ZERO: Self = Self {
        wall_ns: DurationNanos(0_u64),
        nodes: VisitedNodeCount(0_usize),
        dispatches: AnchorDispatchCount(0_usize),
        hits: StructuralHitCount(0_usize),
    };

    fn from_state(state: &WorkerProfileState) -> Self {
        let WorkerProfileState::Detailed(e) = state else {
            return Self::ZERO;
        };
        Self {
            wall_ns: DurationNanos(e.walk.total_walk_ns),
            nodes: VisitedNodeCount(e.nodes_visited.0),
            dispatches: AnchorDispatchCount(e.anchor_dispatches.0),
            hits: StructuralHitCount(e.structural_hits.0),
        }
    }

    fn delta_since(self, base: Self) -> Self {
        Self {
            wall_ns: DurationNanos(self.wall_ns.0.saturating_sub(base.wall_ns.0)),
            nodes: VisitedNodeCount(self.nodes.0.saturating_sub(base.nodes.0)),
            dispatches: AnchorDispatchCount(self.dispatches.0.saturating_sub(base.dispatches.0)),
            hits: StructuralHitCount(self.hits.0.saturating_sub(base.hits.0)),
        }
    }
}

enum PreparedBytes<'a> {
    Borrowed(ByteSlice<'a>),
    Owned(BatchFileBytes),
}

struct SinglePreparedFile<'a> {
    path: &'a BatchFilePath,
    bytes: PreparedBytes<'a>,
    byte_count: ByteLength,
    meta: FileContextMeta,
    cache_key: StreamCommitKey,
}

struct PreparedModules {
    library: PatternLibrary,
    settings: Vec<CompileSetting>,
}

fn prepare_single_entry<'a, L: FileLoaderServicePort>(
    source: &'a SingleWorkSource,
    loader: &L,
    cache_session: CacheSessionHandle,
    idx: ItemIndex,
) -> Result<SinglePreparedFile<'a>, BatchError> {
    let (path, bytes, meta) = match source {
        SingleWorkSource::InMemory(entries) => {
            let entry = entries.get(idx.0).ok_or(BatchError::LoaderFailed)?;
            (
                &entry.entry_path,
                PreparedBytes::Borrowed(ByteSlice::from(entry.entry_bytes.0.as_slice())),
                FileContextMeta {
                    executable: Flag::Lowered,
                    readable: Flag::Raised,
                    module: FileModulePath(Box::from(EMPTY_MODULE_TEXT)),
                },
            )
        }
        SingleWorkSource::Stream(paths) => {
            let path = paths.get(idx.0).ok_or(BatchError::LoaderFailed)?;
            let loaded = loader
                .load_file(FileIndex(idx.0), &BatchPath(path.0.clone()))
                .map_err(|_| BatchError::LoaderFailed)?;
            (
                path,
                PreparedBytes::Owned(BatchFileBytes(loaded.source.0)),
                loaded.meta,
            )
        }
    };
    let raw: &[u8] = match &bytes {
        PreparedBytes::Borrowed(slice) => <&[u8]>::from(*slice),
        PreparedBytes::Owned(buf) => buf.0.as_slice(),
    };
    let byte_len = u64::try_from(raw.len()).map_err(|_| BatchError::EncodingOverflow)?;
    let cache_key = match cache_session {
        CacheSessionHandle::Disabled => StreamCommitKey::Disabled,
        CacheSessionHandle::Active(_) => StreamCommitKey::Enabled(CacheKey {
            path: CacheEntryPath(Arc::from(path.0.as_str())),
            source_len: CacheByteCount(byte_len),
            source_sha256: SourceSha256(Sha256::digest(raw).into()),
            executable: meta.executable,
            readable: meta.readable,
            module: CacheModuleId(Arc::from(meta.module.0.as_ref())),
        }),
    };
    Ok(SinglePreparedFile {
        path,
        bytes,
        byte_count: ByteLength(byte_len),
        meta,
        cache_key,
    })
}

fn build_compare_service<I: Instruments + Send + Sync>(instruments: I) -> impl CompareServicePort {
    let i = &instruments;
    let pat = pattern_lower::factory::new(pattern_lowerer::factory::new(i.clone()), i.clone());
    let cmp = compare_lowerer::factory::new(pat, i.clone());
    ryo_operators::compare::factory::new(
        dm_compiler::factory::new(i.clone()),
        compare_compiler::factory::new(cmp, i.clone()),
        compare_executor::factory::new(i.clone()),
        instruments,
    )
}

fn build_compile_service<P, I>(
    settings: &QuerySettings,
    provider: &P,
    instruments: I,
) -> impl CompileServicePort + use<P, I>
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    I: Instruments + Send + Sync,
{
    let prepared_pat = build_module_library(&settings.modules);
    let prepared_cmp = build_module_library(&settings.modules);
    let compile_meta = ProviderCompileMeta {
        adapter_id: CompileAdapterId(Box::from(settings.adapter_id.0.as_str())),
        provider_identity: CompileProviderId(provider.provider_identity().0),
        vocab: provider.grammar(),
        capabilities: provider.capabilities(),
        module_settings: prepared_pat.settings,
        builtin_files: BuiltinFilesSchemaNames {
            relation_name: CompileHostedRelationName(Box::from(BUILTIN_FILES_RELATION)),
            path_col: CompileHostedColumnName(Box::from(FILES_COL_PATH)),
            lines_col: CompileHostedColumnName(Box::from(FILES_COL_LINES)),
            bytes_col: CompileHostedColumnName(Box::from(FILES_COL_BYTES)),
        },
    };
    let i = &instruments;
    let pattern_planner = ryo_plan::factory::new(
        ryo_ryoql::factory::new(
            ryo_ryoql::query_tokens::factory::new(i.clone()),
            prepared_pat.library,
            i.clone(),
        ),
        pattern_lower::factory::new(pattern_lowerer::factory::new(i.clone()), i.clone()),
        i.clone(),
    );
    let compare_planner = ryo_plan::compare_plan::factory::new(
        ryo_ryoql::factory::new(
            ryo_ryoql::query_tokens::factory::new(i.clone()),
            prepared_cmp.library,
            i.clone(),
        ),
        compare_lowerer::factory::new(
            pattern_lower::factory::new(pattern_lowerer::factory::new(i.clone()), i.clone()),
            i.clone(),
        ),
        i.clone(),
    );
    crate::application::compile::factory::new(
        compile_meta,
        pattern_planner,
        compare_planner,
        dm_compiler::factory::new(i.clone()),
        build_compare_service(i.clone()),
        instruments,
    )
}

fn build_direct_match<'a, P, I>(provider: &'a P, instruments: I) -> impl DirectMatchServicePort + 'a
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    I: Instruments + Send + Sync + 'a,
{
    let i = &instruments;
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(
            evaluator::factory::new(flow_reachability::factory::new(i.clone()), i.clone()),
            i.clone(),
        ),
        token_roots::factory::new(i.clone()),
        i.clone(),
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(i.clone()),
        decision_dag::factory::new(i.clone()),
        evaluator::factory::new(flow_reachability::factory::new(i.clone()), i.clone()),
        i.clone(),
    );
    ryo_operators::factory::new(provider, runner, instruments)
}

fn build_module_library(modules: &[QueryModuleSource]) -> PreparedModules {
    let mut library = PatternLibrary::empty();
    let mut sorted: Vec<&QueryModuleSource> = modules.iter().collect();
    sorted.sort_unstable_by(|lhs, rhs| lhs.name.0.cmp(&rhs.name.0));
    let mut settings = Vec::with_capacity(sorted.len());
    for module in sorted {
        let name = module.name.0.as_str();
        if !name.trim().is_empty() {
            drop(
                library
                    .0
                    .insert(name.into(), module.source.0.as_str().into()),
            );
            settings.push(CompileSetting {
                setting_key: CompileSettingKey(Box::from(name)),
                setting_value: CompileSettingValue(Box::from(module.source.0.as_str())),
            });
        }
    }
    PreparedModules { library, settings }
}

fn replay_cached_entry<C: CacheOutboundPort, S: QuerySinkServicePort>(
    cache: &C,
    sink: &S,
    token: BatchToken,
    batch: &SingleWorkBatch,
    file_index: BatchFileIndex,
    prepared: &SinglePreparedFile<'_>,
    cache_key: &CacheKey,
) -> Result<SingleWorkerRecord, BatchError> {
    let replay = cache.open_replay(token, cache_key)?;
    let is_stream = matches!(batch.source, SingleWorkSource::Stream(_));
    let mut collected_hits = Vec::new();
    let (acceptance, tail_hits, diagnostics) = loop {
        match cache.next_replay_step(token, replay)? {
            CacheReplayStep::Chunk(chunk) => {
                if is_stream {
                    if !chunk.is_empty() {
                        sink.on_file_chunk(FileIndex(file_index.0), FileHitChunk(&chunk))
                            .map_err(|_| BatchError::SinkFailed)?;
                    }
                } else {
                    collected_hits.extend(chunk);
                }
            }
            CacheReplayStep::Complete {
                acceptance,
                tail_hits,
                diagnostics,
            } => break (acceptance, tail_hits, diagnostics),
        }
    };
    let payload = if is_stream {
        sink.on_file(FileDelivery {
            file_index: FileIndex(file_index.0),
            path: BatchPath(prepared.path.0.clone()),
            acceptance,
            hits: tail_hits,
            diagnostics,
            cache_disposition: CacheDisposition::Replayed,
            source_bytes: prepared.byte_count,
            wall_ns: ProfileSnapshot::ZERO.wall_ns,
            nodes_visited: ProfileSnapshot::ZERO.nodes,
            anchor_dispatches: ProfileSnapshot::ZERO.dispatches,
            structural_hits: ProfileSnapshot::ZERO.hits,
        })
        .map_err(|_| BatchError::SinkFailed)?;
        RetainedSinglePayload::Streamed
    } else {
        collected_hits.extend(tail_hits);
        RetainedSinglePayload::Collected {
            hits: collected_hits,
            diagnostics,
        }
    };
    Ok(SingleWorkerRecord {
        index: file_index,
        path: prepared.path.clone(),
        acceptance,
        origin: WorkerCacheOrigin::Replayed,
        payload,
    })
}

fn build_single_scheduler<'a, DM, H, O, C, L, S, I>(
    worker_policy: WorkerPolicy,
    budget: BudgetLimitBytes,
    open: O,
    cache: C,
    loader: L,
    sink: Arc<S>,
    instruments: I,
) -> impl SchedulerOutboundPort<SingleWorkBatch, Output = SingleWorkerSummary> + 'a
where
    DM: DirectMatchServicePort + 'a,
    H: StreamSinkServicePort + 'a,
    O: Fn(&SingleWorkBatch) -> OpenWorkerState<WorkerLane<DM, H, SingleWorkerRecord>>
        + Send
        + Sync
        + 'a,
    C: CacheOutboundPort + Clone + Send + Sync + 'a,
    L: FileLoaderServicePort + 'a,
    S: QuerySinkServicePort + 'a,
    I: Instruments + Send + Sync + 'a,
{
    crate::outbound::scheduler::adapters::scoped_threads::factory::new(
        worker_policy,
        budget,
        open,
        move |b, local, idx| {
            let fi = BatchFileIndex(idx.0);
            let res = prepare_single_entry(&b.source, &loader, b.cache_session, idx).and_then(
                |prep| {
                    if let (CacheSessionHandle::Active(token), StreamCommitKey::Enabled(cache_key)) =
                        (b.cache_session, &prep.cache_key)
                        && matches!(cache.probe(token, cache_key)?, CacheProbe::Hit { .. })
                    {
                        return replay_cached_entry(&cache, &*sink, token, b, fi, &prep, cache_key);
                    }
                    let base = ProfileSnapshot::from_state(&local.profile);
                    let ctx = FileContext {
                        path: NameText::from(prep.path.0.as_str()),
                        executable: prep.meta.executable,
                        module: NameText::from(prep.meta.module.0.as_ref()),
                        readable: prep.meta.readable,
                    };
                    let raw = match &prep.bytes {
                        PreparedBytes::Borrowed(slice) => *slice,
                        PreparedBytes::Owned(buf) => ByteSlice::from(buf.0.as_slice()),
                    };
                    let extract = DirectExtractPlan::None;
                    if matches!(b.source, SingleWorkSource::Stream(_)) {
                        let stream_session = match b.cache_session {
                            CacheSessionHandle::Disabled => StreamCacheSession::Disabled,
                            CacheSessionHandle::Active(token) => StreamCacheSession::Active(token),
                        };
                        local.hit_sink.begin_file(
                            StreamFileIndex(fi.0),
                            CacheByteCount(prep.byte_count.0),
                            stream_session,
                        );
                        let stream_res = {
                            let mut session = DM::StreamSession::from(DirectMatchStreamBind {
                                service: &mut local.matcher,
                                sink: &mut local.hit_sink,
                            });
                            match &mut local.profile {
                                WorkerProfileState::Quiet => {
                                    let req = StreamExecutionRequest {
                                        program: &b.program,
                                        extract,
                                        file: ctx,
                                        source: raw,
                                    };
                                    match b.screening {
                                        ScreeningStrategy::Screened => {
                                            session.execute_and_extract_streaming(req)
                                        }
                                        ScreeningStrategy::Diagnosed => {
                                            session.execute_and_extract_diagnosed_streaming(req)
                                        }
                                    }
                                }
                                WorkerProfileState::Detailed(p) => {
                                    let req = ProfiledStreamExecutionRequest {
                                        program: &b.program,
                                        extract,
                                        file: ctx,
                                        source: raw,
                                        profile: p.as_mut(),
                                    };
                                    match b.screening {
                                        ScreeningStrategy::Screened => {
                                            session.execute_and_extract_profiled_streaming(req)
                                        }
                                        ScreeningStrategy::Diagnosed => session
                                            .execute_and_extract_diagnosed_profiled_streaming(req),
                                    }
                                }
                            }
                        };
                        let mut out = match stream_res {
                            Ok(outcome) => outcome,
                            Err(walk_err) => {
                                return match local.hit_sink.abort_file() {
                                    Ok(()) => Err(BatchError::Walk(walk_err)),
                                    Err(StreamSinkError::Cache(err)) => Err(BatchError::Cache(err)),
                                    Err(StreamSinkError::SinkFailed) => Err(BatchError::SinkFailed),
                                };
                            }
                        };
                        if out.hits.len() > STREAM_CHUNK_HITS {
                            for chunk in out.hits.chunks(STREAM_CHUNK_HITS) {
                                if DirectHitSinkServicePort::on_hits(&mut local.hit_sink, chunk)
                                    .is_err()
                                {
                                    break;
                                }
                            }
                            out.hits.clear();
                        }
                        local
                            .hit_sink
                            .finish_file(StreamCommitInput {
                                key: prep.cache_key,
                                acceptance: out.acceptance,
                                tail_hits: &out.hits,
                                diagnostics: &out.diagnostics,
                            })
                            .map_err(|err| match err {
                                StreamSinkError::Cache(cache_err) => BatchError::Cache(cache_err),
                                StreamSinkError::SinkFailed => BatchError::SinkFailed,
                            })?;
                        let delta = ProfileSnapshot::from_state(&local.profile).delta_since(base);
                        sink.on_file(FileDelivery {
                            file_index: FileIndex(fi.0),
                            path: BatchPath(prep.path.0.clone()),
                            acceptance: out.acceptance,
                            hits: out.hits,
                            diagnostics: out.diagnostics,
                            cache_disposition: CacheDisposition::Live,
                            source_bytes: prep.byte_count,
                            wall_ns: delta.wall_ns,
                            nodes_visited: delta.nodes,
                            anchor_dispatches: delta.dispatches,
                            structural_hits: delta.hits,
                        })
                        .map_err(|_| BatchError::SinkFailed)?;
                        Ok(SingleWorkerRecord {
                            index: fi,
                            path: prep.path.clone(),
                            acceptance: out.acceptance,
                            origin: WorkerCacheOrigin::Live,
                            payload: RetainedSinglePayload::Streamed,
                        })
                    } else {
                        let out = match (b.screening, &mut local.profile) {
                            (ScreeningStrategy::Screened, WorkerProfileState::Quiet) => {
                                local.matcher.execute_and_extract(&b.program, extract, ctx, raw)
                            }
                            (ScreeningStrategy::Diagnosed, WorkerProfileState::Quiet) => local
                                .matcher
                                .execute_and_extract_diagnosed(&b.program, extract, ctx, raw),
                            (ScreeningStrategy::Screened, WorkerProfileState::Detailed(p)) => local
                                .matcher
                                .execute_and_extract_profiled(&b.program, extract, ctx, raw, p),
                            (ScreeningStrategy::Diagnosed, WorkerProfileState::Detailed(p)) => local
                                .matcher
                                .execute_and_extract_diagnosed_profiled(
                                    &b.program, extract, ctx, raw, p,
                                ),
                        }?;
                        if let (CacheSessionHandle::Active(token), StreamCommitKey::Enabled(key)) =
                            (b.cache_session, prep.cache_key)
                        {
                            let (hits, diagnostics) = (
                                Arc::from(out.hits.as_slice()),
                                Arc::from(out.diagnostics.as_slice()),
                            );
                            let cached = match out.acceptance {
                                SyntaxAcceptance::Accepted => {
                                    CachedOutcome::Accepted { hits, diagnostics }
                                }
                                SyntaxAcceptance::Rejected | SyntaxAcceptance::Undetermined => {
                                    CachedOutcome::Rejected { hits, diagnostics }
                                }
                            };
                            cache.record_outcome(token, key, &cached)?;
                        }
                        Ok(SingleWorkerRecord {
                            index: fi,
                            path: prep.path.clone(),
                            acceptance: out.acceptance,
                            origin: WorkerCacheOrigin::Live,
                            payload: RetainedSinglePayload::Collected {
                                hits: out.hits,
                                diagnostics: out.diagnostics,
                            },
                        })
                    }
                },
            );
            match res {
                Ok(record) => {
                    local.records.push(record);
                    StepVerdict::Continue
                }
                Err(error) => {
                    if !matches!(&local.error, WorkerErrorSlot::Failed { index: prev, .. } if fi.0 >= prev.0)
                    {
                        local.error = WorkerErrorSlot::Failed { index: fi, error };
                    }
                    StepVerdict::Failed
                }
            }
        },
        |l| SingleWorkerSummary {
            single_records: l.records,
            single_profile: l.profile,
            single_error: l.error,
            single_panicked: Flag::Lowered,
        },
        || SingleWorkerSummary {
            single_records: Vec::new(),
            single_profile: WorkerProfileState::Quiet,
            single_error: WorkerErrorSlot::Clear,
            single_panicked: Flag::Raised,
        },
        instruments,
    )
}

fn build_multi_scheduler<'a, DM, O, I>(
    worker_policy: WorkerPolicy,
    budget: BudgetLimitBytes,
    open: O,
    instruments: I,
) -> impl SchedulerOutboundPort<MultiWorkBatch, Output = MultiWorkerSummary> + 'a
where
    DM: DirectMatchServicePort + 'a,
    O: Fn(&MultiWorkBatch) -> OpenWorkerState<WorkerLane<DM, (), MultiWorkerRecord>>
        + Send
        + Sync
        + 'a,
    I: Instruments + Send + Sync + 'a,
{
    crate::outbound::scheduler::adapters::scoped_threads::factory::new(
        worker_policy,
        budget,
        open,
        move |b, local, idx| {
            let fi = BatchFileIndex(idx.0);
            let res =
                b.multi_entries
                    .get(idx.0)
                    .ok_or(BatchError::LoaderFailed)
                    .and_then(|entry| {
                        let mut rows: Vec<ExtractedRow> = Vec::new();
                        let extract = if b.has_extract == Flag::Raised {
                            DirectExtractPlan::Extract {
                                program: &b.extract,
                                rows: &mut rows,
                            }
                        } else {
                            DirectExtractPlan::None
                        };
                        let ctx = FileContext::from(entry.entry_path.0.as_str());
                        let raw = ByteSlice::from(entry.entry_bytes.0.as_slice());
                        let mut out = match &mut local.profile {
                            WorkerProfileState::Quiet => local
                                .matcher
                                .execute_and_extract_diagnosed(&b.match_program, extract, ctx, raw),
                            WorkerProfileState::Detailed(p) => {
                                local.matcher.execute_and_extract_diagnosed_profiled(
                                    &b.match_program,
                                    extract,
                                    ctx,
                                    raw,
                                    p,
                                )
                            }
                        }
                        .map_err(BatchError::Walk)?;
                        if b.has_match_program == Flag::Lowered {
                            out.hits.clear();
                        }
                        if out.acceptance == SyntaxAcceptance::Rejected {
                            rows.clear();
                        }
                        Ok(MultiWorkerRecord {
                            index: fi,
                            path: entry.entry_path.clone(),
                            acceptance: out.acceptance,
                            hits: out.hits,
                            diagnostics: out.diagnostics,
                            extracted_rows: rows,
                        })
                    });
            match res {
                Ok(record) => {
                    local.records.push(record);
                    StepVerdict::Continue
                }
                Err(error) => {
                    if !matches!(&local.error, WorkerErrorSlot::Failed { index: prev, .. } if fi.0 >= prev.0)
                    {
                        local.error = WorkerErrorSlot::Failed { index: fi, error };
                    }
                    StepVerdict::Failed
                }
            }
        },
        |l| MultiWorkerSummary {
            multi_records: l.records,
            multi_profile: l.profile,
            multi_error: l.error,
            multi_panicked: Flag::Lowered,
        },
        || MultiWorkerSummary {
            multi_records: Vec::new(),
            multi_profile: WorkerProfileState::Quiet,
            multi_error: WorkerErrorSlot::Clear,
            multi_panicked: Flag::Raised,
        },
        instruments,
    )
}

/// Construct the canonical query workflow bound to `settings`, `provider`, `loader`, `sink`, and `instruments`.
#[must_use = "use the query workflow to compile and evaluate single-file, streaming, and multi-file batches"]
pub fn new<'a, P, L, S, I>(
    settings: QuerySettings,
    provider: &'a P,
    loader: L,
    sink: S,
    instruments: I,
) -> impl QueryUseCase<Loader = L, Sink = S> + 'a
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    L: FileLoaderServicePort + 'a,
    S: QuerySinkServicePort + 'a,
    I: Instruments + Send + Sync + 'a,
{
    let compile_svc = build_compile_service(&settings, provider, instruments.clone());
    let cache = crate::outbound::cache::adapters::disk::factory::new(
        match settings.cache {
            BatchCache::Off => CacheStorage::Disabled,
            BatchCache::Directory(dir) => CacheStorage::Directory(dir),
        },
        CacheLimits {
            file_bytes: CacheFileByteCap(DEFAULT_MAX_FILE_BYTES),
            entries: CacheEntryCap(DEFAULT_MAX_ENTRIES),
            hits_per_file: CacheFileHitCap(DEFAULT_MAX_HITS_PER_FILE),
            path_bytes: CachePathByteCap(DEFAULT_MAX_PATH_BYTES),
        },
        instruments.clone(),
    );
    let sink_shared = Arc::new(sink);
    let worker_policy = match settings.workers {
        ExecutionWorkers::Single => WorkerPolicy::Single,
        ExecutionWorkers::Parallel(count) => WorkerPolicy::Parallel(WorkerCount(count)),
    };
    let budget = BudgetLimitBytes(MAX_INFLIGHT_BYTES);
    let (i_single, i_sink, i_multi) = (
        instruments.clone(),
        instruments.clone(),
        instruments.clone(),
    );
    let (worker_cache, worker_sink) = (cache.clone(), Arc::clone(&sink_shared));
    let single_sched = build_single_scheduler(
        worker_policy,
        budget,
        move |b: &SingleWorkBatch| {
            let chunk_sink = Arc::clone(&worker_sink);
            OpenWorkerState::Ready(WorkerLane {
                matcher: build_direct_match(provider, i_single.clone()),
                hit_sink: crate::application::stream_sink::factory::new(
                    worker_cache.clone(),
                    move |file_index: StreamFileIndex, chunk: &[DirectHit]| {
                        chunk_sink
                            .on_file_chunk(FileIndex(file_index.0), FileHitChunk(chunk))
                            .map_err(|_| StreamSinkError::SinkFailed)
                    },
                    i_sink.clone(),
                ),
                profile: match b.capture {
                    ProfileCapture::Quiet => WorkerProfileState::Quiet,
                    ProfileCapture::Detailed => {
                        WorkerProfileState::Detailed(Box::new(ExecutionProfile::from(&b.program)))
                    }
                },
                records: Vec::new(),
                error: WorkerErrorSlot::Clear,
            })
        },
        cache.clone(),
        loader,
        sink_shared,
        instruments.clone(),
    );
    let multi_sched = build_multi_scheduler(
        worker_policy,
        budget,
        move |b: &MultiWorkBatch| {
            OpenWorkerState::Ready(WorkerLane {
                matcher: build_direct_match(provider, i_multi.clone()),
                hit_sink: (),
                profile: match b.multi_capture {
                    ProfileCapture::Quiet => WorkerProfileState::Quiet,
                    ProfileCapture::Detailed => WorkerProfileState::Detailed(Box::new(
                        ExecutionProfile::from(&b.match_program),
                    )),
                },
                records: Vec::new(),
                error: WorkerErrorSlot::Clear,
            })
        },
        instruments.clone(),
    );
    let batch_svc = crate::application::batch::factory::new(
        cache,
        single_sched,
        multi_sched,
        build_compare_service(instruments.clone()),
        instruments.clone(),
    );
    crate::inbound::use_cases::query::factory::new(
        compile_svc,
        batch_svc,
        settings.screening,
        instruments,
    )
}
