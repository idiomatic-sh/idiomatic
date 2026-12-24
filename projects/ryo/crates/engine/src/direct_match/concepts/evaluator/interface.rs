//! Contract for evaluating post-structural conditions, extents, and policies on surviving hits.

use crate::direct_match::schema::{
    CompiledCondition, CompiledOrGroup, DirectHit, DirectProgram, StructuralHit,
};
use ryo_language::NameText;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;

/// Evaluate file-path gates before parsing and post-structural conditions on surviving hits.
pub(crate) trait EvaluatorServicePort: Send + Sync {
    /// Evaluate file-only conditions and file-only `or` groups before parsing a file.
    fn file_guards_hold(
        &self,
        guards: &[CompiledCondition],
        or_groups: &[CompiledOrGroup],
        file: NameText<'_>,
    ) -> bool;

    /// Materialize lazy facts, evaluate conditions/windows, project extents, apply policy and
    /// comment directives, and emit deduplicated `DirectHit`s for all structurally matched candidates.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn evaluate<T, Pol>(
        &self,
        program: &DirectProgram,
        tree: &T,
        policy: &Pol,
        file: NameText<'_>,
        source: &[u8],
        hits: Vec<StructuralHit<T::Node>>,
    ) -> Result<Vec<DirectHit>, WalkError>
    where
        T: SyntaxTreeServicePort,
        Pol: PolicyServicePort;
}
