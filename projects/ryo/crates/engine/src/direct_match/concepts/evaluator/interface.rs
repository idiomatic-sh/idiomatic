//! Contract for evaluating post-structural conditions, extents, and policies on surviving hits.

use crate::direct_match::schema::{
    CompiledCondition, CompiledOrGroup, DirectHit, DirectProgram, StructuralHit,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Flag, NameText};

/// Per-file bound evaluator session borrowing live `tree` and `policy`.
pub trait EvaluatorSessionServicePort<Node> {
    /// Materialize lazy facts, evaluate conditions/windows, project extents, apply suppression, and emit deduplicated hits.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn evaluate(
        &self,
        program: &DirectProgram,
        file: NameText<'_>,
        source: &[u8],
        hits: Vec<StructuralHit<Node>>,
    ) -> Result<Vec<DirectHit>, WalkError>;
}

/// Evaluate pre-parse file gates and construct per-file post-structural evaluation sessions.
pub trait EvaluatorServicePort: Send + Sync {
    /// Evaluate file-only conditions and file-only `or` groups before parsing a file.
    fn file_guards_hold(
        &self,
        guards: &[CompiledCondition],
        or_groups: &[CompiledOrGroup],
        file: NameText<'_>,
    ) -> Flag;

    /// Per-file session handle borrowing `&'a T` and `&'a Pol`.
    type Session<'a, T: SyntaxTreeServicePort + 'a, Pol: PolicyServicePort + 'a>: EvaluatorSessionServicePort<T::Node>
    where
        Self: 'a;

    /// Open a per-file evaluator session borrowing live `tree` and `policy`.
    fn open<'a, T: SyntaxTreeServicePort + 'a, Pol: PolicyServicePort + 'a>(
        &'a self,
        tree: &'a T,
        policy: &'a Pol,
    ) -> Self::Session<'a, T, Pol>;
}
