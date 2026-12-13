//! Per-file data lent during a walk, before and after binding the fact source.

use crate::author::types::{ByteSlice, SourcePath};
use crate::connection::concepts::fact_source::interface::FactSource;
use core::fmt;
use ryo_relations::FileId;
use ryo_tree::FileTree;

/// A provider lends only its parse and file data while the parse is alive.
pub struct ParsedFile<'a, 'f: 'a, W: crate::connection::interface::Fillers + ?Sized> {
    /// Finished file tree written by the walk.
    pub tree: &'a FileTree<W::Instruments>,
    /// Original source bytes.
    pub source: ByteSlice<'a>,
    /// Identifier in this run.
    pub file: FileId,
    /// Repository-relative path.
    pub path: SourcePath<'a>,
    /// Language-owned state available for lazy fills.
    pub state: &'a mut W::File<'f>,
}

impl<W: crate::connection::interface::Fillers + ?Sized> fmt::Debug for ParsedFile<'_, '_, W> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ParsedFile))
            .field(stringify!(file), &self.file)
            .field(stringify!(path), &self.path)
            .finish_non_exhaustive()
    }
}

/// A file with a fact source bound to its reader's walk and instruments.
// ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
pub struct FileFacts<'f, I, F = dyn FactSource<Instruments = I> + 'f>
where
    F: FactSource<Instruments = I> + ?Sized,
{
    /// Finished file tree written by the walk.
    pub tree: &'f FileTree<I>,
    /// Raw source bytes of the file.
    pub source: ByteSlice<'f>,
    /// File identifier in the run.
    pub file: FileId,
    /// Repository-relative path of the file.
    pub path: SourcePath<'f>,
    /// Lent fact source over the language's per-file state.
    pub facts: &'f mut F,
}

impl<I, F: FactSource<Instruments = I> + ?Sized> fmt::Debug for FileFacts<'_, I, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(FileFacts))
            .field(stringify!(file), &self.file)
            .field(stringify!(path), &self.path)
            .finish_non_exhaustive()
    }
}
