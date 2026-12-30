//! Pack compiler contract lowering `&[MatchPlan]` into a `DirectProgram`.

use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::DirectProgram;
use ryo_language::GrammarClosure;
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_relations::description::types::ProviderCapabilities;
use ryo_relations::table::types::Count;

/// Compile a declarative rule pack once into a stateless direct-pull program.
pub trait CompilerServicePort: Send + Sync {
    /// Lower every `MatchPlan` against `grammar` and `capabilities` into a pre-screened `DirectProgram`.
    ///
    /// # Errors
    /// Rejects unsupported provider properties, malformed regexes, conflicting comment grammars,
    /// invalid keyed edges, unindexable clauses, Cartesian scans, or VM capacity overflow.
    fn compile_with_capabilities(
        &self,
        grammar: &[GrammarClosure],
        capabilities: ProviderCapabilities,
        plans: &[MatchPlan],
    ) -> Result<DirectProgram, DirectCompileError>;

    /// Lower every `MatchPlan` while preserving caller-requested extra exported capture slots per rule.
    ///
    /// # Errors
    /// Rejects unsupported provider properties, malformed regexes, conflicting comment grammars,
    /// invalid keyed edges, unindexable clauses, Cartesian scans, or VM capacity overflow.
    fn compile_with_exports(
        &self,
        grammar: &[GrammarClosure],
        capabilities: ProviderCapabilities,
        plans: &[MatchPlan],
        extra_exported: &[Box<[Count]>],
    ) -> Result<DirectProgram, DirectCompileError>;
}
