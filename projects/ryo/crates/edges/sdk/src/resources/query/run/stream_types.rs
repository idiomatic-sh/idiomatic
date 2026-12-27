//! SDK-owned streaming batch execution, lazy file-loading, and detailed profiling contracts.

use super::types::{
    BatchBytes, BatchPath, BatchStats, DiagnosticSpan, FileIndex, MatchHit, ProfileRecording,
};
use ryo_language::{Flag, SyntaxAcceptance};
use ryo_operators::direct_match::schema::ExecutionProfile;

/// Named RyoQL fragment module supplied alongside a rule pack during compilation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryModule {
    /// Logical module path imported by rules (for example, `lang/pack/common`).
    pub name: String,
    /// Exact RyoQL fragment source text.
    pub source: String,
}

/// Result of initializing the warm cache for a batch run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheLoadOutcome {
    /// Warm caching was disabled for this batch.
    Disabled,
    /// Warm caching was enabled and initialized a new cache file (cold run).
    Created,
    /// Warm caching loaded and verified an existing `.ryocache` file from disk.
    Loaded,
}

/// Whether a delivered file outcome was evaluated live or replayed from warm cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheDisposition {
    /// File was evaluated live by the execution engine.
    Live,
    /// File was satisfied directly from the packed warm cache.
    Replayed,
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
    /// Raw file source bytes loaded on demand under the engine's in-flight byte budget.
    pub source: BatchBytes,
    /// File context metadata (`executable`, `readable`, `module`).
    pub meta: FileContextMeta,
}

/// Lightweight file descriptor submitted to [`StreamRunRequest`] prior to on-demand loading.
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
    pub hits: Vec<MatchHit>,
    /// Collected syntax or semantic diagnostic spans for this file.
    pub diagnostics: Vec<DiagnosticSpan>,
    /// Whether this file was executed live or replayed from warm cache.
    pub cache_disposition: CacheDisposition,
    /// Exact source byte length observed for this file.
    pub source_bytes: u64,
    /// Per-file wall time in nanoseconds when profiling is enabled (`0` otherwise).
    pub wall_ns: u64,
    /// Per-file visited AST node delta when profiling is enabled (`0` otherwise).
    pub nodes_visited: usize,
    /// Per-file anchor dispatch delta when profiling is enabled (`0` otherwise).
    pub anchor_dispatches: usize,
    /// Per-file structural hit delta when profiling is enabled (`0` otherwise).
    pub structural_hits: usize,
}

/// Detailed execution profile emitted by streaming runs when profiling is requested.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetailedRecordedProfile {
    /// Profiling counters were not requested.
    Off,
    /// Full aggregated RyoQL execution counters and per-stage timings.
    Recorded(Box<ExecutionProfile>),
}

/// SDK streaming batch request evaluated with lazy per-file loading and immediate sink delivery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamRunRequest {
    /// Ordered repository file descriptors loaded on demand by the caller's loader.
    pub files: Vec<StreamFileEntry>,
    /// Whether to record granular execution counters.
    pub recording: ProfileRecording,
}

/// Summary report emitted after streaming every per-file outcome through [`super::interface::QuerySinkPort`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamRunReport {
    /// Deterministic sorted indices of files evaluated live in this batch.
    pub live_file_indices: Vec<FileIndex>,
    /// Deterministic sorted indices of files replayed directly from warm cache.
    pub replayed_file_indices: Vec<FileIndex>,
    /// Honest accounting of live executions, cache replays, and parser rejections.
    pub stats: BatchStats,
    /// Whether the warm cache was disabled, newly created, or loaded from disk.
    pub cache_load: CacheLoadOutcome,
    /// Optional full execution profile represented as an explicit state.
    pub profile: DetailedRecordedProfile,
}
