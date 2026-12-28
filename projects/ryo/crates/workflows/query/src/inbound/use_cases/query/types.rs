//! Request, fingerprint, streaming delivery, diagnostic, and report data types for batch execution.

use super::constants::QUERY_RUN_POINT;
use instrumentation::PointName;
use ryo_language::{ByteSpan, Count, Flag, SyntaxAcceptance};
use ryo_operators::direct_match::schema::{
    DirectHit, DirectProgram, ExecutionProfile, ProfileSink, ScreenMode,
};
use sha2::{Digest as _, Sha256};
use std::num::NonZeroUsize;
use std::path::PathBuf;

/// Domain-separated SHA-256 fingerprint derived internally from a sealed compiled executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProgramFingerprint([u8; 32]);

impl ProgramFingerprint {
    /// Wrap a derived SHA-256 digest computed internally from a sealed compiled executable.
    pub(super) const fn from_digest(digest: [u8; 32]) -> Self {
        Self(digest)
    }

    /// Borrow the 32-byte fingerprint digest.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Derive a domain-separated fingerprint incorporating `mode` so `Screened` and `Diagnosed`
    /// warm-cache files never collide.
    #[must_use]
    pub(super) fn for_screen_mode(self, mode: ScreenMode) -> Self {
        match mode {
            ScreenMode::Screened => self,
            ScreenMode::Diagnosed => {
                let mut hasher = Sha256::new();
                hasher.update(self.0);
                hasher.update(b"\x01diagnosed");
                let digest: [u8; 32] = hasher.finalize().into();
                Self(digest)
            }
        }
    }
}

/// Validated hit-identity domain enforced when decoding or inserting warm-cache outcomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CacheIdentityDomain {
    /// Number of compiled rules (`DirectHit::rule.0 < rule_count`).
    pub rule_count: usize,
    /// Number of vocabulary syntax kinds (`DirectHit::id.kind < kind_count`, or `0` when unbounded).
    pub kind_count: usize,
}

/// One configuration key-value setting bound into a sealed compiled query.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DescriptorSetting {
    /// Setting or parameter key name.
    pub key: Box<str>,
    /// Canonical serialized setting value.
    pub value: Box<str>,
}

/// Content-addressed warm cache storage configuration for batch query execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchCache {
    /// Execute without reading or writing cached per-file results.
    Off,
    /// Persist one packed binary cache file per [`ProgramFingerprint`] inside this directory.
    Directory(PathBuf),
}

/// Result of initializing the warm cache for a batch run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheLoadOutcome {
    /// Warm caching was disabled for this batch.
    Disabled,
    /// Warm caching was enabled and no prior `.ryocache` file existed on disk (cold run).
    Created,
    /// Warm caching loaded and verified an existing `.ryocache` file from disk.
    Loaded,
}

/// Whether one delivered file outcome was computed live or replayed from warm cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheDisposition {
    /// File was evaluated live by the execution engine.
    Live,
    /// File was satisfied directly from the packed warm cache.
    Replayed,
}

/// Worker concurrency strategy for batch query execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionWorkers {
    /// Evaluate files sequentially on the calling thread.
    Single,
    /// Evaluate files in parallel across `NonZeroUsize` threads with longest-first work-stealing.
    Parallel(NonZeroUsize),
}

/// Zero-based index into the caller's batch file list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileIndex(pub usize);

/// Repository-relative UTF-8 file path for a batch source entry.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BatchPath(pub String);

/// Raw source bytes for one batch source entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchBytes(pub Vec<u8>);

/// One owned source file submitted for batch structural evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// Repository-relative UTF-8 file path.
    pub path: BatchPath,
    /// Raw file source bytes.
    pub source: BatchBytes,
}

/// Per-file filesystem and logical context metadata passed into `FileContext` and warm-cache keys.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileContextMeta {
    /// Whether the file carries executable permission bits.
    pub executable: Flag,
    /// Whether the file was readable on disk.
    pub readable: Flag,
    /// Logical module path (for example, dotted package path) when applicable.
    pub module: Box<str>,
}

impl FileContextMeta {
    /// Default file metadata: non-executable, readable, empty module name.
    #[must_use]
    pub fn standard() -> Self {
        Self {
            executable: Flag::Lowered,
            readable: Flag::Raised,
            module: Box::from(""),
        }
    }
}

/// Loaded raw bytes and file-context metadata returned by a caller's [`super::interface::FileLoaderPort`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedSourceFile {
    /// Raw file source bytes loaded on demand under `InFlightByteBudget`.
    pub source: BatchBytes,
    /// File context metadata (`executable`, `readable`, `module`).
    pub meta: FileContextMeta,
}

/// Lightweight entry describing one file in a streaming batch prior to on-demand loading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamFileEntry {
    /// Repository-relative UTF-8 file path.
    pub path: BatchPath,
    /// Estimated byte length used for LPT work scheduling and in-flight byte budgeting.
    pub estimated_bytes: u64,
}

/// Per-file outcome delivered immediately to [`super::interface::QuerySinkPort`] on completion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDelivery {
    /// Zero-based index of the file in the batch request.
    pub file_index: FileIndex,
    /// Repository-relative UTF-8 file path.
    pub path: BatchPath,
    /// Independent syntax acceptance verdict (`Accepted` vs `Rejected`).
    pub acceptance: SyntaxAcceptance,
    /// Deduplicated structural or lexical hits emitted for this file.
    pub hits: Vec<DirectHit>,
    /// Collected syntax or semantic diagnostic spans for this file.
    pub diagnostics: Vec<ByteSpan>,
    /// Whether this file was executed live or replayed from warm cache.
    pub cache_disposition: CacheDisposition,
    /// Exact source byte length observed for this file.
    pub source_bytes: u64,
    /// Per-file wall time in nanoseconds when profiling is enabled (0 otherwise).
    pub wall_ns: u64,
    /// Per-file visited AST node delta when profiling is enabled (0 otherwise).
    pub nodes_visited: usize,
    /// Per-file anchor dispatch delta when profiling is enabled (0 otherwise).
    pub anchor_dispatches: usize,
    /// Per-file structural hit delta when profiling is enabled (0 otherwise).
    pub structural_hits: usize,
}

/// Deduplicated structural hits emitted for one file in a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFindings {
    /// Zero-based index of the file in the batch request.
    pub file_index: FileIndex,
    /// Structural findings emitted for this file.
    pub hits: Vec<DirectHit>,
}

/// Execution stage that produced one file's collected diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiagnosticStage {
    /// Stage-1 parsing, structural matching, and summary extraction.
    StageOne,
}

/// Diagnostics collected for one source file tagged by file index, path, and execution stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiagnostic {
    /// Zero-based index of the file in the batch request.
    pub file_index: FileIndex,
    /// Repository-relative UTF-8 path of the file.
    pub path: BatchPath,
    /// Execution stage that emitted these diagnostics.
    pub stage: DiagnosticStage,
    /// Parser or semantic diagnostic spans within the file.
    pub spans: Vec<ByteSpan>,
}

/// One source file rejected by the language parser alongside its collected syntax diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RejectedFile {
    /// Zero-based index of the rejected file in the batch request.
    pub file_index: FileIndex,
    /// Repository-relative UTF-8 path of the rejected file.
    pub path: BatchPath,
    /// Parser syntax diagnostic byte spans recorded during rejection.
    pub diagnostics: Vec<ByteSpan>,
}

/// Explicit execution, cache-replay, and rejection counters for a batch query run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchExecutionStats {
    /// Files evaluated live by the execution engine.
    pub files_executed: usize,
    /// Files satisfied directly from the packed warm cache.
    pub files_from_cache: usize,
    /// Total files rejected by the language parser (`Live` + `Replayed`).
    pub files_rejected: usize,
    /// Live-evaluated files rejected by the language parser (`files_executed - files_rejected_live == accepted live`).
    pub files_rejected_live: usize,
}

impl BatchExecutionStats {
    /// Create zeroed batch execution counters.
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            files_executed: 0_usize,
            files_from_cache: 0_usize,
            files_rejected: 0_usize,
            files_rejected_live: 0_usize,
        }
    }
}

/// Whether batch execution records granular `ExecutionProfile` counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileRecording {
    /// Execute without per-stage profiling counters.
    Off,
    /// Record granular RyoQL execution counters across the batch.
    On,
}

/// Profile output produced by a batch query run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordedProfile {
    /// Profiling counters were not requested.
    Off,
    /// Aggregated RyoQL execution counters and stage timings.
    Recorded(Box<ExecutionProfile>),
}

/// Snapshot of per-file counter baselines captured before evaluating a single file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileProfileBaseline {
    /// Cumulative `nodes_visited` before this file.
    pub(crate) nodes: usize,
    /// Cumulative `anchor_dispatches` before this file.
    pub(crate) dispatches: usize,
    /// Cumulative `structural_hits` before this file.
    pub(crate) structural_hits: usize,
}

/// Per-file counter deltas recorded when profiling is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileProfileDelta {
    /// Visited AST nodes for this file.
    pub(crate) nodes: usize,
    /// Anchor dispatches for this file.
    pub(crate) dispatches: usize,
    /// Structural candidate hits for this file.
    pub(crate) structural_hits: usize,
}

/// A file can deliver zero or more intermediate chunks and always has one final tail.
pub(crate) enum ReplayPart<'a> {
    /// Intermediate hits from a streamed cache entry.
    Chunk(&'a [DirectHit]),
    /// Final hits, possibly empty, completing the replay of one file.
    Tail(&'a [DirectHit]),
}

/// Static ZST profiling strategy eliminating runtime mode-flag branching inside batch loops.
pub(crate) trait ProfileRecorder {
    /// Worker-local profile accumulator (`QuietProfileState` for quiet runs, `Box<ExecutionProfile>` when active).
    type State: Send;

    /// Allocate fresh worker-local profile state directly from a compiled [`DirectProgram`].
    fn new_program_state(program: &DirectProgram) -> Self::State;

    /// Construct placeholder profile state for a panicked worker.
    fn panicked_state() -> Self::State;

    /// Borrow a `ProfileSink` for one live engine execution step.
    fn sink(state: &mut Self::State) -> ProfileSink<'_>;

    /// Capture counter baselines before evaluating one live file.
    fn snapshot_before(state: &Self::State) -> FileProfileBaseline;

    /// Compute counter deltas after evaluating one live file.
    fn delta_after(state: &Self::State, before: FileProfileBaseline) -> FileProfileDelta;

    /// Whether per-file wall-clock timing should be captured.
    fn measures_per_file_wall() -> Flag;

    /// Count every replayed hit and each completed file once.
    fn record_cache_replay(state: &mut Self::State, part: ReplayPart<'_>);

    /// Account for one post-screen syntax validation parse in multi-file comparison mode.
    fn record_after_screen_parse(state: &mut Self::State);

    /// Account for one compare-only syntax validation parse in multi-file comparison mode.
    fn record_compare_only_parse(state: &mut Self::State);

    /// Merge every worker's profile state into the final [`RecordedProfile`].
    fn finish<I>(states: I) -> RecordedProfile
    where
        I: IntoIterator<Item = Self::State>;
}

/// Zero-sized placeholder state carried by workers during quiet (non-profiled) batches.
pub(crate) struct QuietProfileState;

/// Zero-overhead ZST profiling strategy for quiet (non-profiled) batches.
pub(crate) struct QuietProfileRecorder;

impl ProfileRecorder for QuietProfileRecorder {
    type State = QuietProfileState;

    #[inline]
    fn new_program_state(_: &DirectProgram) -> Self::State {
        QuietProfileState
    }

    #[inline]
    fn panicked_state() -> Self::State {
        QuietProfileState
    }

    #[inline]
    fn sink(_: &mut Self::State) -> ProfileSink<'_> {
        ProfileSink::Quiet
    }

    #[inline]
    fn snapshot_before(_: &Self::State) -> FileProfileBaseline {
        FileProfileBaseline {
            nodes: 0_usize,
            dispatches: 0_usize,
            structural_hits: 0_usize,
        }
    }

    #[inline]
    fn delta_after(_: &Self::State, _: FileProfileBaseline) -> FileProfileDelta {
        FileProfileDelta {
            nodes: 0_usize,
            dispatches: 0_usize,
            structural_hits: 0_usize,
        }
    }

    #[inline]
    fn measures_per_file_wall() -> Flag {
        Flag::Lowered
    }

    #[inline]
    fn record_cache_replay(_: &mut Self::State, _: ReplayPart<'_>) {}

    #[inline]
    fn record_after_screen_parse(_: &mut Self::State) {}

    #[inline]
    fn record_compare_only_parse(_: &mut Self::State) {}

    #[inline]
    fn finish<I>(_: I) -> RecordedProfile
    where
        I: IntoIterator<Item = Self::State>,
    {
        RecordedProfile::Off
    }
}

/// Active ZST profiling strategy accumulating granular RyoQL counters across workers.
pub(crate) struct ActiveProfileRecorder;

impl ProfileRecorder for ActiveProfileRecorder {
    type State = Box<ExecutionProfile>;

    fn new_program_state(program: &DirectProgram) -> Self::State {
        Box::new(ExecutionProfile::from(program))
    }

    fn panicked_state() -> Self::State {
        Box::new(ExecutionProfile::empty())
    }

    #[inline]
    fn sink(state: &mut Self::State) -> ProfileSink<'_> {
        ProfileSink::Profiled(state.as_mut())
    }

    #[inline]
    fn snapshot_before(state: &Self::State) -> FileProfileBaseline {
        FileProfileBaseline {
            nodes: state.nodes_visited.0,
            dispatches: state.anchor_dispatches.0,
            structural_hits: state.structural_hits.0,
        }
    }

    #[inline]
    fn delta_after(state: &Self::State, before: FileProfileBaseline) -> FileProfileDelta {
        FileProfileDelta {
            nodes: state.nodes_visited.0.saturating_sub(before.nodes),
            dispatches: state.anchor_dispatches.0.saturating_sub(before.dispatches),
            structural_hits: state
                .structural_hits
                .0
                .saturating_sub(before.structural_hits),
        }
    }

    #[inline]
    fn measures_per_file_wall() -> Flag {
        Flag::Raised
    }

    fn record_cache_replay(state: &mut Self::State, part: ReplayPart<'_>) {
        let hits = match part {
            ReplayPart::Chunk(hits) => hits,
            ReplayPart::Tail(hits) => {
                state.files_seen.0 = state.files_seen.0.saturating_add(1_usize);
                hits
            }
        };
        for hit in hits {
            state.emitted_hits.0 = state.emitted_hits.0.saturating_add(1_usize);
            if state.per_rule_emitted.len() <= hit.rule.0 {
                state
                    .per_rule_emitted
                    .resize(hit.rule.0 + 1_usize, Count(0_usize));
            }
            if let Some(slot) = state.per_rule_emitted.get_mut(hit.rule.0) {
                slot.0 = slot.0.saturating_add(1_usize);
            }
        }
    }

    #[inline]
    fn record_after_screen_parse(state: &mut Self::State) {
        state.files_screened_out.0 = state.files_screened_out.0.saturating_sub(1_usize);
        state.files_parsed.0 = state.files_parsed.0.saturating_add(1_usize);
    }

    #[inline]
    fn record_compare_only_parse(state: &mut Self::State) {
        state.files_seen.0 = state.files_seen.0.saturating_add(1_usize);
        state.files_parsed.0 = state.files_parsed.0.saturating_add(1_usize);
    }

    fn finish<I>(states: I) -> RecordedProfile
    where
        I: IntoIterator<Item = Self::State>,
    {
        let mut iter = states.into_iter();
        let Some(mut total) = iter.next() else {
            return RecordedProfile::Recorded(Box::new(ExecutionProfile::empty()));
        };
        for part in iter {
            *total += part.as_ref();
        }
        RecordedProfile::Recorded(total)
    }
}

/// Batch evaluation request supplied to `QueryUseCase`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryRequest {
    /// Ordered repository files to evaluate.
    pub files: Vec<SourceFile>,
    /// Whether to record granular execution counters.
    pub recording: ProfileRecording,
}

/// Streaming batch evaluation request supplied to [`super::interface::StreamingQueryUseCase`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamQueryRequest {
    /// Ordered file entries loaded lazily by the caller's [`super::interface::FileLoaderPort`].
    pub files: Vec<StreamFileEntry>,
    /// Whether to record granular execution counters.
    pub recording: ProfileRecording,
}

/// Complete batch evaluation output emitted by `QueryUseCase`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryReport {
    /// Per-file findings in deterministic input order.
    pub files: Vec<FileFindings>,
    /// Files rejected by the language parser in deterministic input order.
    pub rejected_files: Vec<RejectedFile>,
    /// Collected diagnostics tagged by file and execution stage in deterministic order.
    pub diagnostics: Vec<FileDiagnostic>,
    /// Deterministic sorted indices of files evaluated live in this batch.
    pub live_file_indices: Vec<FileIndex>,
    /// Deterministic sorted indices of files replayed directly from warm cache.
    pub replayed_file_indices: Vec<FileIndex>,
    /// Honest accounting of live executions, cache replays, and parser rejections.
    pub stats: BatchExecutionStats,
    /// Whether the warm cache was disabled, newly created, or loaded from disk.
    pub cache_load: CacheLoadOutcome,
    /// Optional aggregated execution profile represented as an explicit state.
    pub profile: RecordedProfile,
}

/// Summary report emitted after streaming every per-file outcome through [`super::interface::QuerySinkPort`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamQueryReport {
    /// Deterministic sorted indices of files evaluated live in this batch.
    pub live_file_indices: Vec<FileIndex>,
    /// Deterministic sorted indices of files replayed directly from warm cache.
    pub replayed_file_indices: Vec<FileIndex>,
    /// Honest accounting of live executions, cache replays, and parser rejections.
    pub stats: BatchExecutionStats,
    /// Whether the warm cache was disabled, newly created, or loaded from disk.
    pub cache_load: CacheLoadOutcome,
    /// Optional aggregated execution profile represented as an explicit state.
    pub profile: RecordedProfile,
}

/// Closed instrumentation point vocabulary for batch query execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueryPoint {
    /// Run a batch query across source files.
    Run,
}

impl From<QueryPoint> for PointName {
    fn from(point: QueryPoint) -> Self {
        match point {
            QueryPoint::Run => instrumentation::point_literal(QUERY_RUN_POINT),
        }
    }
}
