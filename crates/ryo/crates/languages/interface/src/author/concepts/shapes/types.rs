//! Data types for expression-shape indexing, borrowed class views, and step outcomes.

use crate::author::concepts::keys::types::{RetainedKeyIndex, ShapeWord};
use ryo_table::Position;
use std::cell::{Ref, RefCell};

/// Internal cell wrapper backing `ShapeIndex`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ShapeCell(pub RefCell<RetainedKeyIndex<Position, ShapeWord>>);

/// Reusable per-file expression-shape index built lazily on first read after clearing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShapeIndex(ShapeCell);

impl AsRef<ShapeCell> for ShapeIndex {
    #[inline]
    fn as_ref(&self) -> &ShapeCell {
        &self.0
    }
}

impl AsMut<ShapeCell> for ShapeIndex {
    #[inline]
    fn as_mut(&mut self) -> &mut ShapeCell {
        &mut self.0
    }
}

/// Internal borrowed cell guard backing `ShapeClasses`.
#[derive(Debug)]
pub(super) struct ShapeClassesState<'a>(pub Ref<'a, RetainedKeyIndex<Position, ShapeWord>>);

/// Shared read-only borrow of a complete expression-shape index.
#[derive(Debug)]
pub struct ShapeClasses<'a>(ShapeClassesState<'a>);

impl<'a> From<ShapeClassesState<'a>> for ShapeClasses<'a> {
    #[inline]
    fn from(state: ShapeClassesState<'a>) -> Self {
        Self(state)
    }
}

impl<'a> AsRef<ShapeClassesState<'a>> for ShapeClasses<'a> {
    #[inline]
    fn as_ref(&self) -> &ShapeClassesState<'a> {
        &self.0
    }
}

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
pub(super) enum KeyGrowth {
    /// Every word pushed so far succeeded.
    Whole,
    /// A push could not allocate; the node key will not be interned.
    Refused,
}

/// Internal builder state backing `ShapeKey`.
#[derive(Debug)]
pub(super) struct ShapeKeyState<'a> {
    /// Mutable reference to the backing key index holding the scratch buffer.
    pub index: &'a mut RetainedKeyIndex<Position, ShapeWord>,
    /// Whether all pushed words succeeded.
    pub growth: KeyGrowth,
}

/// Active key builder passed to the caller's closure for one syntax node.
#[derive(Debug)]
pub struct ShapeKey<'a>(ShapeKeyState<'a>);

impl<'a> From<ShapeKeyState<'a>> for ShapeKey<'a> {
    #[inline]
    fn from(state: ShapeKeyState<'a>) -> Self {
        Self(state)
    }
}

impl<'a> AsRef<ShapeKeyState<'a>> for ShapeKey<'a> {
    #[inline]
    fn as_ref(&self) -> &ShapeKeyState<'a> {
        &self.0
    }
}

impl<'a> AsMut<ShapeKeyState<'a>> for ShapeKey<'a> {
    #[inline]
    fn as_mut(&mut self) -> &mut ShapeKeyState<'a> {
        &mut self.0
    }
}

/// Number of leading words kept by a test key compaction rewrite.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct KeptShapeWords(pub ryo_table::Count);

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
