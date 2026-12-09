//! Data types for expression-shape indexing, borrowed class views, and step outcomes.

use crate::author::concepts::keys::types::{RetainedKeyIndex, ShapeWord};
use ryo_table::Position;
use std::cell::{Ref, RefCell};

/// Reusable per-file expression-shape index built lazily on first read after clearing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShapeIndex(RefCell<RetainedKeyIndex<Position, ShapeWord>>);

impl ShapeIndex {
    /// Borrows the internal `RefCell` for service operations inside this concept.
    #[inline]
    pub(super) const fn cell(&self) -> &RefCell<RetainedKeyIndex<Position, ShapeWord>> {
        &self.0
    }

    /// Borrows the inner `RetainedKeyIndex` mutably when the caller owns `&mut ShapeIndex`.
    #[inline]
    pub(super) fn get_mut(&mut self) -> &mut RetainedKeyIndex<Position, ShapeWord> {
        self.0.get_mut()
    }
}

/// Shared read-only borrow of a complete expression-shape index.
#[derive(Debug)]
pub struct ShapeClasses<'a>(Ref<'a, RetainedKeyIndex<Position, ShapeWord>>);

impl<'a> ShapeClasses<'a> {
    /// Wraps a borrowed `Ref` over a complete key index.
    #[inline]
    pub(super) const fn from_ref(held: Ref<'a, RetainedKeyIndex<Position, ShapeWord>>) -> Self {
        Self(held)
    }

    /// Borrows the underlying key index for class lookup.
    #[inline]
    pub(super) fn index(&self) -> &RetainedKeyIndex<Position, ShapeWord> {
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

/// Active key builder passed to the caller's closure for one syntax node.
#[derive(Debug)]
pub struct ShapeKey<'a> {
    /// Mutable reference to the backing key index holding the scratch buffer.
    index: &'a mut RetainedKeyIndex<Position, ShapeWord>,
    /// Whether all pushed words succeeded.
    growth: KeyGrowth,
}

impl<'a> ShapeKey<'a> {
    /// Creates a fresh `ShapeKey` borrowing `index`.
    #[inline]
    pub(super) const fn new(index: &'a mut RetainedKeyIndex<Position, ShapeWord>) -> Self {
        Self {
            index,
            growth: KeyGrowth::Whole,
        }
    }

    /// Borrows the underlying key index for reading child classes.
    #[inline]
    pub(super) const fn index(&self) -> &RetainedKeyIndex<Position, ShapeWord> {
        self.index
    }

    /// Borrows the underlying key index mutably.
    #[inline]
    pub(super) const fn index_mut(&mut self) -> &mut RetainedKeyIndex<Position, ShapeWord> {
        self.index
    }

    /// Records that a key word push failed due to allocation refusal.
    #[inline]
    pub(super) const fn mark_refused(&mut self) {
        self.growth = KeyGrowth::Refused;
    }

    /// Returns whether all pushes into this key succeeded.
    #[inline]
    pub(super) const fn growth(&self) -> KeyGrowth {
        self.growth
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
