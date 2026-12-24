//! Pure read-only language facts for one parsed file.

use super::schema::{AnnotationKind, NodeFacts, SyntaxToken};
use crate::SyntaxProperty;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{FileFlow, RawComment, SyntaxValue};

/// Read-only view of a native syntax tree.
///
/// Adapters expose pure native language facts only: zero traversal loops,
/// zero ancestor stacks, zero pruning policy, and zero telemetry orchestration.
pub trait SyntaxTreeServicePort {
    /// Opaque zero-copy handle into the live native syntax tree.
    type Node: Copy + Eq;

    /// Outermost grammar production of this file.
    fn root(&self) -> Self::Node;

    /// Structural kind, incoming role, operator tag, and source span of `node`.
    fn node(&self, node: Self::Node) -> NodeFacts;

    /// Append direct child productions of `node` in grammar order into `out`.
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>);

    /// Append direct lexical tokens and trivia owned by `node` (excluding tokens inside
    /// direct child productions) in byte order into `out`.
    fn tokens(&self, node: Self::Node, out: &mut Vec<SyntaxToken>);

    /// Resolve a language fact for `node` lazily on demand.
    ///
    /// # Errors
    /// Reports analysis failure or an unavailable language capability.
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError>;

    /// Resolve a lexical fact for a direct token lazily on demand.
    ///
    /// # Errors
    /// Reports analysis failure or an unavailable language capability.
    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    /// Collect semantic syntax-error spans when diagnostic verification is explicitly requested.
    fn semantic_diagnostics(&self, _out: &mut Vec<crate::ByteSpan>) {}

    /// Raw source comments in byte order, materialized lazily.
    fn comments(&self) -> &[RawComment];

    /// Optional vocabulary kind of scoped suppression annotations in this grammar.
    fn annotation_kind(&self) -> AnnotationKind;

    /// Control-flow graph for this file, materialized lazily.
    ///
    /// # Errors
    /// Reports graph construction failure or an unavailable language capability.
    fn flow_graph(&self) -> Result<&FileFlow, WalkError>;
}
