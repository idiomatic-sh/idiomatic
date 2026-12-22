//! Balanced events delivered under a source borrow.
use super::schema::{ChildKinds, SyntaxNode};
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{CommentDemand, FactRequest};
use crate::{KindBits, TokenDemand};

/// A grammar decision is required by a registered program.
type Requested = bool;

/// Exclusive end offset in the original input.
type SyntaxEnd = u32;

/// Sink for one balanced preorder traversal. The source outlives all callbacks.
pub trait SyntaxVisitServicePort {
    /// Gather file-relative reads once, after the last closing event.
    ///
    /// # Errors
    ///
    /// Refuses an incomplete stream or an invalid capture.
    fn requests(&mut self, output: &mut Vec<FactRequest>) -> Result<CommentDemand, WalkError>;
    /// Whether outgoing field roles are observable.
    fn wants_fields(&self, parent: KindBits) -> Requested;
    /// Whether the opening event needs an operator tag.
    fn wants_tag(&self, kind: KindBits) -> Requested;
    /// Requested token kinds. Skipping delivery preserves preorder ids and ordinals.
    fn token_demand(&self, kind: KindBits) -> TokenDemand;
    /// Which productions need direct child kinds from grammar lookahead.
    fn wants_children(&self, kind: KindBits) -> Requested;
    /// Begin a production. A false return opens an ignored level, balanced
    /// by leave. Otherwise supply its resolved fields with enter.
    fn begin_node(&mut self, kind: KindBits, children: ChildKinds) -> Requested;
    /// Open the next element with its resolved role and operator.
    fn enter(&mut self, node: SyntaxNode);
    /// Close the innermost open element.
    fn leave(&mut self, end: SyntaxEnd);
}
