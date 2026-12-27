//! Contract for evaluating post-structural conditions, extents, and policies on surviving hits.

use crate::compare::schema::{CompiledExtractSpec, ExtractedRow};
use crate::direct_match::schema::{
    CompiledCondition, CompiledOrGroup, DirectHit, DirectProgram, FileContext, SourceBytes,
    StructuralHit,
};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;

/// Per-file bound evaluator session borrowing live `tree` and injected policy.
pub trait EvaluatorSessionServicePort<Node> {
    /// Materialize lazy facts, evaluate conditions/windows, project extents, apply suppression, and emit deduplicated hits.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn evaluate(
        &self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        hits: Vec<StructuralHit<Node>>,
    ) -> Result<Vec<DirectHit>, WalkError>;

    /// Evaluate Phase-2 exclusion hits and remove matching entries from `published`.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn apply_exclusions(
        &self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        hits: Vec<StructuralHit<Node>>,
        published: &mut Vec<DirectHit>,
    ) -> Result<(), WalkError>;

    /// Evaluate surviving Stage-1 matches and project typed `ExtractedRow`s according to `specs`.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn extract(
        &self,
        program: &DirectProgram,
        specs: &[CompiledExtractSpec],
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        hits: Vec<StructuralHit<Node>>,
        out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError>;
}

/// Evaluate pre-parse file gates and construct per-file post-structural evaluation sessions.
pub trait EvaluatorServicePort {
    /// Per-file session handle borrowing `&'a Self` and `&'a T`.
    type Session<'a, T: SyntaxTreeServicePort + 'a>: EvaluatorSessionServicePort<T::Node>
        + From<(&'a Self, &'a T)>
    where
        Self: 'a;

    /// Evaluate file-only conditions and file-only `or` groups before parsing a file.
    fn file_guards_hold(
        &self,
        guards: &[CompiledCondition],
        or_groups: &[CompiledOrGroup],
        file: FileContext<'_>,
    ) -> Flag;
}
