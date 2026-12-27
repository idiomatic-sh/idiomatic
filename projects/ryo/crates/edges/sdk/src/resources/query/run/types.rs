//! SDK-owned request, report, configuration, provider binding, and diagnostic data contracts.

use super::errors::RunError;
use instrumentation::{Instruments, Off};
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeProviderServicePort,
};
use ryo_operators::direct_match::schema::ScreenMode;
use std::num::NonZeroUsize;
use std::path::PathBuf;

/// Named identifier for a registered language provider.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProviderName(pub String);

/// Caller-selected language provider registration descriptor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderDescriptor {
    /// Human-readable provider identifier.
    pub name: ProviderName,
}

/// Ordered collection of caller-selected language providers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderRegistry {
    /// Registered provider descriptors in insertion order.
    pub providers: Vec<ProviderDescriptor>,
}

/// SDK-owned binding of a concrete native language provider with its canonical identity.
#[derive(Clone, Debug)]
pub struct BoundProvider<P> {
    /// Canonical provider / dialect identity baked into derived cache fingerprints.
    name: ProviderName,
    /// Native syntax-tree and suppression-policy provider.
    provider: P,
}

impl<P> BoundProvider<P>
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
{
    /// Bind a native language provider to a non-blank canonical [`ProviderName`].
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`] when `name` is blank.
    pub fn new(name: ProviderName, provider: P) -> Result<Self, RunError> {
        if name.0.trim().is_empty() {
            return Err(RunError::InvalidSpec(String::from(
                "provider name must not be blank",
            )));
        }
        Ok(Self { name, provider })
    }

    /// Borrow the canonical provider name.
    #[must_use]
    pub const fn name(&self) -> &ProviderName {
        &self.name
    }

    /// Build a registration [`ProviderDescriptor`] for this bound provider.
    #[must_use]
    pub fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: ProviderName(String::from(self.name.0.as_str())),
        }
    }

    /// Read the provider's static grammar vocabulary.
    pub(crate) fn grammar(&self) -> WalkVocabulary {
        self.provider.grammar()
    }

    /// Read the provider's compile-time capability contract.
    pub(crate) fn capabilities(&self) -> ProviderCapabilities {
        self.provider.capabilities()
    }

    /// Consume the binding into its canonical name and underlying provider.
    pub(crate) fn into_parts(self) -> (ProviderName, P) {
        (self.name, self.provider)
    }
}

/// Opaque 32-byte SHA-256 fingerprint derived internally from a sealed compiled executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProgramFingerprintDigest(pub [u8; 32]);

/// One rule source compiled into a sealed [`super::compile::CompiledQuery`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleSource {
    /// Canonical rule identifier.
    pub name: String,
    /// Exact RyoQL source text compiled for this rule.
    pub source: String,
}

/// One key-value execution setting bound into a sealed [`super::compile::CompiledQuery`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuerySetting {
    /// Setting or parameter key name.
    pub key: String,
    /// Canonical serialized setting value.
    pub value: String,
}

/// SDK-owned Stage-1 rule pack specification compiled against a [`BoundProvider`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryPackSpec {
    /// Ordered rule sources lowered and compiled into the sealed executable.
    pub rules: Vec<RuleSource>,
    /// Ordered settings and parameters affecting execution semantics.
    pub settings: Vec<QuerySetting>,
}

/// Content-addressed warm cache storage configuration for batch query execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchCache {
    /// Execute without reading or writing cached per-file results.
    Off,
    /// Persist packed binary cache files inside this directory keyed by derived executable digest.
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

/// SDK-owned batch execution configuration selecting workers, warm cache, screening, and instrumentation.
#[derive(Clone, Debug)]
pub struct RunConfig<I = Off> {
    /// Worker concurrency strategy (`Single` or `Parallel(n)`).
    pub workers: ExecutionWorkers,
    /// Content-addressed warm cache storage configuration.
    pub cache: BatchCache,
    /// Pre-parse screening policy (`Screened` or `Diagnosed`).
    pub screen_mode: ScreenMode,
    /// Caller-selected instrumentation adapter.
    pub instruments: I,
}

impl RunConfig<Off> {
    /// Create a single-worker, uncached, screened, unmeasured configuration.
    #[must_use]
    pub const fn single_worker() -> Self {
        Self {
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Off,
            screen_mode: ScreenMode::Screened,
            instruments: Off,
        }
    }
}

impl<I> RunConfig<I> {
    /// Select the worker concurrency strategy.
    #[must_use]
    pub const fn with_workers(mut self, workers: ExecutionWorkers) -> Self {
        self.workers = workers;
        self
    }

    /// Select the warm-cache storage configuration.
    #[must_use]
    pub fn with_cache(mut self, cache: BatchCache) -> Self {
        self.cache = cache;
        self
    }

    /// Select the pre-parse screening policy (`Screened` or `Diagnosed`).
    #[must_use]
    pub const fn with_screen_mode(mut self, screen_mode: ScreenMode) -> Self {
        self.screen_mode = screen_mode;
        self
    }

    /// Replace the instrumentation adapter with a caller-selected `Instruments` implementation.
    #[must_use]
    pub fn with_instruments<J>(self, instruments: J) -> RunConfig<J>
    where
        J: Instruments,
    {
        RunConfig {
            workers: self.workers,
            cache: self.cache,
            screen_mode: self.screen_mode,
            instruments,
        }
    }
}

/// SDK-owned multi-file execution configuration selecting workers and instrumentation.
#[derive(Clone, Debug)]
pub struct MultiFileRunConfig<I = Off> {
    /// Worker concurrency strategy (`Single` or `Parallel(n)`).
    pub workers: ExecutionWorkers,
    /// Caller-selected instrumentation adapter.
    pub instruments: I,
}

impl MultiFileRunConfig<Off> {
    /// Create a single-worker, unmeasured multi-file configuration.
    #[must_use]
    pub const fn single_worker() -> Self {
        Self {
            workers: ExecutionWorkers::Single,
            instruments: Off,
        }
    }
}

impl<I> MultiFileRunConfig<I> {
    /// Select the worker concurrency strategy.
    #[must_use]
    pub const fn with_workers(mut self, workers: ExecutionWorkers) -> Self {
        self.workers = workers;
        self
    }

    /// Replace the instrumentation adapter with a caller-selected `Instruments` implementation.
    #[must_use]
    pub fn with_instruments<J>(self, instruments: J) -> MultiFileRunConfig<J>
    where
        J: Instruments,
    {
        MultiFileRunConfig {
            workers: self.workers,
            instruments,
        }
    }
}

/// Zero-based index into the caller's batch file list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileIndex(pub usize);

/// Zero-based rule ordinal within a compiled rule pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleIndex(pub usize);

/// UTF-8 byte offset within a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteOffset(pub u32);

/// Compact kind discriminator of the matched syntax anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeKindCode(pub u16);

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

/// UTF-8 byte range of one collected parser or semantic diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DiagnosticSpan {
    /// Inclusive UTF-8 start byte offset.
    pub start: ByteOffset,
    /// Exclusive UTF-8 end byte offset.
    pub end: ByteOffset,
}

/// Execution stage that emitted a file diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiagnosticStage {
    /// Stage-1 parsing, matching, and summary extraction.
    StageOne,
}

/// Diagnostics collected for one file tagged with its batch index, path, and stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiagnostic {
    /// Zero-based index of the file in the batch request.
    pub file_index: FileIndex,
    /// Repository-relative UTF-8 path of the file.
    pub path: BatchPath,
    /// Execution stage that emitted these diagnostics.
    pub stage: DiagnosticStage,
    /// Parser or semantic diagnostic spans recorded for this file.
    pub spans: Vec<DiagnosticSpan>,
}

/// Stable syntax anchor identity for one emitted structural finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HitIdentity {
    /// Inclusive anchor start byte offset.
    pub start: ByteOffset,
    /// Exclusive anchor end byte offset.
    pub end: ByteOffset,
    /// Syntax kind code of the anchor.
    pub kind: NodeKindCode,
}

/// One deduplicated structural finding emitted for a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MatchHit {
    /// Zero-based rule ordinal that emitted this hit.
    pub rule: RuleIndex,
    /// Anchor identity within the file.
    pub id: HitIdentity,
    /// Inclusive emitted span start byte offset.
    pub start: ByteOffset,
    /// Exclusive emitted span end byte offset.
    pub end: ByteOffset,
}

/// Deduplicated structural hits emitted for one file in a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFindings {
    /// Zero-based index of the file in the batch request.
    pub file_index: FileIndex,
    /// Structural findings emitted for this file.
    pub hits: Vec<MatchHit>,
}

/// One source file rejected by the language parser alongside its collected syntax diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RejectedFile {
    /// Zero-based index of the rejected file in the batch request.
    pub file_index: FileIndex,
    /// Repository-relative UTF-8 path of the rejected file.
    pub path: BatchPath,
    /// Parser syntax diagnostic byte spans recorded during rejection.
    pub diagnostics: Vec<DiagnosticSpan>,
}

/// Explicit live-execution, cache-replay, and rejection counters for a batch query run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchStats {
    /// Files evaluated live by the execution engine.
    pub files_executed: usize,
    /// Files replayed directly from the packed warm cache.
    pub files_from_cache: usize,
    /// Total files rejected by the language parser (live + replayed).
    pub files_rejected: usize,
    /// Live-evaluated files rejected by the language parser.
    pub files_rejected_live: usize,
}

/// Whether batch execution records granular execution profile counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileRecording {
    /// Execute without per-stage profiling counters.
    Off,
    /// Record granular execution counters across the batch.
    On,
}

/// SDK-owned summary of recorded execution counters across a batch run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileSummary {
    /// Total files seen by live or cached execution.
    pub files_seen: usize,
    /// Files screened out before parsing.
    pub files_screened_out: usize,
    /// Files parsed into syntax trees.
    pub files_parsed: usize,
    /// Total syntax nodes visited.
    pub nodes_visited: usize,
    /// Total clause anchor dispatches.
    pub anchor_dispatches: usize,
    /// Total structural candidate hits.
    pub structural_hits: usize,
    /// Total emitted deduplicated findings.
    pub emitted_hits: usize,
}

/// Profile output produced by an SDK batch query run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordedProfile {
    /// Profiling counters were not requested.
    Off,
    /// Aggregated execution counters recorded during batch evaluation.
    Recorded(ProfileSummary),
}

/// SDK batch execution request over ordered repository source files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRequest {
    /// Ordered repository files to evaluate.
    pub files: Vec<SourceFile>,
    /// Whether to record granular execution counters.
    pub recording: ProfileRecording,
}

/// SDK batch execution report carrying per-file findings, rejections, diagnostics, stats, and optional profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunReport {
    /// Per-file findings in deterministic input order.
    pub files: Vec<FileFindings>,
    /// Files rejected by the language parser in deterministic input order.
    pub rejected_files: Vec<RejectedFile>,
    /// Collected diagnostics tagged by file and execution stage.
    pub diagnostics: Vec<FileDiagnostic>,
    /// Deterministic sorted indices of files evaluated live in this batch.
    pub live_file_indices: Vec<FileIndex>,
    /// Deterministic sorted indices of files replayed directly from warm cache.
    pub replayed_file_indices: Vec<FileIndex>,
    /// Honest accounting of live executions, cache replays, and parser rejections.
    pub stats: BatchStats,
    /// Whether the warm cache was disabled, newly created, or loaded from disk.
    pub cache_load: super::stream_types::CacheLoadOutcome,
    /// Optional aggregated execution profile represented as an explicit state.
    pub profile: RecordedProfile,
}
