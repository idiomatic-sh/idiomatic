//! Value types for the uniform parse-memory multiplier contract.
use crate::author::types::{ByteSlice, SourcePath};
use crate::connection::errors::WalkError;
use crate::connection::types::{FileCompleteness, FillCompleteness, LanguageConnection};
use ryo_operators::operator_catalog::errors::RenderContext;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_table::table::types::Count;

/// Publication state of a visitor probe.
#[derive(Clone, Copy, Default)]
pub(super) enum ProbePublication<T> {
    /// No callback for this file yet.
    #[default]
    Pending,
    /// Value supplied by the visit.
    Published(T),
}

/// Which allocator reading is required at a sampling boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeapReading {
    /// High-water mark since the parse sample began, including freed parser buffers.
    Peak,
    /// Storage still allocated after a file has been released.
    Live,
}

/// Peak or budgeted heap size measured in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeapBytes(usize);

impl From<usize> for HeapBytes {
    #[inline]
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<HeapBytes> for usize {
    #[inline]
    fn from(value: HeapBytes) -> Self {
        value.0
    }
}

/// Maximum permitted `peak_heap_bytes / source_bytes` multiplier during a syntax-only parse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParseMemoryMultiplier(u32);

impl From<u32> for ParseMemoryMultiplier {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<ParseMemoryMultiplier> for u32 {
    #[inline]
    fn from(value: ParseMemoryMultiplier) -> Self {
        value.0
    }
}

/// Synthetic input sample and peak-heap multiplier ceiling for one language adapter.
#[derive(Clone, Copy, Debug)]
pub struct ParseMemorySample<'a> {
    /// Logical path recognized by the language adapter (for example `"parse_memory.rs"`).
    pub path: SourcePath<'a>,
    /// Realistic ~200-300 KB source bytes parsed with zero semantic fills requested.
    pub source: ByteSlice<'a>,
    /// Maximum allowed peak heap multiple of `source.len()`.
    pub max_multiplier: ParseMemoryMultiplier,
}

/// Measured peak-heap observation returned when a language adapter satisfies its multiplier ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseMemoryReport {
    /// Input source length in bytes.
    pub source_bytes: Count,
    /// Peak live heap bytes observed during syntax-only parse and `FileTree` projection.
    pub peak_heap_bytes: HeapBytes,
    /// Number of syntax tree elements projected into `FileTree`.
    pub element_count: Count,
    /// Configured ceiling multiplier checked against `peak_heap_bytes / source_bytes`.
    pub max_multiplier: ParseMemoryMultiplier,
}

/// Inputs for the Shield C high-water scratch shrink contract check.
#[derive(Clone, Copy, Debug)]
pub struct ScratchShrinkSample<'a> {
    /// Logical path recognized by the language adapter (for example `"large.rs"`).
    pub path: SourcePath<'a>,
    /// Large source file (`>= MIN_PARSE_MEMORY_SAMPLE_BYTES`) used to grow per-worker scratch.
    pub large_source: ByteSlice<'a>,
    /// Tiny source file walked before (warm-up) and after the large file.
    pub tiny_source: ByteSlice<'a>,
    /// Maximum permitted retained live heap delta on the reader after the large/tiny sequence.
    pub max_retained_bytes: HeapBytes,
}

/// Measured retained-heap report returned when a language adapter satisfies its scratch shrink ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScratchShrinkReport {
    /// Large input source length in bytes.
    pub large_source_bytes: Count,
    /// Number of syntax tree elements projected for the large sample.
    pub large_elements: Count,
    /// Retained live heap bytes above warm-up baseline immediately after the large file.
    pub retained_after_large: HeapBytes,
    /// Retained live heap bytes above warm-up baseline after the subsequent tiny file.
    pub retained_after_tiny: HeapBytes,
    /// Configured maximum retained live heap ceiling.
    pub max_retained_bytes: HeapBytes,
}

/// Optional malformed manifest sample supplied to [`super::interface::ParseMemoryServicePort::check_project_wanted_gate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrokenManifestProbe<'a> {
    /// Language has no project manifests.
    None,
    /// Language recognizes a manifest at `path` whose UTF-8 `text` is intentionally malformed.
    Broken {
        /// Repository-relative manifest path.
        path: SourcePath<'a>,
        /// Malformed manifest contents.
        text: ByteSlice<'a>,
    },
}

/// Which receipt to capture during file delivery.
pub(super) enum Reading {
    /// Read heap usage while the model is live.
    Peak,
    /// Capture only the model summary.
    Seen,
    /// Render syntax for this selected request.
    Render(RenderContext),
}

/// Summary returned by one naming-routing walk check.
#[derive(Clone, Copy)]
pub(super) struct ObservedWalk {
    /// Number of projected tree elements.
    pub(super) elements: Count,
    /// Completeness reported by the adapter.
    pub(super) completeness: FileCompleteness,
}

/// Active state of a parse-memory budget probe.
pub(super) struct ProbeState<'a, I, W, P, H> {
    /// Observer for the parse budget check.
    pub(super) instruments: I,
    /// Registration subject to the check.
    pub(super) linked: &'a LanguageConnection<W, P>,
    /// Worker-local heap counter.
    pub(super) heap: H,
    /// Receipt requested from the next visit.
    pub(super) reading: Reading,
    /// Completeness and element count observed at publication.
    pub(super) observed: ProbePublication<ObservedWalk>,
    /// Whether every demanded relation was available.
    pub(super) fills: FillCompleteness,
    /// Heap retained while the model was borrowed.
    pub(super) during: HeapBytes,
    /// Syntax rendering result for the current probe.
    pub(super) outcome: ProbePublication<Result<RenderOutcome, WalkError>>,
}

/// Delivery state pairing a parse-memory probe with the current file's deferred facts.
pub(super) struct ProbeDelivery<'a, S, F> {
    /// Retained counters for this probe.
    pub(super) probe: &'a mut S,
    /// Deferred per-file facts offered during delivery.
    pub(super) facts: &'a mut F,
}
