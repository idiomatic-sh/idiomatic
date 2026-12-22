//! Lent `NumberedFile` payload handed from `NumberedWalk` to a worker consumer.
use crate::author::types::{ByteSlice, Bytes};
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::types::FileCompleteness;

use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::types::Dictionary;
use ryo_tree::tree_read::types::FileColumns;

/// One walked file lent by `NumberedWalk` to the worker consumer.
pub struct NumberedFile<'a> {
    /// Original parser input carrying the visit's validated UTF-8 ranges.
    pub source: ByteSlice<'a>,
    /// Finished file tree written by the walk.
    pub tree: &'a FileColumns,
    /// Per-element token words (`NO_SYMBOL` for non-leaves or omitted kinds).
    pub words: &'a [Symbol],
    /// Per-file dictionary for catalog fills and concrete renders.
    pub fact_words: &'a mut Dictionary,
    /// Independent per-file dictionary for named relation rows.
    pub named_words: &'a mut Dictionary,
    /// Field names of the language's tree vocabulary.
    pub fields: &'a FieldNames,
    /// Syntax and lexical completeness of the walk.
    pub completeness: FileCompleteness,
    /// Per-file notes written when requested.
    pub notes: &'a Bytes,
}
