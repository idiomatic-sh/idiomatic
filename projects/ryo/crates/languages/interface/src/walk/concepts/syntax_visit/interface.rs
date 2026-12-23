//! Balanced events delivered under a source borrow.
use super::schema::{ChildKinds, SyntaxNode, VisitDecision};
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{CommentDemand, FactRequest};
use crate::{KindBits, TokenDemand};

/// A grammar decision is required by a registered program.
type Requested = bool;

/// Exclusive end offset in the original input.
type SyntaxEnd = u32;

/// Sink for one balanced preorder traversal. The source outlives all callbacks.
pub trait SyntaxVisitServicePort {
    /// Replace output after the last closing event. Requests are strictly ordered
    /// by (span.start, span.end, property), with no duplicate keys.
    ///
    /// # Errors
    ///
    /// Refuses an incomplete stream or an invalid capture.
    fn requests(&mut self, output: &mut Vec<FactRequest>) -> Result<CommentDemand, WalkError>;
    /// Whether outgoing field roles are observable.
    fn wants_fields(&self, parent: KindBits) -> Requested;
    /// Whether the opening event needs an operator tag.
    fn wants_tag(&self, kind: KindBits) -> Requested;
    /// Lexical kinds reachable at the current parent, using the child-kind encoding.
    /// Refresh after each delivered leaf, which can activate demand for a sibling.
    /// Skipped tokens still occupy their original preorder and sibling positions.
    fn token_kinds(&self) -> ChildKinds;
    /// A complete element with no child events.
    fn visit_leaf(&mut self, node: SyntaxNode, end: SyntaxEnd);
    /// Resolve the exact kind and spelling at this byte range. Skipping delivery preserves preorder ids and ordinals.
    fn token_demand(&self, kind: KindBits, start: SyntaxEnd, end: SyntaxEnd) -> TokenDemand;
    /// Whether a production can activate child transitions or subscriptions.
    fn wants_children(&self, kind: KindBits) -> Requested;
    /// Begin a production. Only Enter and Descend require a matching leave.
    /// `SkipSubtree` consumes one sibling position and opens no level.
    fn begin_node(&mut self, kind: KindBits, children: ChildKinds) -> VisitDecision;
    /// Open the next element with its resolved role and operator.
    fn enter(&mut self, node: SyntaxNode);
    /// Close the innermost open element.
    fn leave(&mut self, end: SyntaxEnd);
}
