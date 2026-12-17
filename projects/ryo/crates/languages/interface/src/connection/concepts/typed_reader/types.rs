//! Lent `NumberedFile` payload handed from `NumberedWalk` to a worker consumer.
use crate::author::types::Bytes;
use crate::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::types::FileCompleteness;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::types::Dictionary;
use ryo_tree::tree_read::types::FileColumns;

/// One walked file lent by `NumberedWalk` to the worker consumer.
pub struct NumberedFile<'a, F>
where
    F: FactSource + ?Sized,
{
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
    /// Concrete fact source for filling, rendering, and named reads.
    pub facts: &'a mut F,
}

impl<F> Debug for NumberedFile<'_, F>
where
    F: FactSource + ?Sized,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(NumberedFile))
            .field(stringify!(fields), &self.fields)
            .field(stringify!(completeness), &self.completeness)
            .finish_non_exhaustive()
    }
}
