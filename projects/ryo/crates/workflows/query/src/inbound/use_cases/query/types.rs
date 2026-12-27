//! Request, fingerprint, diagnostic, and report data types for batch structural query execution.

use super::constants::QUERY_RUN_POINT;
use super::errors::QueryError;
use instrumentation::PointName;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_language::{ByteSpan, Count};
use ryo_operators::direct_match::schema::{DirectHit, ExecutionProfile, ProfileSink};
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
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
    /// Files rejected by the language parser (`SyntaxAcceptance::Rejected`).
    pub files_rejected: usize,
}

impl BatchExecutionStats {
    /// Create zeroed batch execution counters.
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            files_executed: 0_usize,
            files_from_cache: 0_usize,
            files_rejected: 0_usize,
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

/// Static ZST profiling strategy eliminating runtime mode-flag branching inside batch loops.
pub(crate) trait ProfileRecorder {
    /// Worker-local profile accumulator (`QuietProfileState` for quiet runs, `Box<ExecutionProfile>` when active).
    type State: Send;

    /// Allocate fresh worker-local profile state from `engine`.
    fn new_worker_state<E>(engine: &E) -> Result<Self::State, QueryError>
    where
        E: ExecuteServicePort;

    /// Construct placeholder profile state for a panicked worker.
    fn panicked_state() -> Self::State;

    /// Borrow a `ProfileSink` for one live engine execution step.
    fn sink(state: &mut Self::State) -> ProfileSink<'_>;

    /// Account for one file satisfied directly from the packed warm cache.
    fn record_cache_replay(state: &mut Self::State, hits: &[DirectHit]);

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
    fn new_worker_state<E>(_: &E) -> Result<Self::State, QueryError>
    where
        E: ExecuteServicePort,
    {
        Ok(QuietProfileState)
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
    fn record_cache_replay(_: &mut Self::State, _: &[DirectHit]) {}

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

    fn new_worker_state<E>(engine: &E) -> Result<Self::State, QueryError>
    where
        E: ExecuteServicePort,
    {
        match catch_unwind(AssertUnwindSafe(|| engine.new_profile())) {
            Ok(fresh) => Ok(Box::new(fresh)),
            Err(_) => Err(QueryError::WorkerPanicked),
        }
    }

    fn panicked_state() -> Self::State {
        Box::new(ExecutionProfile::empty())
    }

    #[inline]
    fn sink(state: &mut Self::State) -> ProfileSink<'_> {
        ProfileSink::Profiled(state.as_mut())
    }

    fn record_cache_replay(state: &mut Self::State, hits: &[DirectHit]) {
        state.files_seen.0 = state.files_seen.0.saturating_add(1_usize);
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

/// Complete batch evaluation output emitted by `QueryUseCase`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryReport {
    /// Per-file findings in deterministic input order.
    pub files: Vec<FileFindings>,
    /// Files rejected by the language parser in deterministic input order.
    pub rejected_files: Vec<RejectedFile>,
    /// Collected diagnostics tagged by file and execution stage in deterministic order.
    pub diagnostics: Vec<FileDiagnostic>,
    /// Honest accounting of live executions, cache replays, and parser rejections.
    pub stats: BatchExecutionStats,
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
