//! Data types for expression-shape indexing, borrowed class views, and step outcomes.
use crate::author::concepts::keys::types::{RetainedKeyIndex, ShapeWord};
#[cfg(test)]
use ryo_table::table::types::Count;
use ryo_table::table::types::Position;
use std::cell::OnceCell;

/// Reusable per-file expression-shape index built lazily on first read after clearing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapeIndex(pub(crate) OnceCell<RetainedKeyIndex<Position, ShapeWord>>);

impl ShapeIndex {
    /// Create an uninitialized expression-shape index.
    #[must_use]
    pub const fn empty() -> Self {
        Self(OnceCell::new())
    }
}

/// Shared read-only borrow of a complete expression-shape index.
#[derive(Debug)]
pub struct ShapeClasses<'a>(pub(crate) &'a RetainedKeyIndex<Position, ShapeWord>);

/// Outcome of preparing expression-shape classes for one file.
#[derive(Debug)]
pub enum PreparedShapes<'a> {
    /// Every eligible node was classified cleanly.
    Ready(ShapeClasses<'a>),
    /// Syntax diagnostics indicate an incomplete tree, so no classes were computed.
    IncompleteSyntax,
    /// At least one node was unbuilt or storage could not grow.
    Partial,
}

/// Classification status of one syntax position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeClass {
    /// Position belongs to the equivalence class represented by this node position.
    Class(Position),
    /// Position has no shape class (e.g., token, skipped node, or out of range).
    Unclassed,
}

/// Which elements of `Elements` are visited while preparing shape classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ShapeExtent {
    /// All stored elements, including adopted expansion rows.
    Table,
    /// Only the file's own tree, excluding adopted expansion rows.
    OwnTree,
}

/// Whether every word pushed to an active `ShapeKey` was retained.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyGrowth {
    /// Every word pushed so far succeeded.
    Whole,
    /// A push could not allocate; the node key will not be interned.
    Refused,
}

/// Active key builder passed to the caller's closure for one syntax node.
#[derive(Debug)]
pub struct ShapeKey<'a> {
    /// Mutable reference to the backing key index holding the scratch buffer.
    pub(crate) index: &'a mut RetainedKeyIndex<Position, ShapeWord>,
    /// Whether all pushed words succeeded.
    pub(crate) growth: KeyGrowth,
}

/// Number of leading words kept by a test key compaction rewrite.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeptShapeWords(pub Count);

/// Decision returned by the language closure for one node visited children-first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "discarding the shape step drops the node classification decision"]
pub enum ShapeStep {
    /// Node takes no class and leaves the index complete.
    Skipped,
    /// Node's key could not be built; leaves the index partial.
    Unbuilt,
    /// Node inherits the already-built class of this descendant position.
    SameAs(Position),
    /// Node's key is complete and ready to intern.
    Built,
}
