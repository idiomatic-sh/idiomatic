//! Contract for stateless direct-pull matching of one root candidate.

use crate::direct_match::schema::{BoundSlot, CompiledClause, HitFactors};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, SyntaxToken};
use ryo_language::{Count, Flag};

/// Iterative descendant cursor frame stored inside `MatcherScratch`.
#[derive(Clone, Copy)]
pub(crate) struct DescLevel {
    /// Start index of this level's children inside `MatcherScratch::desc_nodes`.
    pub(crate) start: Count,
    /// Exclusive end index of this level's children inside `MatcherScratch::desc_nodes`.
    pub(crate) end: Count,
    /// Next child index to inspect inside `MatcherScratch::desc_nodes`.
    pub(crate) next: Count,
}

/// Per-file reusable scratch buffers eliminating per-node heap allocations inside `matcher`.
pub(crate) struct MatcherScratch<Node> {
    /// Flat node buffer for iterative `Navigation::Descendant` walks.
    pub(crate) desc_nodes: Vec<Node>,
    /// Active DFS frame stack for `Navigation::Descendant` walks.
    pub(crate) desc_frames: Vec<DescLevel>,
    /// Reusable temporary buffer for `Navigation::Ancestor` extra-ancestor popping.
    pub(crate) ancestor_popped: Vec<AncestorFrame<Node>>,
    /// Lazily populated all-tokens cache for the currently visited root node.
    pub(crate) root_tokens: Vec<SyntaxToken>,
    /// Whether `root_tokens` has been populated for the currently visited root node.
    pub(crate) root_tokens_valid: Flag,
    /// Whether caching `root_tokens` across clauses is enabled for the visited node's kind.
    pub(crate) cache_root_tokens: Flag,
    /// Enclosing bound slots visible to nested `EdgeKey::Equal` sibling lookups.
    pub(crate) key_bindings: Vec<BoundSlot<Node>>,
}

impl<Node> Default for MatcherScratch<Node> {
    fn default() -> Self {
        Self {
            desc_nodes: Vec::new(),
            desc_frames: Vec::new(),
            ancestor_popped: Vec::new(),
            root_tokens: Vec::new(),
            root_tokens_valid: Flag::Lowered,
            cache_root_tokens: Flag::Lowered,
            key_bindings: Vec::new(),
        }
    }
}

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
    /// Immutable cached direct children of the visited node (empty when `root_children_valid == Lowered`).
    pub(crate) root_children: &'a [T::Node],
    /// Immutable cached `NodeFacts` parallel to `root_children`.
    pub(crate) root_child_facts: &'a [NodeFacts],
    /// Whether `root_children` and `root_child_facts` were preloaded for the visited node.
    pub(crate) root_children_valid: Flag,
    /// All direct children of the immediate parent (or `[root]` at root).
    pub(crate) siblings: &'a [T::Node],
    /// Index of the current node inside `siblings`.
    pub(crate) sibling_index: Count,
    /// Reusable per-file scratch buffers avoiding hot-loop heap allocations.
    pub(crate) scratch: &'a mut MatcherScratch<T::Node>,
}

/// Evaluate one compiled structural shape against one visited production.
pub(crate) trait MatcherServicePort: Send + Sync {
    /// Pull only the required children, ancestors, siblings, or tokens for `clause.root`
    /// and append every surviving `HitFactors` into `out`.
    ///
    /// # Errors
    /// Propagates tree or span invariant failures.
    fn match_root<T>(
        &self,
        ctx: &mut NodeContext<'_, T>,
        node: T::Node,
        facts: NodeFacts,
        clause: &CompiledClause,
        out: &mut Vec<HitFactors<T::Node>>,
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
        field_index: Count,
        clause: &CompiledClause,
        out: &mut Vec<HitFactors<T::Node>>,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort;
}
