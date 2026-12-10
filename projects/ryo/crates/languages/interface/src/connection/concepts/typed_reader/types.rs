//! Lent `NumberedFile` payload handed from `NumberedWalk` to a worker consumer.

use crate::author::types::Bytes;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::interface::FactSource;
use crate::connection::types::FileCompleteness;
use core::fmt;
use ryo_relations::Symbol;
use ryo_symbols::Dictionary;
use ryo_tree::FileTree;

/// One walked file lent by `NumberedWalk` to the worker consumer.
// ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
pub struct NumberedFile<'a, F = dyn FactSource + 'a>
where
    F: FactSource + ?Sized,
{
    /// Finished file tree written by the walk.
    pub tree: &'a FileTree,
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
    /// Concrete or erased fact source for filling, rendering, and named reads.
    pub facts: &'a mut F,
}

impl<F> fmt::Debug for NumberedFile<'_, F>
where
    F: FactSource + ?Sized,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(NumberedFile))
            .field(stringify!(fields), &self.fields)
            .field(stringify!(completeness), &self.completeness)
            .finish_non_exhaustive()
    }
}
