//! Closed domain vocabulary for production-only tree traversal.

use ryo_language::KindBits;

/// Whether the walker should descend into a directory or subtree.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum WalkAction {
    /// Descend into children in grammar or directory order.
    Descend,
    /// Do not request or visit any descendants.
    SkipSubtree,
}

/// One open ancestor production on the engine's traversal stack.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct AncestorFrame<Node> {
    /// Zero-copy native handle of the ancestor.
    pub node: Node,
    /// Structural kind of the ancestor (span and operator tag are resolved lazily on match).
    pub kind: KindBits,
}
