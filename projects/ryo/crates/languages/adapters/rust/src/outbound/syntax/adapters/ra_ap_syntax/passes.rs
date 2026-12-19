//! Traversals over the same syntax adapter and parser cursor.
use super::types::{Cursor, Walker};
pub(super) mod arguments;
pub(super) mod writer;

/// Both passes operate on this file's cursor, writer and pending expansions.
pub(super) struct RustPassesReader<'a, I, B> {
    /// The worker's recorder.
    pub(super) instruments: &'a I,
    /// Active token stream.
    pub(super) builder: &'a mut B,
    /// Open nodes and macro calls.
    pub(super) walker: Walker,
    /// Source position and preorder.
    pub(super) cursor: Cursor,
}
