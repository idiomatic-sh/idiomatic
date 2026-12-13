//! Contract for read-only traversal of a file's element table.

use super::types::{Children, Elements, FirstToken};
use ryo_relations::Symbol;
use ryo_table::{Count, Offset, Position};
use ryo_tree::{ChildOrdinal, Diagnostic, Flags, KindBits};

/// Read-only access to the columns, children, and diagnostics of an `Elements` table.
pub trait ElementReads: FirstTokens {
    /// Iterates direct children of `parent` in source order, skipping each child's subtree.
    fn children<'e>(&self, elements: &'e Elements, parent: Position) -> Children<'e>;

    /// Number of diagnostics recorded for the current file.
    fn diagnostic_count(&self, elements: &Elements) -> Count;

    /// Iterates every diagnostic recorded for the current file in insertion order.
    fn diagnostics<'e>(&self, elements: &'e Elements) -> impl Iterator<Item = Diagnostic<'e>> + 'e;

    /// Exclusive ending byte offset of the element at `position`.
    fn end_at(&self, elements: &Elements, position: Position) -> Offset;

    /// Position one past the last stored element, including adopted expansion rows.
    fn end_of(&self, elements: &Elements) -> Position;

    /// Structural bit flags of the element at `at`.
    fn flags_at(&self, elements: &Elements, at: Position) -> Flags;

    /// Language-specific numeric kind of the element at `position`.
    fn kind_at(&self, elements: &Elements, position: Position) -> KindBits;

    /// Position of the last descendant of `at`, or `at` itself when it has no descendants.
    fn last_at(&self, elements: &Elements, at: Position) -> Position;

    /// Zero-based sibling ordinal of the element at `at`.
    fn ordinal_at(&self, elements: &Elements, at: Position) -> ChildOrdinal;

    /// Parent position of the element at `at` (roots are self-parented).
    fn parent_at(&self, elements: &Elements, at: Position) -> Position;

    /// Iterates every element position in the file's own tree in preorder.
    fn positions(&self, elements: &Elements) -> impl Iterator<Item = Position>;

    /// Starting byte offset of the element at `position`.
    fn start_at(&self, elements: &Elements, position: Position) -> Offset;

    /// Interned spelling symbol of the element at `at`, or `NO_SYMBOL` when absent.
    fn text_at(&self, elements: &Elements, at: Position) -> Symbol;
}

/// Find the first token directly owned by a node.
pub trait FirstTokens {
    /// Interned text of the first direct token child of `of`, if any.
    fn first_token_text(&self, elements: &Elements, of: Position) -> FirstToken;
}
