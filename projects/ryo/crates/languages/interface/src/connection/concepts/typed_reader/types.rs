//! Lent `NumberedFile` payload handed from `NumberedWalk` to a worker consumer.

use crate::author::types::Bytes;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::interface::FactSource;
use crate::connection::types::FileCompleteness;
use core::fmt;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::types::Dictionary;
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// One walked file lent by `NumberedWalk` to the worker consumer.
// ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
pub struct NumberedFile<'a, Tree, F = dyn FactSource<Tree = Tree> + 'a>
where
    F: FactSource<Tree = Tree> + ?Sized,
{
    /// Finished file tree written by the walk.
    pub tree: &'a Tree,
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

impl<Tree, F> fmt::Debug for NumberedFile<'_, Tree, F>
where
    F: FactSource<Tree = Tree> + ?Sized,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(NumberedFile))
            .field(stringify!(fields), &self.fields)
            .field(stringify!(completeness), &self.completeness)
            .finish_non_exhaustive()
    }
}

/// Lend a concrete source to a registry callback without changing the file's
/// lifetime or rebuilding any buffers. Already registered files use identity.
impl<'file, Tree, F> From<NumberedFile<'file, Tree, F>> for NumberedFile<'file, Tree>
where
    Tree: TreeReadServicePort,
    F: FactSource<Tree = Tree>,
{
    fn from(file: NumberedFile<'file, Tree, F>) -> Self {
        Self {
            tree: file.tree,
            words: file.words,
            fact_words: file.fact_words,
            named_words: file.named_words,
            fields: file.fields,
            completeness: file.completeness,
            notes: file.notes,
            facts: file.facts,
        }
    }
}
