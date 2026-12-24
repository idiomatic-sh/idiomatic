//! Closed domain vocabulary for production-only tree traversal.

use ryo_language::TokenDemand;
use ryo_language::walk::concepts::syntax_tree::schema::{FlowDemand, NodeFacts};

/// Zero-based preorder visit ordinal within one file.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct PreorderId(pub u64);

/// Whether the walker should descend into a production's direct children.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum WalkAction {
    /// Request and visit direct children in grammar order.
    Descend,
    /// Descend into the direct children already loaded into `children_out` by the visitor.
    DescendLoaded,
    /// Do not request or visit any descendants of this production.
    SkipSubtree,
}

/// Pre-parse decision for one file path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileSelection {
    /// Skip parsing and walking this file completely.
    Skip,
    /// Parse once with the requested lexical and flow demands and walk productions.
    Parse(TokenDemand, FlowDemand),
}

/// One open ancestor production on the engine's traversal stack.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct AncestorFrame<Node> {
    /// Zero-copy native handle of the ancestor.
    pub node: Node,
    /// Cached structural facts of the ancestor.
    pub facts: NodeFacts,
}
