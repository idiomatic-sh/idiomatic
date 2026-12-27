//! Worker-local streaming execution and lazy `pread` cache replay on the shared scheduler.

use super::cache::{
    self, CacheKey, CacheLookup, CacheProbe, CacheTable, CachedOutcome, PendingRecorderTarget,
};
use super::constants::ENGINE_EXECUTE_AND_EXTRACT_POINT;
use super::errors::{CacheError, QueryError};
use super::interface::{FileLoaderPort, QuerySinkPort};
use super::scheduler::{InFlightByteBudget, ScheduledWorkload, WorkerClaim, WorkerFailure};
use super::sealed::SealedQuery;
use super::types::{
    BatchExecutionStats, CacheDisposition, FileDelivery, FileIndex, LoadedSourceFile,
    ProfileRecorder, StreamFileEntry,
};
use instrumentation::{Instruments, point_literal};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::{ByteSpan, Flag, NameText, SyntaxAcceptance};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{
    DirectHit, DirectProgram, ExecutionOptions, ExtractPlan, FileContext, FileExecutionOutcome,
    ScreenMode,
};
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Instant;

/// Local summary output accumulated by one worker thread before deterministic join.
pub(super) struct WorkerOutput<R: ProfileRecorder> {
    /// Indices of files evaluated live by this worker.
    pub(super) live_file_indices: Vec<FileIndex>,
    /// Indices of files replayed from warm cache by this worker.
    pub(super) replayed_file_indices: Vec<FileIndex>,
    /// Per-worker execution, cache-replay, and rejection counters.
    pub(super) stats: BatchExecutionStats,
    /// Worker-local execution profile state selected statically by `R`.
    pub(super) profile: R::State,
    /// Earliest fatal error encountered by this worker, if any.
    pub(super) failure: WorkerFailure,
}

impl<R: ProfileRecorder> WorkerOutput<R> {
    /// Construct an empty worker output recording an unindexed worker panic.
    fn panicked() -> Self {
        Self {
            live_file_indices: Vec::new(),
            replayed_file_indices: Vec::new(),
            stats: BatchExecutionStats::zero(),
            profile: R::panicked_state(),
            failure: WorkerFailure::Unindexed(QueryError::WorkerPanicked),
        }
    }
}

/// Whether warm cache lookup missed with a computed key or is disabled.
enum CacheKeyState {
    /// Cache disabled for this run.
    Disabled,
    /// Cache missed; retain key for immediate staging/spilling after execution.
    Miss(CacheKey),
}

/// Unpack a [`CachedOutcome`] into owned `(acceptance, hits, diagnostics)` for streaming delivery.
fn unpack_cached_outcome(
    outcome: CachedOutcome,
) -> (SyntaxAcceptance, Vec<DirectHit>, Vec<ByteSpan>) {
    match outcome {
        CachedOutcome::Accepted { hits, diagnostics } => (
            SyntaxAcceptance::Accepted,
            hits.to_vec(),
            diagnostics.to_vec(),
        ),
        CachedOutcome::Rejected { hits, diagnostics } => (
            SyntaxAcceptance::Rejected,
            hits.to_vec(),
            diagnostics.to_vec(),
        ),
    }
}

/// Shared read-only execution resources passed into each worker's file step.
struct SharedStepContext<'a, L, S> {
    /// On-demand file loader invoked inside `budget`.
    loader: &'a L,
    /// Streaming per-file delivery sink.
    sink: &'a S,
    /// Lazy `pread` warm cache index.
    cache_table: &'a CacheTable,
    /// Live cache-update recorder.
    recorder: &'a PendingRecorderTarget,
    /// Shared in-flight byte budget capping concurrent parser memory.
    budget: &'a InFlightByteBudget,
}

/// Evaluate one live file step against `direct_match` while capturing per-file profile deltas.
struct LiveEvalOutcome {
    /// Completed execution outcome (or synthesized rejection on `WalkError::Rejected`).
    outcome: FileExecutionOutcome,
    /// Elapsed wall time in nanoseconds when profiling is active.
    wall_ns: u64,
    /// Visited AST node delta when profiling is active.
    nodes_visited: usize,
    /// Anchor dispatch delta when profiling is active.
    anchor_dispatches: usize,
    /// Structural candidate hit delta when profiling is active.
    structural_hits: usize,
}

/// Mutable per-worker state threaded through each streaming file step.
struct WorkerAccum<'a, M: DirectMatchServicePort, I, R: ProfileRecorder> {
    /// Stateless direct-match executor bound to the sealed provider.
    direct_match: M,
    /// Per-worker reusable direct-match scratch buffers.
    scratch: M::Scratch,
    /// Shared compiled Stage-1 program.
    program: &'a DirectProgram,
    /// Pre-parse screening policy (`Screened` skips screened files; `Diagnosed` always parses).
    screen_mode: ScreenMode,
    /// Worker-local instrumentation recorder.
    instruments: I,
    /// Worker-local profile accumulator selected statically by `R`.
    profile: R::State,
    /// Indices of files evaluated live by this worker.
    live_file_indices: Vec<FileIndex>,
    /// Indices of files replayed from warm cache by this worker.
    replayed_file_indices: Vec<FileIndex>,
    /// Worker-local execution counters.
    stats: BatchExecutionStats,
}

impl<M, I, R> WorkerAccum<'_, M, I, R>
where
    M: DirectMatchServicePort,
    I: Instruments,
    R: ProfileRecorder,
{
    /// Deliver a lazy-decoded warm-cache outcome directly to `sink` without holding it in worker RAM.
    fn replay_cached<S>(
        &mut self,
        file_index: FileIndex,
        entry: &StreamFileEntry,
        source_bytes: u64,
        outcome: CachedOutcome,
        sink: &S,
    ) -> Result<(), QueryError>
    where
        S: QuerySinkPort,
    {
        self.stats.files_from_cache = self.stats.files_from_cache.saturating_add(1_usize);
        let (acceptance, hits, diagnostics) = unpack_cached_outcome(outcome);
        R::record_cache_replay(&mut self.profile, &hits);
        if acceptance == SyntaxAcceptance::Rejected {
            self.stats.files_rejected = self.stats.files_rejected.saturating_add(1_usize);
        }
        sink.on_file(FileDelivery {
            file_index,
            path: entry.path.clone(),
            acceptance,
            hits,
            diagnostics,
            cache_disposition: CacheDisposition::Replayed,
            source_bytes,
            wall_ns: 0_u64,
            nodes_visited: 0_usize,
            anchor_dispatches: 0_usize,
            structural_hits: 0_usize,
        })?;
        self.replayed_file_indices.push(file_index);
        Ok(())
    }

    /// Execute one live file on `self.direct_match` and return its normalized outcome + profile deltas.
    fn eval_live_file(
        &mut self,
        path: &str,
        loaded: &LoadedSourceFile,
    ) -> Result<LiveEvalOutcome, QueryError> {
        let file_ctx = FileContext {
            path: NameText::from(path),
            executable: loaded.meta.executable,
            module: NameText::from(loaded.meta.module.as_ref()),
            readable: loaded.meta.readable,
        };
        let measure_wall = R::measures_per_file_wall() == Flag::Raised;
        let t0 = Instant::now();
        let before = R::snapshot_before(&self.profile);
        let eval_step = catch_unwind(AssertUnwindSafe(|| {
            let prof_sink = R::sink(&mut self.profile);
            self.instruments
                .measure(point_literal(ENGINE_EXECUTE_AND_EXTRACT_POINT), || {
                    self.direct_match.execute_and_extract(
                        &mut self.scratch,
                        self.program,
                        ExtractPlan::None,
                        file_ctx,
                        ByteSlice::from(loaded.source.0.as_slice()),
                        ExecutionOptions {
                            mode: self.screen_mode,
                            profile: prof_sink,
                        },
                    )
                })
        }));
        let wall_ns = if measure_wall {
            let elapsed = t0.elapsed();
            elapsed
                .as_secs()
                .saturating_mul(1_000_000_000_u64)
                .saturating_add(u64::from(elapsed.subsec_nanos()))
        } else {
            0_u64
        };
        let delta = R::delta_after(&self.profile, before);
        let Ok(eval_result) = eval_step else {
            return Err(QueryError::WorkerPanicked);
        };
        self.stats.files_executed = self.stats.files_executed.saturating_add(1_usize);
        let outcome = match eval_result {
            Ok(outcome) => {
                if outcome.acceptance == SyntaxAcceptance::Undetermined {
                    return Err(QueryError::Walk(WalkError::Library));
                }
                outcome
            }
            Err(WalkError::Rejected) => FileExecutionOutcome {
                hits: Vec::new(),
                acceptance: SyntaxAcceptance::Rejected,
                diagnostics: Vec::new(),
            },
            Err(err) => return Err(QueryError::Walk(err)),
        };
        Ok(LiveEvalOutcome {
            outcome,
            wall_ns,
            nodes_visited: delta.nodes,
            anchor_dispatches: delta.dispatches,
            structural_hits: delta.structural_hits,
        })
    }

    /// Record a completed live outcome into the warm-cache recorder when caching is active.
    fn record_cache_update(
        key_state: CacheKeyState,
        recorder: &PendingRecorderTarget,
        outcome: &FileExecutionOutcome,
    ) -> Result<(), QueryError> {
        let (CacheKeyState::Miss(key), PendingRecorderTarget::Active(rec)) = (key_state, recorder)
        else {
            return Ok(());
        };
        let cached_hits: Arc<[DirectHit]> = Arc::from(outcome.hits.as_slice());
        let cached_diags: Arc<[ByteSpan]> = Arc::from(outcome.diagnostics.as_slice());
        let cached = match outcome.acceptance {
            SyntaxAcceptance::Accepted => CachedOutcome::Accepted {
                hits: cached_hits,
                diagnostics: cached_diags,
            },
            SyntaxAcceptance::Rejected => CachedOutcome::Rejected {
                hits: cached_hits,
                diagnostics: cached_diags,
            },
            SyntaxAcceptance::Undetermined => return Err(QueryError::Walk(WalkError::Library)),
        };
        rec.record(key, &cached).map_err(QueryError::Cache)
    }

    /// Evaluate one file index under `InFlightByteBudget`, releasing source bytes immediately after
    /// parsing, recording cache updates into `recorder`, and delivering findings straight to `sink`.
    fn run_one<L, S>(
        &mut self,
        file_index: FileIndex,
        entry: &StreamFileEntry,
        ctx: &SharedStepContext<'_, L, S>,
    ) -> Result<(), QueryError>
    where
        L: FileLoaderPort,
        S: QuerySinkPort,
    {
        let permit = ctx.budget.acquire(entry.estimated_bytes);
        let loaded = ctx.loader.load_file(file_index, &entry.path)?;
        let Ok(source_bytes) = u64::try_from(loaded.source.0.len()) else {
            return Err(QueryError::Cache(CacheError::EncodingOverflow));
        };

        let key_state = if ctx.cache_table.is_active() == Flag::Raised {
            let key = cache::file_key_with_meta(
                entry.path.0.as_str(),
                loaded.source.0.as_slice(),
                &loaded.meta,
            )?;
            if let CacheProbe::Hit {
                estimated_decode_bytes,
            } = ctx.cache_table.probe(&key)
            {
                drop(loaded);
                drop(permit);
                let decode_permit = ctx.budget.acquire(estimated_decode_bytes);
                let lookup = ctx.cache_table.get(&key)?;
                let delivery_res = match lookup {
                    CacheLookup::Hit(outcome) => {
                        self.replay_cached(file_index, entry, source_bytes, outcome, ctx.sink)
                    }
                    CacheLookup::Miss => Err(QueryError::Cache(CacheError::ReadIo)),
                };
                drop(decode_permit);
                return delivery_res;
            }
            CacheKeyState::Miss(key)
        } else {
            CacheKeyState::Disabled
        };

        let eval_res = self.eval_live_file(entry.path.0.as_str(), &loaded);
        drop(loaded);
        let live = match eval_res {
            Ok(live) => live,
            Err(err) => {
                drop(permit);
                return Err(err);
            }
        };
        if live.outcome.acceptance == SyntaxAcceptance::Rejected {
            self.stats.files_rejected = self.stats.files_rejected.saturating_add(1_usize);
            self.stats.files_rejected_live = self.stats.files_rejected_live.saturating_add(1_usize);
        }
        if let Err(err) = Self::record_cache_update(key_state, ctx.recorder, &live.outcome) {
            drop(permit);
            return Err(err);
        }
        let deliver_res = ctx.sink.on_file(FileDelivery {
            file_index,
            path: entry.path.clone(),
            acceptance: live.outcome.acceptance,
            hits: live.outcome.hits,
            diagnostics: live.outcome.diagnostics,
            cache_disposition: CacheDisposition::Live,
            source_bytes,
            wall_ns: live.wall_ns,
            nodes_visited: live.nodes_visited,
            anchor_dispatches: live.anchor_dispatches,
            structural_hits: live.structural_hits,
        });
        drop(permit);
        deliver_res?;
        self.live_file_indices.push(file_index);
        Ok(())
    }
}

/// Shared warm-cache index and live update recorder passed into a worker batch.
pub(super) struct CacheRuntime<'a> {
    /// Read-only lazy `pread` warm cache index shared across workers.
    pub(super) table: &'a CacheTable,
    /// Thread-safe live cache-update recorder.
    pub(super) recorder: &'a PendingRecorderTarget,
}

/// Streaming single-file workload scheduled on the shared LPT work-stealing pool.
pub(super) struct SingleFileWorkload<'a, P, I, R, L, S> {
    /// Sealed executable binding compiled `DirectProgram` and native provider `P`.
    sealed: &'a SealedQuery<P>,
    /// Instrumentation recorder cloned into each worker executor.
    instruments: &'a I,
    /// Ordered streaming file descriptors.
    entries: &'a [StreamFileEntry],
    /// On-demand file loader invoked inside `InFlightByteBudget`.
    loader: &'a L,
    /// Streaming per-file delivery sink.
    sink: &'a S,
    /// Read-only lazy `pread` warm cache index and live recorder shared across workers.
    cache: CacheRuntime<'a>,
    /// Pre-parse screening policy forwarded into `direct_match::execute_and_extract`.
    screen_mode: ScreenMode,
    /// Static profiling strategy marker.
    profile_mode: PhantomData<fn() -> R>,
}

impl<'a, P, I, R, L, S> SingleFileWorkload<'a, P, I, R, L, S> {
    /// Bind a streaming single-file batch onto the shared scheduler contract.
    pub(super) const fn new(
        sealed: &'a SealedQuery<P>,
        instruments: &'a I,
        entries: &'a [StreamFileEntry],
        loader: &'a L,
        sink: &'a S,
        cache: CacheRuntime<'a>,
        screen_mode: ScreenMode,
    ) -> Self {
        Self {
            sealed,
            instruments,
            entries,
            loader,
            sink,
            cache,
            screen_mode,
            profile_mode: PhantomData,
        }
    }
}

impl<P, I, R, L, S> ScheduledWorkload for SingleFileWorkload<'_, P, I, R, L, S>
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    I: Instruments,
    R: ProfileRecorder,
    L: FileLoaderPort,
    S: QuerySinkPort,
{
    type Output = WorkerOutput<R>;

    fn estimated_bytes(&self, file_index: usize) -> u64 {
        match self.entries.get(file_index) {
            Some(entry) => entry.estimated_bytes,
            None => 0_u64,
        }
    }

    fn run_worker(&self, claim: &WorkerClaim<'_, Self>) -> Self::Output {
        let Ok(direct_match) = catch_unwind(AssertUnwindSafe(|| {
            self.sealed
                .build_worker_direct_match(self.instruments.clone())
        })) else {
            return WorkerOutput::panicked();
        };
        let scratch = direct_match.new_scratch();
        let profile = R::new_program_state(self.sealed.program());
        let mut accum = WorkerAccum::<_, I, R> {
            direct_match,
            scratch,
            program: self.sealed.program(),
            screen_mode: self.screen_mode,
            instruments: self.instruments.clone(),
            profile,
            live_file_indices: Vec::new(),
            replayed_file_indices: Vec::new(),
            stats: BatchExecutionStats::zero(),
        };
        let failure = claim.run_steal_loop(|file_index, budget| {
            let step_ctx = SharedStepContext {
                loader: self.loader,
                sink: self.sink,
                cache_table: self.cache.table,
                recorder: self.cache.recorder,
                budget,
            };
            match self.entries.get(file_index.0) {
                Some(entry) => accum.run_one(file_index, entry, &step_ctx),
                None => Ok(()),
            }
        });
        WorkerOutput {
            live_file_indices: accum.live_file_indices,
            replayed_file_indices: accum.replayed_file_indices,
            stats: accum.stats,
            profile: accum.profile,
            failure,
        }
    }

    fn panicked_worker() -> Self::Output {
        WorkerOutput::panicked()
    }
}
