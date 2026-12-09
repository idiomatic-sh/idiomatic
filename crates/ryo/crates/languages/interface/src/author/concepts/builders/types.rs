//! Private helper types used while placing elements and formatting scalar properties.

use ryo_table::Position;
use ryo_tree::ChildOrdinal;

/// Parent of an element about to be appended to the element table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Parent {
    /// Element is a root and is its own parent.
    Root,
    /// Element is a child of the given open node.
    Of(Position),
}

/// Parent link and sibling ordinal for the next element being appended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ElementPlacement {
    /// Resolved parent of the element.
    pub parent: Parent,
    /// Zero-based place among the parent's direct children.
    pub ordinal: ChildOrdinal,
}

/// Formatter writing UTF-8 bytes directly into retained property storage.
pub(crate) struct DecodedBuffer<'a>(pub &'a mut Vec<u8>);

impl std::fmt::Write for DecodedBuffer<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}
