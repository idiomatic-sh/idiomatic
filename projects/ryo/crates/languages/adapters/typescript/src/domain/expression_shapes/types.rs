//! Plain data types for `expression_shapes`: key-building buffer over a retained shape table.

use crate::domain::model::types::ShapeTable;

/// Whether every shape word pushed into the retained index fit within index limits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum KeyCompleteness {
    /// Every word fit cleanly.
    #[default]
    Whole,
    /// At least one word exceeded index capacity.
    Partial,
}

/// Retained-index buffer collecting shape words for one node.
#[derive(Debug)]
pub(crate) struct ShapeKeyBuffer<'i> {
    /// The retained shape table where the key is built and child classes are read.
    pub table: &'i mut ShapeTable,
    /// Whether every word fit without exceeding index limits.
    pub completeness: KeyCompleteness,
}
