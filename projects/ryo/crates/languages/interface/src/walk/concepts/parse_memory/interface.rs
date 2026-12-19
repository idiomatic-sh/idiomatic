//! Parse-memory contracts shared by providers.

use super::errors::{
    NamingContractError, ParseMemoryError, ProjectContractError, RenderContractError,
    ScratchShrinkError,
};
use super::types::{
    BrokenManifestProbe, ParseMemoryReport, ParseMemorySample, ScratchShrinkReport,
    ScratchShrinkSample,
};
use crate::author::types::{ByteSlice, SourcePath};
use crate::connection::concepts::manifest::types::PerFileSupport;
use crate::connection::types::RenderSupport;
/// Checks syntax-only budgets and adapter capability promises on one registration.
pub trait ParseMemoryServicePort {
    /// Compare observed heap peaks with the source size.
    /// # Errors
    /// Reject invalid, incomplete, failed or oversized samples.
    fn check_multiplier(
        &mut self,
        sample: ParseMemorySample<'_>,
    ) -> Result<ParseMemoryReport, ParseMemoryError>;
    /// Sample retained heap after warming up and visiting a large then a tiny file.
    /// # Errors
    /// Reject invalid samples, failed walks or excessive retained bytes.
    fn check_scratch_high_water_shrink(
        &mut self,
        sample: ScratchShrinkSample<'_>,
    ) -> Result<ScratchShrinkReport, ScratchShrinkError>;
    /// Verifies the C2 uniform `LanguageNaming` contract on `linked`:
    /// 1. `recognizes(recognized_path) == Reads` and `recognizes(unrecognized_path) == Declines`.
    /// 2. `recognized_path` produces identical element count and completeness under `Detected` and `Named`.
    /// 3. `unrecognized_path` is refused with `WalkError::Unsupported` under `Detected`.
    /// 4. `unrecognized_path` succeeds with a non-empty tree under `Named`.
    ///
    /// # Errors
    ///
    /// Returns [`NamingContractError`] if any routing or parity invariant fails.
    fn check_naming_routing(
        &mut self,
        recognized_path: SourcePath<'_>,
        unrecognized_path: SourcePath<'_>,
        source: ByteSlice<'_>,
    ) -> Result<(), NamingContractError>;
    /// Verifies the uniform H1 (`wanted` gate) and H2 (static `per_file_support`) contracts on `linked`.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectContractError`] if any H1/H2 contract invariant is violated.
    fn check_project_wanted_gate(
        &mut self,
        broken_manifest: BrokenManifestProbe<'_>,
        expected_per_file: PerFileSupport,
    ) -> Result<(), ProjectContractError>;
    /// Verifies the uniform H3 syntax-rendering capability contract on `linked`.
    ///
    /// # Errors
    ///
    /// Returns [`RenderContractError`] if any H3 contract invariant is violated.
    fn check_render_capability(
        &mut self,
        recognized_path: SourcePath<'_>,
        source: ByteSlice<'_>,
        expected_render: RenderSupport,
    ) -> Result<(), RenderContractError>;
}
