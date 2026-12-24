//! Contract for stateless direct-pull matching of one root candidate.

use crate::direct_match::schema::{BoundSlot, CompiledShape};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, SyntaxToken};
use ryo_language::{Count, Flag};

/// Context lent by `direct_walk` for the currently visited production.
pub(crate) struct NodeContext<'a, T: SyntaxTreeServicePort> {
    /// Read-only native syntax tree view.
    pub(crate) tree: &'a T,
    /// Original UTF-8 source bytes.
    pub(crate) source: &'a [u8],
    /// Lazily populated byte offsets of line starts when a line predicate runs.
    pub(crate) line_starts: &'a mut Vec<usize>,
    /// Read-only ancestor slice borrowed directly from `direct_walk` (zero per-node copy).
    pub(crate) base_ancestors: &'a [AncestorFrame<T::Node>],
    /// Extra ancestor frames pushed only while descending into child/descendant edges.
    pub(crate) extra_ancestors: &'a mut Vec<AncestorFrame<T::Node>>,
    /// Direct children of the visited root node, cached across clauses on the same node.
    pub(crate) root_children: &'a mut Vec<T::Node>,
    /// Whether `root_children` has been populated for the currently visited node.
    pub(crate) root_children_loaded: &'a mut Flag,
    /// All direct children of the immediate parent (or `[root]` at root).
    pub(crate) siblings: &'a [T::Node],
    /// Index of the current node inside `siblings`.
    pub(crate) sibling_index: Count,
}

/// Evaluate one compiled structural shape against one visited production.
pub(crate) trait MatcherServicePort: Send + Sync {
    /// Pull only the required children, ancestors, siblings, or tokens for `shape`
    /// and append every surviving binding tuple into `out`.
    ///
    /// # Errors
    /// Propagates tree or span invariant failures.
    fn match_root<T>(
        &self,
        ctx: &mut NodeContext<'_, T>,
        node: T::Node,
        facts: NodeFacts,
        shape: &CompiledShape,
        out: &mut Vec<Vec<BoundSlot<T::Node>>>,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort;

    /// Match a `Token` or `Element` root shape against one direct lexical token of the enclosing node.
    ///
    /// # Errors
    /// Propagates tree or span invariant failures.
    fn match_token_root<T>(
        &self,
        ctx: &mut NodeContext<'_, T>,
        owner: AncestorFrame<T::Node>,
        token: SyntaxToken,
        shape: &CompiledShape,
        out: &mut Vec<Vec<BoundSlot<T::Node>>>,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort;
}
