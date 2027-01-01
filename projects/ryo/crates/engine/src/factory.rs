//! Composition root wiring injected language sets, compilers, warm cache, and scheduler.

use crate::application::batch::errors::BatchError;
use crate::application::batch::types::{
    BatchCorpusBytes, BatchFileBytes, BatchFileIndex, BatchFilePath, BatchInMemoryEntry,
    BatchLanguageIndex, BatchLineCount, CacheSessionHandle, DiskWorkItem, MultiWorkBatch,
    MultiWorkerRecord, MultiWorkerSummary, ProfileCapture, RetainedSinglePayload,
    ScreeningStrategy, SingleWorkBatch, SingleWorkSource, SingleWorkerRecord, SingleWorkerSummary,
    TaggedExtractedRow, WorkerCacheOrigin, WorkerErrorSlot, WorkerProfileState,
};
use crate::application::compile::interface::CompileServicePort;
use crate::application::compile::types::{
    BuiltinColumnName, BuiltinFilesSchemaNames, BuiltinRelationName, CompileLanguageName,
    CompileProviderId, ProviderCompileMeta,
};
use crate::application::stream_sink::errors::StreamSinkError;
use crate::application::stream_sink::interface::StreamSinkServicePort;
use crate::application::stream_sink::types::{
    StreamCacheSession, StreamCommitInput, StreamCommitKey, StreamFileIndex,
};
use crate::inbound::use_cases::query::constants::{
    BUILTIN_FILES_RELATION, FILES_COL_BYTES, FILES_COL_LINES, FILES_COL_PATH, STREAM_CHUNK_HITS,
};
use crate::inbound::use_cases::query::interface::{
    LanguageSetServicePort, LanguageWorkersServicePort, QueryUseCase, StreamTransportServicePort,
};
use crate::inbound::use_cases::query::types::{
    AnchorDispatchCount, BatchCache, BatchPath, ByteLength, CacheDisposition, DurationNanos,
    ExecutionWorkers, FileContextMeta, FileDelivery, FileHitChunk, FileIndex, FileModulePath,
    LanguageEvalInput, LanguageEvalPlan, LanguageIndex, RuntimeSettings, StreamTransportAction,
    StreamTransportReply, StructuralHitCount, VisitedNodeCount,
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
use crate::outbound::scheduler::types::{
    BudgetLimitBytes, ItemIndex, OpenWorkerState, StepVerdict, WorkerCount, WorkerPolicy,
};
use instrumentation::Instruments;
use ryo_language::author::types::ByteSlice;
use ryo_language::{Flag, NameText, SyntaxAcceptance};
use ryo_operators::compare::concepts::{compare_compiler, compare_executor};
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::direct_match::concepts::compiler as dm_compiler;
use ryo_operators::direct_match::interface::{
    DirectHitSinkServicePort, DirectMatchServicePort, DirectMatchStreamServicePort,
};
use ryo_operators::direct_match::schema::{
    DirectHit, ExecutionProfile, FileContext, FileExecutionOutcome, RuleOrdinal,
};
use ryo_operators::direct_match::types::{
    DirectExtractPlan, ProfiledStreamExecutionRequest, StreamBind, StreamExecutionRequest,
};
use ryo_plan::compare_plan::concepts::compare_lowerer;
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::concepts::pattern_lowerer;
use ryo_plan::query_builder;
use sha2::{Digest as _, Sha256};
use std::marker::PhantomData;
use std::sync::Arc;

macro_rules! dispatch_chunks {
    ($tx:expr, $fi:expr, $slice:expr, $err:expr) => {
        $slice.chunks(STREAM_CHUNK_HITS).try_for_each(|s| {
            $tx.dispatch(StreamTransportAction::DeliverChunk {
                file_index: FileIndex($fi),
                hits: FileHitChunk(s),
            })
            .map(|_| ())
            .map_err(|_| $err)
        })
    };
}

macro_rules! push_lane {
    ($local:expr, $fi:expr, $res:expr) => {
        match $res {
            Ok(rec) => {
                $local.records.push(rec);
                StepVerdict::Continue
            }
            Err(error) => {
                if !matches!(&$local.error, WorkerErrorSlot::Failed { index: prev, .. } if $fi.0 >= prev.0) {
                    $local.error = WorkerErrorSlot::Failed { index: $fi, error };
                }
                StepVerdict::Failed
            }
        }
    };
}

type Counters = (
    DurationNanos,
    VisitedNodeCount,
    AnchorDispatchCount,
    StructuralHitCount,
);
struct WorkerLane<W, H, R> {
    matcher: W,
    hit_sink: H,
    profile: WorkerProfileState,
    records: Vec<R>,
    error: WorkerErrorSlot,
}
enum PreparedBytes<'a> {
    Borrowed(ByteSlice<'a>),
    Owned(BatchFileBytes),
}
struct PreparedEntry<'a> {
    path: &'a BatchFilePath,
    bytes: PreparedBytes<'a>,
    byte_count: ByteLength,
    meta: FileContextMeta,
    cache_key: StreamCommitKey,
}

const ZERO: Counters = (
    DurationNanos(0_u64),
    VisitedNodeCount(0_usize),
    AnchorDispatchCount(0_usize),
    StructuralHitCount(0_usize),
);

fn counters_since(s: &WorkerProfileState, b: Counters) -> Counters {
    match s {
        WorkerProfileState::Quiet => ZERO,
        WorkerProfileState::Detailed(e) => (
            DurationNanos(e.walk.total_walk_ns.saturating_sub(b.0.0)),
            VisitedNodeCount(e.nodes_visited.0.saturating_sub(b.1.0)),
            AnchorDispatchCount(e.anchor_dispatches.0.saturating_sub(b.2.0)),
            StructuralHitCount(e.structural_hits.0.saturating_sub(b.3.0)),
        ),
    }
}

macro_rules! run_stream {
    ($local:expr, $b:expr, $ctx:expr, $raw:expr) => {{
        let mut s = open_stream(StreamBind {
            service: &mut $local.matcher,
            sink: &mut $local.hit_sink,
        });
        let (program, extract, file, source) = (&$b.program, DirectExtractPlan::None, $ctx, $raw);
        match &mut $local.profile {
            WorkerProfileState::Quiet => {
                let r = StreamExecutionRequest {
                    program,
                    extract,
                    file,
                    source,
                };
                match $b.screening {
                    ScreeningStrategy::Screened => s.execute_and_extract_streaming(r),
                    ScreeningStrategy::Diagnosed => s.execute_and_extract_diagnosed_streaming(r),
                }
            }
            WorkerProfileState::Detailed(p) => {
                let r = ProfiledStreamExecutionRequest {
                    program,
                    extract,
                    file,
                    source,
                    profile: p.as_mut(),
                };
                match $b.screening {
                    ScreeningStrategy::Screened => s.execute_and_extract_profiled_streaming(r),
                    ScreeningStrategy::Diagnosed => {
                        s.execute_and_extract_diagnosed_profiled_streaming(r)
                    }
                }
            }
        }
    }};
}

fn open_stream<'s, DM: DirectMatchServicePort, H: DirectHitSinkServicePort>(
    bind: StreamBind<'s, DM, H>,
) -> DM::StreamSession<'s, H> {
    DM::StreamSession::from(bind)
}

fn file_ctx<'p>(p: &'p PreparedEntry<'_>) -> FileContext<'p> {
    FileContext {
        path: NameText::from(p.path.0.as_str()),
        executable: p.meta.executable,
        module: NameText::from(p.meta.module.0.as_ref()),
        readable: p.meta.readable,
    }
}

fn count_lines(slice: ByteSlice<'_>) -> Result<BatchLineCount, BatchError> {
    let b: &[u8] = slice.into();
    let total = b.iter().filter(|&&c| c == b'\n').count()
        + usize::from(matches!(b.last(), Some(&c) if c != b'\n'));
    u64::try_from(total)
        .map(BatchLineCount)
        .map_err(|_| BatchError::EncodingOverflow)
}

fn deliver_stream<T: StreamTransportServicePort>(
    transport: &T,
    fi: BatchFileIndex,
    prep: &PreparedEntry<'_>,
    mut out: FileExecutionOutcome,
    cache_disposition: CacheDisposition,
    (wall_ns, nodes_visited, anchor_dispatches, structural_hits): Counters,
) -> Result<(), BatchError> {
    if out.hits.len() > STREAM_CHUNK_HITS {
        dispatch_chunks!(transport, fi.0, out.hits, BatchError::SinkFailed)?;
        out.hits.clear();
    }
    transport
        .dispatch(StreamTransportAction::DeliverFile(FileDelivery {
            file_index: FileIndex(fi.0),
            path: BatchPath(prep.path.0.clone()),
            acceptance: out.acceptance,
            hits: out.hits,
            diagnostics: out.diagnostics,
            cache_disposition,
            source_bytes: prep.byte_count,
            wall_ns,
            nodes_visited,
            anchor_dispatches,
            structural_hits,
        }))
        .map(|_| ())
        .map_err(|_| BatchError::SinkFailed)
}

fn prepare_entry<'a, C: CacheOutboundPort, T: StreamTransportServicePort>(
    source: &'a SingleWorkSource,
    cache: &C,
    transport: &T,
    cache_session: CacheSessionHandle,
    idx: ItemIndex,
) -> Result<PreparedEntry<'a>, BatchError> {
    let from_mem = |e: &'a BatchInMemoryEntry| {
        (
            &e.entry_path,
            PreparedBytes::Borrowed(ByteSlice::from(e.entry_bytes.0.as_slice())),
            FileContextMeta {
                executable: e.entry_meta.meta_executable,
                readable: e.entry_meta.meta_readable,
                module: FileModulePath(e.entry_meta.meta_module.0.clone()),
            },
        )
    };
    let (path, bytes, meta) = match source {
        SingleWorkSource::InMemory(entries) => {
            from_mem(entries.get(idx.0).ok_or(BatchError::LoaderFailed)?)
        }
        SingleWorkSource::Disk { root, entries } => {
            match entries.get(idx.0).ok_or(BatchError::LoaderFailed)? {
                DiskWorkItem::OnDisk { path, module } => {
                    let l = cache
                        .read_disk_source(root, &CacheEntryPath(Arc::from(path.0.as_str())))
                        .map_err(|_| BatchError::LoaderFailed)?;
                    (
                        path,
                        PreparedBytes::Owned(BatchFileBytes(l.bytes.0)),
                        FileContextMeta {
                            executable: l.executable,
                            readable: l.readable,
                            module: FileModulePath(module.0.clone()),
                        },
                    )
                }
                DiskWorkItem::Override(e) => from_mem(e),
            }
        }
        SingleWorkSource::Stream(entries) => {
            let e = entries.get(idx.0).ok_or(BatchError::LoaderFailed)?;
            let l = match transport
                .dispatch(StreamTransportAction::LoadFile {
                    index: FileIndex(idx.0),
                    path: &BatchPath(e.0.clone()),
                })
                .map_err(|_| BatchError::LoaderFailed)?
            {
                StreamTransportReply::Loaded(loaded) => loaded,
                StreamTransportReply::Delivered => return Err(BatchError::LoaderFailed),
            };
            (e, PreparedBytes::Owned(BatchFileBytes(l.source.0)), l.meta)
        }
    };
    let raw: &[u8] = match &bytes {
        PreparedBytes::Borrowed(s) => (*s).into(),
        PreparedBytes::Owned(b) => b.0.as_slice(),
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
    Ok(PreparedEntry {
        path,
        bytes,
        byte_count: ByteLength(byte_len),
        meta,
        cache_key,
    })
}

fn build_compare_svc<I: Instruments + Send + Sync>(i: &I) -> impl CompareServicePort + use<I> {
    ryo_operators::compare::factory::new(
        dm_compiler::factory::new(i.clone()),
        compare_compiler::factory::new(compare_lowerer::factory::new(i.clone()), i.clone()),
        compare_executor::factory::new(i.clone()),
        i.clone(),
    )
}

fn build_compile_service<L: LanguageSetServicePort, I: Instruments + Send + Sync>(
    languages: &L,
    instruments: I,
) -> impl CompileServicePort + use<L, I> {
    let metas = languages
        .collect_specs()
        .0
        .into_iter()
        .map(|s| ProviderCompileMeta {
            language_name: CompileLanguageName(Box::from(s.name.as_ref())),
            provider_identity: CompileProviderId(s.provider_identity.0),
            vocab: s.vocab,
            capabilities: s.capabilities,
        })
        .collect();
    let i = &instruments;
    let compare_svc = build_compare_svc(i);
    let qb = query_builder::factory::new(
        query_builder::concepts::builder::factory::new(
            pattern_lower::factory::new(pattern_lowerer::factory::new(i.clone()), i.clone()),
            compare_lowerer::factory::new(i.clone()),
            i.clone(),
        ),
        i.clone(),
    );
    crate::application::compile::factory::new(
        metas,
        BuiltinFilesSchemaNames {
            relation_name: BuiltinRelationName(Box::from(BUILTIN_FILES_RELATION)),
            path_col: BuiltinColumnName(Box::from(FILES_COL_PATH)),
            lines_col: BuiltinColumnName(Box::from(FILES_COL_LINES)),
            bytes_col: BuiltinColumnName(Box::from(FILES_COL_BYTES)),
        },
        qb,
        dm_compiler::factory::new(i.clone()),
        compare_svc,
        instruments,
    )
}

fn replay_cached_entry<C: CacheOutboundPort, T: StreamTransportServicePort>(
    cache: &C,
    transport: &T,
    token: BatchToken,
    batch: &SingleWorkBatch,
    fi: BatchFileIndex,
    prep: &PreparedEntry<'_>,
    cache_key: &CacheKey,
) -> Result<SingleWorkerRecord, BatchError> {
    let replay = cache.open_replay(token, cache_key)?;
    let is_stream = matches!(batch.source, SingleWorkSource::Stream(_));
    let mut collected_hits = Vec::new();
    let (acceptance, tail_hits, diagnostics) = loop {
        match cache.next_replay_step(token, replay)? {
            CacheReplayStep::Chunk(c) if is_stream => {
                dispatch_chunks!(transport, fi.0, c, BatchError::SinkFailed)?;
            }
            CacheReplayStep::Chunk(c) => collected_hits.extend(c),
            CacheReplayStep::Complete {
                acceptance,
                tail_hits,
                diagnostics,
            } => break (acceptance, tail_hits, diagnostics),
        }
    };
    let payload = if is_stream {
        deliver_stream(
            transport,
            fi,
            prep,
            FileExecutionOutcome {
                acceptance,
                hits: tail_hits,
                diagnostics,
            },
            CacheDisposition::Replayed,
            ZERO,
        )?;
        RetainedSinglePayload::Streamed
    } else {
        collected_hits.extend(tail_hits);
        RetainedSinglePayload::Collected {
            hits: collected_hits,
            diagnostics,
        }
    };
    Ok(SingleWorkerRecord {
        index: fi,
        path: prep.path.clone(),
        acceptance,
        origin: WorkerCacheOrigin::Replayed,
        readable: prep.meta.readable,
        payload,
    })
}

/// Construct the canonical unified query workflow bound to `settings`, `languages`, `transport`, and `instruments`.
///
/// Pass `BatchTransportService` for memory/disk batch execution (`compile` + `query`),
/// or `StreamTransportService { loader, sink }` to enable `query_stream`.
#[must_use = "use the query workflow to compile and evaluate single-file, streaming, and cross-file queries"]
pub fn new<'a, LS, T, I>(
    settings: RuntimeSettings,
    languages: LS,
    transport: T,
    instruments: I,
) -> impl QueryUseCase<Languages = LS, Transport = T> + 'a
where
    LS: LanguageSetServicePort + 'a,
    T: StreamTransportServicePort + 'a,
    I: Instruments + Send + Sync + 'a,
{
    let compile_svc = build_compile_service(&languages, instruments.clone());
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
    let (langs, transport) = (Arc::new(languages), Arc::new(transport));
    let worker_policy = match settings.workers {
        ExecutionWorkers::Single => WorkerPolicy::Single,
        ExecutionWorkers::Parallel(c) => WorkerPolicy::Parallel(WorkerCount(c)),
    };
    let (single_langs, open_cache, open_tx) =
        (Arc::clone(&langs), cache.clone(), Arc::clone(&transport));
    let (i_sink, step_cache, step_tx) =
        (instruments.clone(), cache.clone(), Arc::clone(&transport));
    let single_sched = crate::outbound::scheduler::adapters::scoped_threads::factory::new(
        worker_policy,
        BudgetLimitBytes(MAX_INFLIGHT_BYTES),
        move |b: &SingleWorkBatch| {
            let Ok(matcher) = single_langs.open_primary() else {
                return OpenWorkerState::Panicked;
            };
            let chunk_tx = Arc::clone(&open_tx);
            let hit_sink = crate::application::stream_sink::factory::new(
                open_cache.clone(),
                move |fi: StreamFileIndex, chunk: &[DirectHit]| {
                    dispatch_chunks!(chunk_tx, fi.0, chunk, StreamSinkError::SinkFailed)
                },
                i_sink.clone(),
            );
            let profile = match b.capture {
                ProfileCapture::Quiet => WorkerProfileState::Quiet,
                ProfileCapture::Detailed => {
                    WorkerProfileState::Detailed(Box::new(ExecutionProfile::from(&b.program)))
                }
            };
            OpenWorkerState::Ready(WorkerLane {
                matcher,
                hit_sink,
                profile,
                records: Vec::new(),
                error: WorkerErrorSlot::Clear,
            })
        },
        move |b, local, idx| {
            let fi = BatchFileIndex(idx.0);
            let res = prepare_entry(
                &b.source,
                &step_cache,
                step_tx.as_ref(),
                b.cache_session,
                idx,
            )
            .and_then(|prep| {
                if let (CacheSessionHandle::Active(t), StreamCommitKey::Enabled(k)) =
                    (b.cache_session, &prep.cache_key)
                    && matches!(step_cache.probe(t, k)?, CacheProbe::Hit { .. })
                {
                    return replay_cached_entry(&step_cache, step_tx.as_ref(), t, b, fi, &prep, k);
                }
                let raw = match &prep.bytes {
                    PreparedBytes::Borrowed(s) => *s,
                    PreparedBytes::Owned(b) => ByteSlice::from(b.0.as_slice()),
                };
                let (base, ctx) = (counters_since(&local.profile, ZERO), file_ctx(&prep));
                let (acceptance, payload) = if matches!(b.source, SingleWorkSource::Stream(_)) {
                    let ss = match b.cache_session {
                        CacheSessionHandle::Disabled => StreamCacheSession::Disabled,
                        CacheSessionHandle::Active(t) => StreamCacheSession::Active(t),
                    };
                    local.hit_sink.begin_file(
                        StreamFileIndex(fi.0),
                        CacheByteCount(prep.byte_count.0),
                        ss,
                    );
                    let map_sink = |e| match e {
                        StreamSinkError::Cache(c) => BatchError::Cache(c),
                        StreamSinkError::SinkFailed => BatchError::SinkFailed,
                    };
                    let mut out = run_stream!(local, b, ctx, raw).or_else(|w| {
                        Err(local
                            .hit_sink
                            .abort_file()
                            .map_or_else(map_sink, |()| BatchError::Walk(w)))
                    })?;
                    if out.hits.len() > STREAM_CHUNK_HITS {
                        out.hits
                            .chunks(STREAM_CHUNK_HITS)
                            .try_for_each(|c| {
                                DirectHitSinkServicePort::on_hits(&mut local.hit_sink, c)
                            })
                            .map_err(BatchError::Walk)?;
                        out.hits.clear();
                    }
                    local
                        .hit_sink
                        .finish_file(StreamCommitInput {
                            key: prep.cache_key.clone(),
                            acceptance: out.acceptance,
                            tail_hits: &out.hits,
                            diagnostics: &out.diagnostics,
                        })
                        .map_err(map_sink)?;
                    let acceptance = out.acceptance;
                    deliver_stream(
                        step_tx.as_ref(),
                        fi,
                        &prep,
                        out,
                        CacheDisposition::Live,
                        counters_since(&local.profile, base),
                    )?;
                    (acceptance, RetainedSinglePayload::Streamed)
                } else {
                    let (m, p, ex) = (&mut local.matcher, &b.program, DirectExtractPlan::None);
                    let out = match (b.screening, &mut local.profile) {
                        (ScreeningStrategy::Screened, WorkerProfileState::Quiet) => {
                            m.execute_and_extract(p, ex, ctx, raw)
                        }
                        (ScreeningStrategy::Diagnosed, WorkerProfileState::Quiet) => {
                            m.execute_and_extract_diagnosed(p, ex, ctx, raw)
                        }
                        (ScreeningStrategy::Screened, WorkerProfileState::Detailed(pr)) => {
                            m.execute_and_extract_profiled(p, ex, ctx, raw, pr)
                        }
                        (ScreeningStrategy::Diagnosed, WorkerProfileState::Detailed(pr)) => {
                            m.execute_and_extract_diagnosed_profiled(p, ex, ctx, raw, pr)
                        }
                    }?;
                    if let (CacheSessionHandle::Active(t), StreamCommitKey::Enabled(k)) =
                        (b.cache_session, prep.cache_key)
                    {
                        let hits = Arc::from(out.hits.as_slice());
                        let diagnostics = Arc::from(out.diagnostics.as_slice());
                        let cached = if out.acceptance == SyntaxAcceptance::Accepted {
                            CachedOutcome::Accepted { hits, diagnostics }
                        } else {
                            CachedOutcome::Rejected { hits, diagnostics }
                        };
                        step_cache.record_outcome(t, k, &cached)?;
                    }
                    let payload = RetainedSinglePayload::Collected {
                        hits: out.hits,
                        diagnostics: out.diagnostics,
                    };
                    (out.acceptance, payload)
                };
                Ok(SingleWorkerRecord {
                    index: fi,
                    path: prep.path.clone(),
                    acceptance,
                    origin: WorkerCacheOrigin::Live,
                    readable: prep.meta.readable,
                    payload,
                })
            });
            push_lane!(local, fi, res)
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
        instruments.clone(),
    );
    let multi_cache = cache.clone();
    let multi_sched = crate::outbound::scheduler::adapters::scoped_threads::factory::new(
        worker_policy,
        BudgetLimitBytes(MAX_INFLIGHT_BYTES),
        move |b: &MultiWorkBatch| {
            let profile = match b.multi_capture {
                ProfileCapture::Quiet => WorkerProfileState::Quiet,
                ProfileCapture::Detailed => WorkerProfileState::Detailed(Box::new(
                    b.languages
                        .first()
                        .map_or_else(ExecutionProfile::empty, |f| {
                            ExecutionProfile::from(&f.match_program)
                        }),
                )),
            };
            OpenWorkerState::Ready(WorkerLane {
                matcher: langs.open_workers(),
                hit_sink: (),
                profile,
                records: Vec::new(),
                error: WorkerErrorSlot::Clear,
            })
        },
        move |b, local, idx| {
            let fi = BatchFileIndex(idx.0);
            let res = prepare_entry(
                &b.source,
                &multi_cache,
                transport.as_ref(),
                CacheSessionHandle::Disabled,
                idx,
            )
            .and_then(|prep| {
                let raw = match &prep.bytes {
                    PreparedBytes::Borrowed(s) => *s,
                    PreparedBytes::Owned(b) => ByteSlice::from(b.0.as_slice()),
                };
                let (line_count, byte_len, base, ctx) = (
                    count_lines(raw)?,
                    BatchCorpusBytes(<&[u8]>::from(raw).len()),
                    counters_since(&local.profile, ZERO),
                    file_ctx(&prep),
                );
                let mut hits = Vec::<DirectHit>::with_capacity(b.languages.len());
                let (mut diagnostics, mut rejected_diagnostics, mut extracted_rows, mut slot_rows) =
                    (Vec::new(), Vec::new(), Vec::new(), Vec::new());
                let (mut acceptance, multi_lang) =
                    (SyntaxAcceptance::Accepted, b.languages.len() > 1_usize);
                for (slot_idx, slot) in b.languages.iter().enumerate() {
                    if slot.has_match_program == Flag::Lowered
                        && slot.has_extract == Flag::Lowered
                        && (multi_lang || b.screening == ScreeningStrategy::Screened)
                    {
                        continue;
                    }
                    slot_rows.clear();
                    let extract = if slot.has_extract == Flag::Raised {
                        DirectExtractPlan::Extract {
                            program: &slot.extract,
                            rows: &mut slot_rows,
                        }
                    } else {
                        DirectExtractPlan::None
                    };
                    let plan = match (b.screening, &mut local.profile) {
                        (ScreeningStrategy::Screened, WorkerProfileState::Quiet) => {
                            LanguageEvalPlan::Screened
                        }
                        (ScreeningStrategy::Diagnosed, WorkerProfileState::Quiet) => {
                            LanguageEvalPlan::Diagnosed
                        }
                        (ScreeningStrategy::Screened, WorkerProfileState::Detailed(p)) => {
                            LanguageEvalPlan::ScreenedProfiled(p)
                        }
                        (ScreeningStrategy::Diagnosed, WorkerProfileState::Detailed(p)) => {
                            LanguageEvalPlan::DiagnosedProfiled(p)
                        }
                    };
                    let out = local
                        .matcher
                        .eval_language(LanguageEvalInput {
                            lang: LanguageIndex(slot.language_index.0),
                            program: &slot.match_program,
                            extract,
                            file: ctx,
                            source: raw,
                            plan,
                        })
                        .map_err(BatchError::Walk)?
                        .0;
                    if slot.has_match_program == Flag::Raised {
                        hits.reserve(out.hits.len());
                        out.hits.into_iter().try_for_each(|mut h| {
                            let ord = slot
                                .match_rule_ordinals
                                .get(h.rule.0)
                                .ok_or(BatchError::EncodingOverflow)?;
                            h.rule = RuleOrdinal(ord.0);
                            hits.push(h);
                            Ok::<(), BatchError>(())
                        })?;
                    }
                    if out.acceptance == SyntaxAcceptance::Rejected {
                        acceptance = SyntaxAcceptance::Rejected;
                        rejected_diagnostics.extend(out.diagnostics.iter().copied());
                    } else {
                        extracted_rows.extend(slot_rows.drain(..).map(|row| TaggedExtractedRow {
                            slot_index: BatchLanguageIndex(slot_idx),
                            row,
                        }));
                    }
                    diagnostics.extend(out.diagnostics);
                }
                if acceptance == SyntaxAcceptance::Rejected {
                    extracted_rows.clear();
                }
                hits.sort_unstable();
                hits.dedup();
                diagnostics.sort_unstable();
                diagnostics.dedup();
                rejected_diagnostics.sort_unstable();
                rejected_diagnostics.dedup();
                let payload = if matches!(b.source, SingleWorkSource::Stream(_)) {
                    deliver_stream(
                        transport.as_ref(),
                        fi,
                        &prep,
                        FileExecutionOutcome {
                            acceptance,
                            hits,
                            diagnostics,
                        },
                        CacheDisposition::Live,
                        counters_since(&local.profile, base),
                    )?;
                    RetainedSinglePayload::Streamed
                } else {
                    RetainedSinglePayload::Collected { hits, diagnostics }
                };
                Ok(MultiWorkerRecord {
                    index: fi,
                    path: prep.path.clone(),
                    line_count,
                    byte_len,
                    acceptance,
                    readable: prep.meta.readable,
                    rejected_diagnostics,
                    payload,
                    extracted_rows,
                })
            });
            push_lane!(local, fi, res)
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
        instruments.clone(),
    );
    crate::inbound::use_cases::query::factory::new(
        PhantomData::<LS>,
        compile_svc,
        crate::application::batch::factory::new(
            cache,
            single_sched,
            multi_sched,
            build_compare_svc(&instruments),
            instruments.clone(),
        ),
        settings.screening,
        instruments,
    )
}
