//! Internal compiler contract lowering `ComparePlan` and `ExtractPlan` into compiled artifacts.

use super::super::super::errors::CompareCompileError;
use super::super::super::schema::CompareProgram;
use super::types::PreparedExtractPack;
use ryo_language::ProviderCapabilities;
use ryo_plan::compare_plan::types::{ComparePlan, ExtractPlan};

/// Stateless compiler contract lowering declarative comparison and extraction plans.
pub trait CompareCompilerServicePort: Send + Sync {
    /// Compile a slice of planned Stage-2 `ComparePlan`s into one `CompareProgram`.
    ///
    /// # Errors
    /// Returns `CompareCompileError` when any clause has empty bindings, an unbounded join,
    /// an invalid regex/glob, or an unsupported tuple conversion.
    fn compile_program(&self, plans: &[ComparePlan])
    -> Result<CompareProgram, CompareCompileError>;

    /// Validate an `ExtractPlan` against `capabilities` and build its Stage-1 direct-match pack inputs.
    ///
    /// # Errors
    /// Returns `CompareCompileError` on reserved/duplicate/unknown relations, invalid inline regexes,
    /// unsupported extract expressions, or unsupported provider properties.
    fn prepare_extract_pack(
        &self,
        plan: &ExtractPlan,
        capabilities: ProviderCapabilities,
    ) -> Result<PreparedExtractPack, CompareCompileError>;
}
