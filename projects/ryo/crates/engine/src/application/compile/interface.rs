//! Service contract for compiling unified single-file and multi-language query packs.

use super::errors::CompileError;
use super::types::{CompileBuiltPackInput, CompilePlansPackInput, CompiledPackData, DigestBytes};

/// Compile typed query specifications or lowered plans against the bound language providers.
pub(crate) trait CompileServicePort: Send + Sync {
    /// Return the deterministic contract digest covering all registered languages.
    fn provider_contract(&self) -> DigestBytes;

    /// Lower, verify, and physically compile typed [`ryo_plan::query_builder::schema::MultiQuerySpec`]s.
    ///
    /// # Errors
    /// Returns [`CompileError`] on invalid specs, unknown/ambiguous languages, builder faults, or compilation errors.
    fn compile_built(&self, input: CompileBuiltPackInput)
    -> Result<CompiledPackData, CompileError>;

    /// Physically compile pre-lowered Stage-1 [`ryo_plan::pattern_plan::types::MatchPlan`]s on language 0.
    ///
    /// # Errors
    /// Returns [`CompileError`] on empty provider identity or direct-match compilation errors.
    fn compile_plans(&self, input: CompilePlansPackInput)
    -> Result<CompiledPackData, CompileError>;
}
