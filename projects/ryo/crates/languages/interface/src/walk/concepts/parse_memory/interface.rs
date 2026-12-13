//! Parse-memory contracts shared by providers.

use super::errors::{
    NamingContractError, ParseMemoryError, ProjectContractError, RenderContractError,
    ScratchShrinkError,
};
use super::types::{
    BrokenManifestProbe, HeapBytes, ParseMemoryReport, ParseMemorySample, ScratchShrinkReport,
    ScratchShrinkSample,
};
use crate::author::types::{ByteSlice, SourcePath};
use crate::connection::concepts::manifest::types::PerFileSupport;
use crate::connection::types::RenderSupport;
use instrumentation::Instruments;
use ryo_table::Count;
use ryo_tree::FileTree;

/// Checks syntax-only parse budgets and worker scratch retention.
pub trait ParseMemory {
    /// Runs a syntax-only walk (`words = Unwanted`, `notes = Unwanted`, `fields = Unwanted`)
    /// over a realistic ~200-300 KB source file and enforces `peak_heap_bytes <= max_multiplier * source_bytes`.
    ///
    /// The caller supplies `peak_heap_bytes` (typically `|| HeapBytes::from(dhat::HeapStats::get().max_bytes)`
    /// inside a fresh `dhat::Profiler` scope constructed after allocating `sample.source`) so peak live
    /// heap across parser arenas and `FileTree` projection is measured with zero semantic fills requested.
    ///
    /// # Errors
    ///
    /// Returns [`ParseMemoryError`] if the sample is smaller than [`super::constants::MIN_PARSE_MEMORY_SAMPLE_BYTES`],
    /// the walk fails, syntax or fill completeness is incomplete, the resulting tree is empty, or
    /// peak heap bytes exceed `sample.max_multiplier * sample.source.len()`.
    fn check_multiplier<P>(
        &self,
        sample: ParseMemorySample<'_>,
        peak_heap_bytes: P,
    ) -> Result<ParseMemoryReport, ParseMemoryError>
    where
        P: FnMut() -> HeapBytes;

    /// Runs a large file (`>= MIN_PARSE_MEMORY_SAMPLE_BYTES`) followed by a tiny file through a single
    /// reused worker reader (`notes = Wanted`, `words = Wanted`, `fields = Wanted`) and verifies that
    /// retained reader scratch heap bytes (`live_heap_bytes`) shrink back below `sample.max_retained_bytes`.
    ///
    /// An initial warm-up walk of `sample.tiny_source` establishes the baseline so one-time lazy parser
    /// initialization is excluded. Per-visit `FileTree` and `Symbols` are dropped before sampling so the
    /// delta isolates retained reader/adapter scratch.
    ///
    /// # Errors
    ///
    /// Returns [`ScratchShrinkError`] if the samples are invalid, any walk fails or produces an empty
    /// tree, or retained reader heap bytes exceed `sample.max_retained_bytes`.
    fn check_scratch_high_water_shrink<L>(
        &self,
        sample: ScratchShrinkSample<'_>,
        live_heap_bytes: L,
    ) -> Result<ScratchShrinkReport, ScratchShrinkError>
    where
        L: FnMut() -> HeapBytes;
}

/// Derived measurements of a completed parse visit.
pub trait ParseMemoryMetrics {
    /// Returns the hard peak-heap byte budget (`source_bytes * max_multiplier`).
    #[must_use = "discarding the computed byte budget drops the ceiling calculation"]
    fn budget_bytes(&self) -> HeapBytes;

    /// Returns the observed `peak_heap_bytes / source_bytes` ratio in integer hundredths
    /// (for example `1425` represents `14.25x`).
    #[must_use = "discarding the multiplier drops the measured memory amplification"]
    fn multiplier_hundredths(&self) -> Count;
}

/// Uniform routing and capability checks on a linked language.
pub trait LanguageChecks {
    /// Worker kit of the connection and the caller-owned file trees.
    type Instruments: Instruments;
    /// Verifies the C2 uniform `LanguageNaming` contract on this connection:
    /// 1. `recognizes(recognized_path) == Reads` and `recognizes(unrecognized_path) == Declines`.
    /// 2. `recognized_path` produces identical element count and completeness under `Detected` and `Named`.
    /// 3. `unrecognized_path` is refused with `WalkError::Unsupported` under `Detected`.
    /// 4. `unrecognized_path` succeeds with a non-empty tree under `Named`.
    ///
    /// # Errors
    ///
    /// Returns [`NamingContractError`] if any routing or parity invariant fails.
    fn check_naming_routing(
        &self,
        tree: FileTree<Self::Instruments>,
        recognized_path: SourcePath<'_>,
        unrecognized_path: SourcePath<'_>,
        source: ByteSlice<'_>,
    ) -> Result<(), NamingContractError>;

    /// Verifies the uniform H1 (`wanted` gate) and H2 (static `per_file_support`) contracts on this connection.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectContractError`] if any H1/H2 contract invariant is violated.
    fn check_project_wanted_gate(
        &self,
        broken_manifest: BrokenManifestProbe<'_>,
        expected_per_file: PerFileSupport,
    ) -> Result<(), ProjectContractError>;

    /// Verifies the uniform H3 syntax-rendering capability contract on this connection.
    ///
    /// # Errors
    ///
    /// Returns [`RenderContractError`] if any H3 contract invariant is violated.
    fn check_render_capability(
        &self,
        tree: FileTree<Self::Instruments>,
        recognized_path: SourcePath<'_>,
        source: ByteSlice<'_>,
        expected_render: RenderSupport,
    ) -> Result<(), RenderContractError>;
}
