//! Lent `FileFacts` payload passed from `WalkUseCase::walk` to `FileVisit::visit`.

use crate::author::types::{ByteSlice, SourcePath};
use crate::connection::interface::FactSource;
use core::fmt;
use ryo_relations::FileId;
use ryo_tree::FileTree;

/// One walked file lent by `WalkUseCase::walk` to `FileVisit::visit`.
// ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
pub struct FileFacts<'f, F = dyn FactSource + 'f>
where
    F: FactSource + ?Sized,
{
    /// Finished file tree written by the walk.
    pub tree: &'f FileTree,
    /// Raw source bytes of the file.
    pub source: ByteSlice<'f>,
    /// File identifier in the run.
    pub file: FileId,
    /// Repository-relative path of the file.
    pub path: SourcePath<'f>,
    /// Lent fact source over the language's per-file state.
    pub facts: &'f mut F,
}

impl<F> fmt::Debug for FileFacts<'_, F>
where
    F: FactSource + ?Sized,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(FileFacts))
            .field(stringify!(file), &self.file)
            .field(stringify!(path), &self.path)
            .finish_non_exhaustive()
    }
}
